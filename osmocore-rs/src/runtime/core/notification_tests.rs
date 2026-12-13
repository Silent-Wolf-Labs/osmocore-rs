// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
struct App {
    events: usize,
    socket: Option<UdpHandle>,
    final_writes: usize,
}
impl Application for App {
    type Command = ();
    type Error = ();
    fn on_event(&mut self, _: &mut RuntimeContext<'_>, _: RuntimeEvent<'_>) -> Result<(), ()> {
        self.events += 1;
        Ok(())
    }
    fn on_command(&mut self, _: &mut RuntimeContext<'_>, _: ()) -> Result<(), ()> {
        Ok(())
    }
    fn on_shutdown(&mut self, cx: &mut RuntimeContext<'_>) -> Result<(), ()> {
        if let Some(handle) = self.socket {
            cx.try_send_udp(
                handle,
                Datagram {
                    message: crate::base::msgb::Msgb::new(0).unwrap(),
                    destination: Some("127.0.0.1:9".parse().unwrap()),
                },
            )
            .unwrap();
            self.final_writes += 1;
        }
        Ok(())
    }
}
#[test]
fn notification_budget_is_shared_across_entire_step() {
    let mut rt = IoRuntime::new(RuntimeConfig {
        notifications_per_step: 1,
        ..RuntimeConfig::default()
    })
    .unwrap();
    for _ in 0..5 {
        rt.core.pending.push_back(OwnedEvent::Driver("test", false));
    }
    let mut app = App {
        events: 0,
        socket: None,
        final_writes: 0,
    };
    rt.step(&mut app, &mut DriverSet::default(), Some(Duration::ZERO))
        .unwrap();
    assert_eq!(app.events, 1);
    assert_eq!(rt.core.pending.len(), 4);
}
#[test]
fn shutdown_hook_has_effect_allowance_even_when_normal_notifications_are_full() {
    let mut rt = IoRuntime::new(RuntimeConfig {
        notification_capacity: 4,
        ..RuntimeConfig::default()
    })
    .unwrap();
    let h = rt
        .register_udp(
            net::UdpSocket::bind("127.0.0.1:0").unwrap(),
            UdpResourceOptions::default(),
        )
        .unwrap();
    for _ in 0..4 {
        rt.core.pending.push_back(OwnedEvent::Driver("test", false));
    }
    rt.control_handle()
        .request_shutdown(ShutdownMode::Drain {
            timeout: Duration::from_secs(1),
        })
        .unwrap();
    let mut app = App {
        events: 0,
        socket: Some(h),
        final_writes: 0,
    };
    for _ in 0..3 {
        rt.step(&mut app, &mut DriverSet::default(), Some(Duration::ZERO))
            .unwrap();
        if rt.lifecycle() == Lifecycle::Stopped {
            break;
        }
    }
    assert_eq!(app.final_writes, 1);
    assert_eq!(rt.lifecycle(), Lifecycle::Stopped);
    let report = rt.take_shutdown_report().unwrap();
    assert!(!report.timed_out);
    assert_eq!(report.writes.len(), 1);
    assert!(matches!(report.writes[0].status, WriteStatus::Complete));
}
