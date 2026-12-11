// SPDX-License-Identifier: GPL-3.0-or-later

//! The public runtime: construction, the event loop, shutdown and drop.

use super::*;

pub struct IoRuntime<C: Send + 'static> {
    pub(super) core: RuntimeCore,
    receiver: mpsc::Receiver<Envelope<C>>,
    control: ControlHandle<C>,
    _local: PhantomData<Rc<()>>,
}

impl<C: Send + 'static> IoRuntime<C> {
    pub fn new(config: RuntimeConfig) -> Result<Self, InitError> {
        config.validate()?;
        let owner = NEXT_OWNER
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|_| InitError::IdentityExhausted)?;
        let poll = Backend::new().map_err(InitError::Io)?;
        let waker = Arc::new(Waker::new(poll.registry(), WAKE).map_err(InitError::Io)?);
        let admission = Arc::new(Mutex::new(Admission {
            state: Lifecycle::Running,
            shutdown: None,
            waker: Some(waker),
        }));
        let (sender, receiver) = mpsc::sync_channel(config.command_capacity);
        let control = ControlHandle {
            sender,
            admission: admission.clone(),
        };
        let core = RuntimeCore {
            events: Events::with_capacity(config.poll_capacity),
            scratch: vec![
                0;
                config
                    .max_datagram_size
                    .max(config.bytes_per_resource)
                    .min(65536)
                    + 1
            ],
            config,
            owner,
            poll,
            resources: Vec::new(),
            generations: Vec::new(),
            tokens: HashMap::new(),
            next_token: 1,
            next_id: 1,
            state: Lifecycle::Running,
            admission,
            pending: VecDeque::new(),
            credits: HashMap::new(),
            bytes: 0,
            messages: 0,
            cursor: 0,
            report: ShutdownReport::default(),
            queue_saturated: false,
        };
        Ok(Self {
            core,
            receiver,
            control,
            _local: PhantomData,
        })
    }
    pub fn control_handle(&self) -> ControlHandle<C> {
        self.control.clone()
    }
    pub fn lifecycle(&self) -> Lifecycle {
        self.core.state
    }
    /// Completion events retain message credits but no payload backing storage.
    pub fn queue_usage(&self) -> QueueUsage {
        QueueUsage {
            retained_bytes: self.core.bytes,
            messages: self.core.messages,
            pending_wire_bytes: self
                .core
                .resources
                .iter()
                .flatten()
                .flat_map(|r| &r.output)
                .map(|o| o.message.data().len() - o.offset)
                .sum(),
        }
    }

    pub fn register_tcp(
        &mut self,
        socket: net::TcpStream,
        options: TcpResourceOptions,
    ) -> Result<TcpHandle, RegistrationError> {
        self.core.register_tcp(socket, options)
    }
    pub fn register_udp(
        &mut self,
        socket: net::UdpSocket,
        options: UdpResourceOptions,
    ) -> Result<UdpHandle, RegistrationError> {
        self.core.register_udp(socket, options)
    }
    pub fn register_listener(
        &mut self,
        socket: net::TcpListener,
        options: ListenerOptions,
    ) -> Result<ListenerHandle, RegistrationError> {
        self.core.register_listener(socket, options)
    }
    pub fn run<A: Application<Command = C>>(
        &mut self,
        app: &mut A,
        drivers: &mut DriverSet<'_, A>,
    ) -> Result<ShutdownReport, RunFailure<A::Error>> {
        while self.step(app, drivers, None)? != StepOutcome::Stopped {}
        Ok(std::mem::take(&mut self.core.report))
    }
    pub fn take_shutdown_report(&mut self) -> Option<ShutdownReport> {
        (self.core.state == Lifecycle::Stopped).then(|| std::mem::take(&mut self.core.report))
    }
    pub fn step<A: Application<Command = C>>(
        &mut self,
        app: &mut A,
        drivers: &mut DriverSet<'_, A>,
        max_wait: Option<Duration>,
    ) -> Result<StepOutcome, RunFailure<A::Error>> {
        let result = catch_unwind(AssertUnwindSafe(|| self.step_inner(app, drivers, max_wait)));
        match result {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(cause)) => {
                crate::diagnostics::event!(
                    error,
                    "osmocore_rs::runtime",
                    operation = "runtime_failure"
                );
                self.stop();
                Err(RunFailure {
                    cause,
                    report: std::mem::take(&mut self.core.report),
                })
            }
            Err(panic) => {
                self.stop();
                resume_unwind(panic)
            }
        }
    }
    fn stop(&mut self) {
        self.core.stop();
        while let Ok(e) = self.receiver.try_recv() {
            let _ = e.receipt.try_send(CommandStatus::Rejected);
        }
    }
    fn lifecycle_checkpoint<A: Application<Command = C>>(
        &mut self,
        app: &mut A,
    ) -> Result<(), FailureCause<A::Error>> {
        let requested = control::lock(&self.core.admission).shutdown;
        if let Some(deadline) = requested {
            if self.core.state == Lifecycle::Running {
                crate::diagnostics::event!(debug, "osmocore_rs::runtime", operation = "draining");
                self.core.state = Lifecycle::Draining;
                control::lock(&self.core.admission).state = Lifecycle::Draining;
                while let Ok(e) = self.receiver.try_recv() {
                    let _ = e.receipt.try_send(CommandStatus::Rejected);
                }
                self.core
                    .callback(true, |cx| app.on_shutdown(cx))
                    .map_err(FailureCause::Application)?;
                self.core.refresh_interests();
            }
            // Read the latch again: the hook or another thread may escalate.
            let deadline = control::lock(&self.core.admission)
                .shutdown
                .unwrap_or(deadline);
            crate::diagnostics::event!(
                trace,
                "osmocore_rs::runtime",
                operation = "drain_check",
                remaining_drain_ms = deadline
                    .map(|d| d.saturating_duration_since(Instant::now()).as_millis() as u64)
            );
            if deadline.is_none()
                || self.core.queued_outputs() == 0
                || deadline.is_some_and(|d| Instant::now() >= d)
            {
                self.core.report.timed_out = deadline.is_some_and(|d| Instant::now() >= d)
                    && self.core.queued_outputs() != 0;
                if self.core.report.timed_out {
                    crate::diagnostics::event!(
                        warn,
                        "osmocore_rs::runtime",
                        operation = "drain_timeout"
                    );
                }
                self.stop();
            }
        }
        Ok(())
    }
    fn commands<A: Application<Command = C>>(
        &mut self,
        app: &mut A,
    ) -> Result<(), FailureCause<A::Error>> {
        for _ in 0..self.core.config.commands_per_step {
            self.lifecycle_checkpoint(app)?;
            if self.core.state != Lifecycle::Running || self.core.normal_room() == 0 {
                break;
            }
            let Ok(envelope) = self.receiver.try_recv() else {
                break;
            };
            let receipt = control::ReceiptGuard::new(envelope.receipt);
            let result = envelope.context.scope(|| {
                self.core
                    .callback(false, |cx| app.on_command(cx, envelope.command))
            });
            receipt.resolve(if result.is_ok() {
                CommandStatus::Processed
            } else {
                CommandStatus::Failed
            });
            result.map_err(FailureCause::Application)?;
        }
        Ok(())
    }
    fn notifications<A: Application<Command = C>>(
        &mut self,
        app: &mut A,
        remaining: &mut usize,
    ) -> Result<(), FailureCause<A::Error>> {
        while *remaining != 0 {
            self.lifecycle_checkpoint(app)?;
            if self.core.state == Lifecycle::Stopped {
                break;
            }
            let Some(event) = self.core.pending.pop_front() else {
                break;
            };
            *remaining -= 1;
            if let OwnedEvent::Write(ref outcome) = event {
                self.core.release_message(outcome.resource.key());
            }
            let context = match &event {
                OwnedEvent::Write(w) => w.context.clone(),
                _ => TraceContext::capture(),
            };
            context
                .scope(|| {
                    self.core
                        .callback(false, |cx| app.on_event(cx, event.event()))
                })
                .map_err(FailureCause::Application)?;
        }
        Ok(())
    }
    fn step_inner<A: Application<Command = C>>(
        &mut self,
        app: &mut A,
        drivers: &mut DriverSet<'_, A>,
        max_wait: Option<Duration>,
    ) -> Result<StepOutcome, FailureCause<A::Error>> {
        let mut notifications_left = self.core.config.notifications_per_step;
        self.lifecycle_checkpoint(app)?;
        if self.core.state == Lifecycle::Stopped {
            return Ok(StepOutcome::Stopped);
        }
        self.notifications(app, &mut notifications_left)?;
        self.commands(app)?;
        let mut wait = self
            .core
            .config
            .max_poll_interval
            .min(max_wait.unwrap_or(Duration::MAX));
        if self.core.state == Lifecycle::Running {
            let driver_wait = self.core.drive(app, drivers)?;
            wait = wait.min(driver_wait);
        }
        self.lifecycle_checkpoint(app)?;
        if self.core.state == Lifecycle::Stopped {
            return Ok(StepOutcome::Stopped);
        }
        if !self.core.pending.is_empty()
            || self.core.resources.iter().flatten().any(|r| {
                r.read_ready && !r.paused && !r.eof && self.core.state == Lifecycle::Running
                    || r.write_ready && !r.output.is_empty()
            })
        {
            wait = Duration::ZERO;
        }
        // A full command quantum may leave queued work; never block behind it.
        if let Ok(e) = self.receiver.try_recv() {
            if self.core.state == Lifecycle::Running {
                let receipt = control::ReceiptGuard::new(e.receipt);
                let result = e.context.scope(|| {
                    self.core
                        .callback(false, |cx| app.on_command(cx, e.command))
                });
                receipt.resolve(if result.is_ok() {
                    CommandStatus::Processed
                } else {
                    CommandStatus::Failed
                });
                result.map_err(FailureCause::Application)?;
            } else {
                let _ = e.receipt.try_send(CommandStatus::Rejected);
            }
            wait = Duration::ZERO;
        }
        if let Some(Some(deadline)) = control::lock(&self.core.admission).shutdown {
            wait = wait.min(deadline.saturating_duration_since(Instant::now()));
        }
        self.core.refresh_interests();
        match self.core.poll.poll(&mut self.core.events, Some(wait)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(StepOutcome::Progress),
            Err(e) => return Err(FailureCause::Poll(e)),
        }
        for event in &self.core.events {
            crate::diagnostics::event!(trace, "osmocore_rs::runtime", operation = "readiness");
            if let Some(key) = self.core.tokens.get(&event.token()).copied()
                && let Some(r) = self
                    .core
                    .resources
                    .get_mut(key.slot)
                    .and_then(Option::as_mut)
                    .filter(|r| r.key == key)
            {
                r.read_ready |= event.is_readable() || event.is_read_closed() || event.is_error();
                r.write_ready |= event.is_writable() || event.is_write_closed() || event.is_error();
            }
        }
        self.commands(app)?;
        let count = self.core.resources.len();
        for offset in 0..count {
            self.lifecycle_checkpoint(app)?;
            if self.core.state == Lifecycle::Stopped {
                break;
            }
            let slot = (self.core.cursor + offset) % count;
            let key = self.core.resources[slot].as_ref().map(|r| r.key);
            if let Some(key) = key {
                self.core.service(key, app)?;
                self.notifications(app, &mut notifications_left)?;
            }
        }
        if count != 0 {
            self.core.cursor = (self.core.cursor + 1) % count;
        }
        self.notifications(app, &mut notifications_left)?;
        self.lifecycle_checkpoint(app)?;
        Ok(if self.core.state == Lifecycle::Stopped {
            StepOutcome::Stopped
        } else {
            StepOutcome::Progress
        })
    }
}
impl<C: Send + 'static> Drop for IoRuntime<C> {
    fn drop(&mut self) {
        self.stop();
    }
}
