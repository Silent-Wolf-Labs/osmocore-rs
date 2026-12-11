// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
#[test]
fn empty_messages_hold_completion_credits_until_notification_delivery() {
    let listener = net::TcpListener::bind("127.0.0.1:0").unwrap();
    let _peer = net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (socket, _) = listener.accept().unwrap();
    let mut rt = IoRuntime::<()>::new(RuntimeConfig {
        total_messages: 1,
        ..RuntimeConfig::default()
    })
    .unwrap();
    let h = rt
        .register_tcp(socket, TcpResourceOptions::default())
        .unwrap();
    rt.core
        .callback(false, |cx| {
            cx.try_send_tcp(h, crate::base::msgb::Msgb::new(0).unwrap())
                .unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
    rt.core.write(h.0);
    assert_eq!(rt.core.bytes, 0);
    assert_eq!(rt.core.messages, 1);
    assert_eq!(rt.core.queued_outputs(), 0);
    rt.core
        .callback(false, |cx| {
            assert_eq!(
                cx.try_send_tcp(h, crate::base::msgb::Msgb::new(0).unwrap())
                    .unwrap_err()
                    .reason,
                Rejection::Capacity
            );
            Ok::<_, ()>(())
        })
        .unwrap();
    let Some(OwnedEvent::Write(w)) = rt.core.pending.pop_front() else {
        panic!("missing outcome")
    };
    rt.core.release_message(w.resource.key());
    rt.core
        .callback(false, |cx| {
            cx.try_send_tcp(h, crate::base::msgb::Msgb::new(0).unwrap())
                .unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
}
#[test]
fn deferred_registration_has_no_live_handle_until_applied_and_errors_close_socket() {
    let mut rt = IoRuntime::<()>::new(RuntimeConfig::default()).unwrap();
    let socket = net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    let mut ticket = None;
    let result = rt.core.callback(false, |cx| {
        ticket = Some(
            cx.register_udp(socket, UdpResourceOptions::default())
                .unwrap(),
        );
        assert!(cx.view.is_empty());
        Err(())
    });
    assert!(result.is_err());
    assert!(rt.core.resources.is_empty());
    let _replacement = net::UdpSocket::bind(address).unwrap();
    assert!(
        matches!(rt.core.pending.pop_front(), Some(OwnedEvent::Registered(id, Err(RegistrationError::Rejected(Rejection::Cancelled)))) if Some(id) == ticket)
    );
}
#[test]
fn resource_cap_suspends_listener_and_closure_reschedules_accept() {
    struct App {
        accepted: usize,
    }
    impl Application for App {
        type Command = ();
        type Error = ();
        fn on_command(&mut self, _: &mut RuntimeContext<'_>, _: ()) -> Result<(), ()> {
            Ok(())
        }
        fn on_event(&mut self, _: &mut RuntimeContext<'_>, e: RuntimeEvent<'_>) -> Result<(), ()> {
            if matches!(e, RuntimeEvent::Accepted { .. }) {
                self.accepted += 1;
            }
            Ok(())
        }
    }
    let listener = net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let mut rt = IoRuntime::new(RuntimeConfig {
        max_resources: 2,
        ..RuntimeConfig::default()
    })
    .unwrap();
    let h = rt
        .register_listener(listener, ListenerOptions::default())
        .unwrap();
    let _first = net::TcpStream::connect(address).unwrap();
    let _second = net::TcpStream::connect(address).unwrap();
    let mut app = App { accepted: 0 };
    let mut drivers = DriverSet::default();
    rt.step(&mut app, &mut drivers, Some(Duration::ZERO))
        .unwrap();
    rt.step(&mut app, &mut drivers, Some(Duration::ZERO))
        .unwrap();
    assert_eq!(app.accepted, 1);
    assert!(rt.core.get(h.0).unwrap().token.is_none());
    assert!(!rt.core.get(h.0).unwrap().read_ready);
    let key = rt
        .core
        .resources
        .iter()
        .flatten()
        .find(|r| matches!(r.socket, Socket::Tcp(..)))
        .unwrap()
        .key;
    rt.core.close(key, false);
    assert!(rt.core.get(h.0).unwrap().read_ready);
    rt.step(&mut app, &mut drivers, Some(Duration::ZERO))
        .unwrap();
    assert_eq!(app.accepted, 2);
}
#[test]
fn callback_removes_self_and_other_without_retaining_resource_borrows() {
    struct App {
        other: TcpHandle,
        calls: usize,
    }
    impl Application for App {
        type Command = ();
        type Error = ();
        fn on_command(&mut self, _: &mut RuntimeContext<'_>, _: ()) -> Result<(), ()> {
            Ok(())
        }
        fn on_event(&mut self, cx: &mut RuntimeContext<'_>, e: RuntimeEvent<'_>) -> Result<(), ()> {
            if let RuntimeEvent::TcpBytes { stream, .. } = e {
                self.calls += 1;
                cx.close(stream).unwrap();
                cx.close(self.other).unwrap();
            }
            Ok(())
        }
    }
    let listener = net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut rt = IoRuntime::new(RuntimeConfig::default()).unwrap();
    let mut peers = Vec::new();
    let mut handles = Vec::new();
    for _ in 0..2 {
        let mut p = net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (s, _) = listener.accept().unwrap();
        handles.push(rt.register_tcp(s, TcpResourceOptions::default()).unwrap());
        p.write_all(b"x").unwrap();
        peers.push(p);
    }
    let mut app = App {
        other: handles[1],
        calls: 0,
    };
    rt.step(&mut app, &mut DriverSet::default(), Some(Duration::ZERO))
        .unwrap();
    assert_eq!(app.calls, 1);
    assert_eq!(rt.core.resources.iter().flatten().count(), 0);
}
