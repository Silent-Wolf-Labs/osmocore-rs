// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use crate::base::msgb::Msgb;
fn message(capacity: usize, text: &[u8]) -> Msgb {
    let mut m = Msgb::new(capacity).unwrap();
    m.put(text.len()).unwrap();
    m.data_mut().copy_from_slice(text);
    m
}
fn runtime() -> IoRuntime<()> {
    IoRuntime::new(RuntimeConfig::default()).unwrap()
}
fn udp(rt: &mut IoRuntime<()>) -> UdpHandle {
    rt.register_udp(
        net::UdpSocket::bind("127.0.0.1:0").unwrap(),
        UdpResourceOptions::default(),
    )
    .unwrap()
}
#[allow(clippy::result_large_err)]
fn send(
    cx: &mut RuntimeContext<'_>,
    h: UdpHandle,
    capacity: usize,
) -> Result<WriteId, EnqueueError<Datagram>> {
    cx.try_send_udp(
        h,
        Datagram {
            message: message(capacity, b"a"),
            destination: Some("127.0.0.1:9".parse().unwrap()),
        },
    )
}
#[test]
fn quota_reservations_charge_backing_and_rejections_return_ownership() {
    let mut rt = IoRuntime::<()>::new(RuntimeConfig {
        per_resource_bytes: 16,
        ..RuntimeConfig::default()
    })
    .unwrap();
    let h = udp(&mut rt);
    rt.core
        .callback(false, |cx| {
            send(cx, h, 16).unwrap();
            let e = send(cx, h, 16).err().unwrap();
            assert_eq!(e.reason, Rejection::Capacity);
            assert_eq!(e.value.message.data(), b"a");
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(rt.core.bytes, 16);
    assert_eq!(rt.core.messages, 1);
    assert_eq!(rt.core.get(h.0).unwrap().output.len(), 1);
}
#[test]
fn fifo_send_close_and_close_send_have_distinct_outcomes() {
    let mut rt = runtime();
    let h = udp(&mut rt);
    rt.core
        .callback(false, |cx| {
            let id = send(cx, h, 16).unwrap();
            cx.close(h).unwrap();
            assert_eq!(send(cx, h, 16).err().unwrap().reason, Rejection::Closed);
            assert!(
                cx.effects
                    .iter()
                    .any(|e| matches!(e, Effect::Send { output, .. } if output.id == id))
            );
            Ok::<_, ()>(())
        })
        .unwrap();
    assert!(rt.core.get(h.0).is_none());
    assert_eq!(rt.core.bytes, 0);
    assert!(matches!(
        rt.core.pending.pop_front(),
        Some(OwnedEvent::Write(WriteOutcome {
            status: WriteStatus::Cancelled,
            ..
        }))
    ));
    assert!(matches!(
        rt.core.pending.pop_front(),
        Some(OwnedEvent::Closed(_))
    ));
}
#[test]
fn callback_error_and_panic_cancel_tickets_and_close_pending_sockets() {
    let mut rt = runtime();
    let h = udp(&mut rt);
    let result = rt.core.callback(false, |cx| {
        send(cx, h, 16).unwrap();
        cx.close(h).unwrap();
        Err("callback")
    });
    assert_eq!(result, Err("callback"));
    assert!(rt.core.get(h.0).is_some());
    assert_eq!(rt.core.bytes, 0);
    assert_eq!(rt.core.messages, 1);
    assert!(matches!(
        rt.core.pending.front(),
        Some(OwnedEvent::Write(WriteOutcome {
            status: WriteStatus::Cancelled,
            ..
        }))
    ));
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _: Result<(), ()> = rt.core.callback(false, |cx| {
            send(cx, h, 16).unwrap();
            panic!("callback panic")
        });
    }));
    assert!(result.is_err());
    assert_eq!(rt.core.bytes, 0);
    assert_eq!(rt.core.messages, 2);
}
#[test]
fn slot_reuse_never_reuses_kernel_token_or_checked_key() {
    let mut rt = runtime();
    let first = udp(&mut rt);
    let token = rt.core.get(first.0).unwrap().token.unwrap();
    rt.core.close(first.0, false);
    let next = udp(&mut rt);
    assert_eq!(first.0.slot, next.0.slot);
    assert_ne!(first, next);
    assert!(!rt.core.tokens.contains_key(&token));
    assert_ne!(rt.core.get(next.0).unwrap().token, Some(token));
    rt.core
        .callback(false, |cx| {
            assert_eq!(cx.close(first), Err(Rejection::StaleHandle));
            Ok::<_, ()>(())
        })
        .unwrap();
    let mut other = runtime();
    let foreign = udp(&mut other);
    rt.core
        .callback(false, |cx| {
            assert_eq!(cx.close(foreign), Err(Rejection::ForeignHandle));
            Ok::<_, ()>(())
        })
        .unwrap();
}
#[test]
fn pause_resume_gets_fresh_registration_and_software_readiness() {
    let mut rt = runtime();
    let h = udp(&mut rt);
    let old = rt.core.get(h.0).unwrap().token;
    rt.core
        .callback(false, |cx| {
            cx.set_read_paused(h, true).unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
    rt.core.refresh_interests();
    assert!(rt.core.get(h.0).unwrap().token.is_none());
    rt.core
        .callback(false, |cx| {
            cx.set_read_paused(h, false).unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
    rt.core.refresh_interests();
    let r = rt.core.get(h.0).unwrap();
    assert!(r.read_ready);
    assert_ne!(r.token, old);
}
#[test]
fn exhausted_ids_tokens_and_generations_never_wrap() {
    let mut rt = runtime();
    let h = udp(&mut rt);
    rt.core.next_id = u64::MAX;
    rt.core
        .callback(false, |cx| {
            assert_eq!(send(cx, h, 16).err().unwrap().reason, Rejection::Exhausted);
            Ok::<_, ()>(())
        })
        .unwrap();
    rt.core.next_token = usize::MAX;
    assert!(rt.core.allocate_token().is_err());
    let mut rt = runtime();
    let h = udp(&mut rt);
    rt.core.close(h.0, false);
    rt.core.generations[h.0.slot] = u64::MAX;
    let next = udp(&mut rt);
    assert_ne!(next.0.slot, h.0.slot);
}
#[test]
fn external_shutdown_cancels_unapplied_output_and_closes_registration_admission() {
    let mut rt = runtime();
    let h = udp(&mut rt);
    let control = rt.control_handle();
    rt.core
        .callback(false, |cx| {
            send(cx, h, 16).unwrap();
            control.request_shutdown(ShutdownMode::Immediate).unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(rt.core.queued_outputs(), 0);
    assert_eq!(rt.core.messages, 1);
    assert!(matches!(
        rt.register_udp(
            net::UdpSocket::bind("127.0.0.1:0").unwrap(),
            UdpResourceOptions::default()
        ),
        Err(RegistrationError::Rejected(Rejection::Lifecycle))
    ));
}
struct App {
    count: usize,
    fail: bool,
    panic: bool,
}
impl Application for App {
    type Command = ();
    type Error = &'static str;
    fn on_event(
        &mut self,
        _: &mut RuntimeContext<'_>,
        _: RuntimeEvent<'_>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn on_command(&mut self, _: &mut RuntimeContext<'_>, _: ()) -> Result<(), Self::Error> {
        self.count += 1;
        assert!(!self.panic, "app panic");
        if self.fail { Err("failed") } else { Ok(()) }
    }
}
#[test]
fn full_mailbox_cannot_block_shutdown_and_stopped_rejections_keep_values() {
    let mut rt = IoRuntime::<()>::new(RuntimeConfig {
        command_capacity: 1,
        ..RuntimeConfig::default()
    })
    .unwrap();
    let control = rt.control_handle();
    let receipt = control.try_submit(()).ok().unwrap().receipt;
    assert!(matches!(control.try_submit(()), Err(SubmitError::Full(()))));
    control.request_shutdown(ShutdownMode::Immediate).unwrap();
    let mut app = App {
        count: 0,
        fail: false,
        panic: false,
    };
    assert_eq!(
        rt.step(&mut app, &mut DriverSet::default(), Some(Duration::ZERO))
            .unwrap(),
        StepOutcome::Stopped
    );
    assert_eq!(receipt.recv().unwrap(), CommandStatus::Rejected);
    assert_eq!(app.count, 0);
    assert!(matches!(
        control.try_submit(()),
        Err(SubmitError::Stopped(()))
    ));
}
#[test]
fn application_errors_and_unwind_stop_runtime_without_resetting_app() {
    for panic in [false, true] {
        let mut rt = runtime();
        let c = rt.control_handle();
        let _receipt = c.try_submit(()).ok().unwrap();
        let mut app = App {
            count: 0,
            fail: true,
            panic,
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            rt.step(&mut app, &mut DriverSet::default(), Some(Duration::ZERO))
        }));
        if panic {
            assert!(result.is_err());
        } else {
            assert!(matches!(
                result,
                Ok(Err(RunFailure {
                    cause: FailureCause::Application("failed"),
                    ..
                }))
            ));
        }
        assert_eq!(app.count, 1);
        assert_eq!(rt.lifecycle(), Lifecycle::Stopped);
    }
}
#[test]
fn shutdown_deadline_shortens_and_immediate_is_irreversible() {
    let rt = runtime();
    let c = rt.control_handle();
    c.request_shutdown(ShutdownMode::Drain {
        timeout: Duration::from_secs(1),
    })
    .unwrap();
    let first = control::lock(&rt.core.admission).shutdown;
    c.request_shutdown(ShutdownMode::Drain {
        timeout: Duration::from_secs(10),
    })
    .unwrap();
    assert_eq!(first, control::lock(&rt.core.admission).shutdown);
    c.request_shutdown(ShutdownMode::Immediate).unwrap();
    c.request_shutdown(ShutdownMode::Drain {
        timeout: Duration::from_secs(10),
    })
    .unwrap();
    assert_eq!(control::lock(&rt.core.admission).shutdown, Some(None));
}
