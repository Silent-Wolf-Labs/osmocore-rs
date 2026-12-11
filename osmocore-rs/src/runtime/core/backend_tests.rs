// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
struct FailWake;
impl super::super::backend::Wake for FailWake {
    fn wake(&self) -> io::Result<()> {
        Err(io::Error::other("scripted wake error"))
    }
}
#[derive(Default)]
struct App {
    commands: usize,
    hooks: usize,
}
impl Application for App {
    type Command = ();
    type Error = ();
    fn on_event(&mut self, _: &mut RuntimeContext<'_>, _: RuntimeEvent<'_>) -> Result<(), ()> {
        Ok(())
    }
    fn on_command(&mut self, _: &mut RuntimeContext<'_>, _: ()) -> Result<(), ()> {
        self.commands += 1;
        Ok(())
    }
    fn on_shutdown(&mut self, _: &mut RuntimeContext<'_>) -> Result<(), ()> {
        self.hooks += 1;
        Ok(())
    }
}
#[test]
fn queued_wake_failure_returns_receipt_and_fallback_services_command() {
    let mut rt = IoRuntime::new(RuntimeConfig::default()).unwrap();
    control::lock(&rt.core.admission).waker = Some(Arc::new(FailWake));
    let result = rt.control_handle().try_submit(()).ok().unwrap();
    assert!(result.wake_error.is_some());
    let mut app = App::default();
    rt.step(&mut app, &mut DriverSet::default(), Some(Duration::ZERO))
        .unwrap();
    assert_eq!(app.commands, 1);
    assert_eq!(result.receipt.recv().unwrap(), CommandStatus::Processed);
}
#[test]
fn interrupted_poll_revisits_turn_and_fatal_poll_stops_and_preserves_source() {
    let mut rt = IoRuntime::new(RuntimeConfig::default()).unwrap();
    let mut app = App::default();
    let mut drivers = DriverSet::default();
    rt.core
        .poll
        .script
        .push_back(Err(io::ErrorKind::Interrupted.into()));
    assert_eq!(
        rt.step(&mut app, &mut drivers, None).unwrap(),
        StepOutcome::Progress
    );
    rt.core
        .poll
        .script
        .push_back(Err(io::Error::from_raw_os_error(5)));
    let failure = rt.step(&mut app, &mut drivers, None).unwrap_err();
    assert!(matches!(failure.cause, FailureCause::Poll(e) if e.raw_os_error() == Some(5)));
    assert_eq!(rt.lifecycle(), Lifecycle::Stopped);
}
#[test]
fn drain_timeout_reports_partial_writes_and_hook_runs_once() {
    let listener = net::TcpListener::bind("127.0.0.1:0").unwrap();
    let _peer = net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (socket, _) = listener.accept().unwrap();
    let mut rt = IoRuntime::new(RuntimeConfig::default()).unwrap();
    let h = rt
        .register_tcp(socket, TcpResourceOptions::default())
        .unwrap();
    rt.core
        .callback(false, |cx| {
            let mut m = crate::base::msgb::Msgb::new(16).unwrap();
            m.put(8).unwrap();
            cx.try_send_tcp(h, m).unwrap();
            Ok::<_, ()>(())
        })
        .unwrap();
    rt.core
        .get_mut(h.0)
        .unwrap()
        .output
        .front_mut()
        .unwrap()
        .offset = 3;
    rt.control_handle()
        .request_shutdown(ShutdownMode::Drain {
            timeout: Duration::ZERO,
        })
        .unwrap();
    let mut app = App::default();
    assert_eq!(
        rt.step(&mut app, &mut DriverSet::default(), None).unwrap(),
        StepOutcome::Stopped
    );
    assert_eq!(app.hooks, 1);
    let report = rt.take_shutdown_report().unwrap();
    assert!(report.timed_out);
    assert_eq!(report.writes.len(), 1);
    assert_eq!(report.writes[0].bytes_written, 3);
    assert!(matches!(report.writes[0].status, WriteStatus::Cancelled));
    rt.step(&mut app, &mut DriverSet::default(), None).unwrap();
    assert_eq!(app.hooks, 1);
}
#[test]
fn drop_rejects_pending_receipts_and_disables_control_without_callbacks() {
    let rt = IoRuntime::<()>::new(RuntimeConfig::default()).unwrap();
    let control = rt.control_handle();
    let receipt = control.try_submit(()).ok().unwrap().receipt;
    drop(rt);
    assert_eq!(receipt.recv().unwrap(), CommandStatus::Rejected);
    assert!(matches!(
        control.try_submit(()),
        Err(SubmitError::Stopped(()))
    ));
}
