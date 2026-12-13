// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(test)]
mod backend_tests;
#[cfg(test)]
mod boundedness_tests;
mod io_runtime;
#[cfg(test)]
mod notification_tests;
#[cfg(test)]
mod tests;

pub use io_runtime::IoRuntime;

use super::backend::Backend;
use super::{
    control::{self, Admission, Envelope},
    effects::{Effect, View},
    resource::{Resource, Socket, registration_io},
    *,
};
use mio::{Events, Token, Waker};
use std::{
    collections::{HashMap, VecDeque},
    io::{self, Read, Write},
    marker::PhantomData,
    net,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);
const WAKE: Token = Token(0);
pub(crate) struct RuntimeCore {
    config: RuntimeConfig,
    owner: u64,
    poll: Backend,
    events: Events,
    resources: Vec<Option<Resource>>,
    generations: Vec<u64>,
    tokens: HashMap<Token, Key>,
    next_token: usize,
    next_id: u64,
    state: Lifecycle,
    admission: Arc<Mutex<Admission>>,
    pending: VecDeque<OwnedEvent>,
    credits: HashMap<Key, (usize, usize)>,
    bytes: usize,
    messages: usize,
    cursor: usize,
    scratch: Vec<u8>,
    report: ShutdownReport,
    queue_saturated: bool,
}
enum OwnedEvent {
    Eof(TcpHandle),
    Oversized(UdpHandle),
    Transport(ResourceHandle, &'static str, io::Error),
    Write(WriteOutcome),
    Registered(RegistrationId, Result<ResourceHandle, RegistrationError>),
    EffectFailed(ResourceHandle, io::Error),
    Closed(ResourceHandle),
    Driver(&'static str, bool),
}
impl OwnedEvent {
    fn event(self) -> RuntimeEvent<'static> {
        match self {
            Self::Eof(h) => RuntimeEvent::PeerEof(h),
            Self::Oversized(h) => RuntimeEvent::OversizedDatagram(h),
            Self::Transport(resource, operation, source) => RuntimeEvent::TransportError {
                resource,
                operation,
                source,
            },
            Self::Write(w) => RuntimeEvent::Write(w),
            Self::Registered(request, result) => RuntimeEvent::Registered { request, result },
            Self::EffectFailed(resource, source) => RuntimeEvent::EffectFailed { resource, source },
            Self::Closed(h) => RuntimeEvent::Closed(h),
            Self::Driver(label, false) => RuntimeEvent::DriverProgress { label },
            Self::Driver(label, true) => RuntimeEvent::DriverDisabled { label },
        }
    }
}
impl RuntimeCore {
    fn normal_room(&self) -> usize {
        let normal = self
            .pending
            .iter()
            .filter(|e| !matches!(e, OwnedEvent::Write(_)))
            .count();
        self.config.notification_capacity.saturating_sub(normal)
    }
    fn get(&self, key: Key) -> Option<&Resource> {
        self.resources
            .get(key.slot)?
            .as_ref()
            .filter(|r| r.key == key)
    }
    fn get_mut(&mut self, key: Key) -> Option<&mut Resource> {
        self.resources
            .get_mut(key.slot)?
            .as_mut()
            .filter(|r| r.key == key)
    }
    fn allocate_token(&mut self) -> io::Result<Token> {
        let token = self.next_token;
        self.next_token = token
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Mio token space exhausted"))?;
        Ok(Token(token))
    }
    fn install(
        &mut self,
        socket: Socket,
        paused: bool,
    ) -> Result<ResourceHandle, RegistrationError> {
        if self.state != Lifecycle::Running || control::lock(&self.admission).shutdown.is_some() {
            return Err(RegistrationError::Rejected(Rejection::Lifecycle));
        }
        let slot = self
            .resources
            .iter()
            .enumerate()
            .find_map(|(i, r)| (r.is_none() && self.generations[i] < u64::MAX).then_some(i))
            .unwrap_or(self.resources.len());
        if slot >= self.config.max_resources {
            return Err(RegistrationError::Rejected(
                if self.resources.iter().flatten().count() >= self.config.max_resources {
                    Rejection::Capacity
                } else {
                    Rejection::Exhausted
                },
            ));
        }
        let generation = if slot == self.resources.len() {
            1
        } else {
            self.generations[slot] + 1
        };
        let key = Key {
            owner: self.owner,
            slot,
            generation,
        };
        let mut resource = Resource {
            key,
            socket,
            token: None,
            interest: None,
            paused,
            eof: false,
            close_after_flush: false,
            read_ready: !paused,
            write_ready: false,
            output: VecDeque::new(),
        };
        if let Some(interest) = resource.desired_interest(true) {
            let token = self
                .allocate_token()
                .map_err(|e| registration_io("token", e))?;
            self.poll
                .registry()
                .register(resource.source(), token, interest)
                .map_err(|e| registration_io("register", e))?;
            resource.token = Some(token);
            resource.interest = Some(interest);
            self.tokens.insert(token, key);
        }
        let handle = resource.handle();
        if slot == self.resources.len() {
            self.resources.push(Some(resource));
            self.generations.push(generation);
        } else {
            self.resources[slot] = Some(resource);
            self.generations[slot] = generation;
        }
        crate::diagnostics::event!(
            debug,
            "osmocore_rs::runtime",
            operation = "register",
            slot,
            generation
        );
        Ok(handle)
    }
    fn register_tcp(
        &mut self,
        socket: net::TcpStream,
        options: TcpResourceOptions,
    ) -> Result<TcpHandle, RegistrationError> {
        socket
            .set_nonblocking(true)
            .map_err(|e| registration_io("nonblocking", e))?;
        socket
            .set_nodelay(options.nodelay)
            .map_err(|e| registration_io("nodelay", e))?;
        match self.install(
            Socket::Tcp(mio::net::TcpStream::from_std(socket), options),
            options.read_paused,
        )? {
            ResourceHandle::Tcp(h) => Ok(h),
            _ => unreachable!(),
        }
    }
    fn register_udp(
        &mut self,
        socket: net::UdpSocket,
        options: UdpResourceOptions,
    ) -> Result<UdpHandle, RegistrationError> {
        socket
            .set_nonblocking(true)
            .map_err(|e| registration_io("nonblocking", e))?;
        let peer = match socket.peer_addr() {
            Ok(peer) => Some(peer),
            Err(e) if e.kind() == io::ErrorKind::NotConnected => None,
            Err(e) => return Err(registration_io("peer", e)),
        };
        match self.install(
            Socket::Udp(mio::net::UdpSocket::from_std(socket), peer),
            options.read_paused,
        )? {
            ResourceHandle::Udp(h) => Ok(h),
            _ => unreachable!(),
        }
    }
    fn register_listener(
        &mut self,
        socket: net::TcpListener,
        options: ListenerOptions,
    ) -> Result<ListenerHandle, RegistrationError> {
        socket
            .set_nonblocking(true)
            .map_err(|e| registration_io("nonblocking", e))?;
        match self.install(
            Socket::Listener(mio::net::TcpListener::from_std(socket), options),
            false,
        )? {
            ResourceHandle::Listener(h) => Ok(h),
            _ => unreachable!(),
        }
    }
    fn interest(&mut self, key: Key) -> io::Result<()> {
        let Some(resource) = self.get(key) else {
            return Ok(());
        };
        let listener_full = matches!(resource.socket, Socket::Listener(..))
            && self.resources.iter().flatten().count() >= self.config.max_resources;
        let desired = resource.desired_interest(self.state == Lifecycle::Running && !listener_full);
        if desired == resource.interest {
            return Ok(());
        }
        let new_token = if desired.is_some() && resource.token.is_none() {
            Some(self.allocate_token()?)
        } else {
            resource.token
        };
        let resource = self.resources[key.slot].as_mut().expect("live key");
        match (resource.token, desired) {
            (Some(token), Some(interest)) => {
                self.poll
                    .registry()
                    .reregister(resource.source(), token, interest)?
            }
            (None, Some(interest)) => {
                let token = new_token.expect("allocated token");
                self.poll
                    .registry()
                    .register(resource.source(), token, interest)?;
                self.tokens.insert(token, key);
                resource.token = Some(token);
            }
            (Some(token), None) => {
                self.poll.registry().deregister(resource.source())?;
                self.tokens.remove(&token);
                resource.token = None;
            }
            _ => {}
        }
        crate::diagnostics::event!(
            debug,
            "osmocore_rs::runtime",
            operation = "interest",
            slot = key.slot,
            generation = key.generation
        );
        resource.interest = desired;
        Ok(())
    }
    fn refresh_interests(&mut self) {
        for slot in 0..self.resources.len() {
            if self.normal_room() < 3 {
                break;
            }
            if let Some(key) = self.resources[slot].as_ref().map(|r| r.key)
                && let Err(source) = self.interest(key)
            {
                let handle = self.get(key).expect("live interest resource").handle();
                self.pending
                    .push_back(OwnedEvent::EffectFailed(handle, source));
                self.close(key, true);
            }
        }
    }
    fn callback<E>(
        &mut self,
        final_output: bool,
        callback: impl FnOnce(&mut RuntimeContext<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let view = self
            .resources
            .iter()
            .flatten()
            .map(|r| {
                let (bytes, messages) = self.credits.get(&r.key).copied().unwrap_or_default();
                (
                    r.key,
                    View {
                        handle: r.handle(),
                        bytes,
                        messages,
                        closed: false,
                        connected: matches!(r.socket, Socket::Udp(_, Some(_))),
                    },
                )
            })
            .collect();
        let mut config = self.config.clone();
        config.effects_per_callback = if final_output {
            config.shutdown_effects
        } else {
            config
                .effects_per_callback
                .min(self.normal_room().saturating_sub(1) / 2)
        };
        let accepting = final_output
            || self.state == Lifecycle::Running
                && control::lock(&self.admission).shutdown.is_none();
        let mut cx = RuntimeContext {
            config: &config,
            owner: self.owner,
            view,
            effects: Vec::new(),
            bytes: self.bytes,
            messages: self.messages,
            next_id: &mut self.next_id,
            accepting,
            registering: self.state == Lifecycle::Running && accepting,
        };
        crate::diagnostics::event!(
            trace,
            "osmocore_rs::runtime",
            operation = "callback",
            queue_bytes = self.bytes,
            queue_messages = self.messages
        );
        let result = catch_unwind(AssertUnwindSafe(|| callback(&mut cx)));
        let effects = std::mem::take(&mut cx.effects);
        drop(cx);
        match result {
            Ok(Ok(())) => {
                self.apply(effects, final_output);
                Ok(())
            }
            Ok(Err(e)) => {
                self.cancel_effects(effects);
                Err(e)
            }
            Err(panic) => {
                self.cancel_effects(effects);
                resume_unwind(panic)
            }
        }
    }
    fn cancel_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Send { resource, output } => {
                    self.messages += 1;
                    self.credits.entry(resource.key()).or_default().1 += 1;
                    self.pending.push_back(OwnedEvent::Write(WriteOutcome {
                        context: output.context,
                        id: output.id,
                        resource,
                        bytes_written: 0,
                        status: WriteStatus::Cancelled,
                    }));
                }
                Effect::Tcp(id, _, _) | Effect::Udp(id, _, _) | Effect::Listener(id, _, _) => {
                    self.pending.push_back(OwnedEvent::Registered(
                        id,
                        Err(RegistrationError::Rejected(Rejection::Cancelled)),
                    ));
                }
                _ => {}
            }
        }
    }
    fn apply(&mut self, effects: Vec<Effect>, final_output: bool) {
        for effect in effects {
            crate::diagnostics::event!(trace, "osmocore_rs::runtime", operation = "apply_effect");
            let latched = control::lock(&self.admission).shutdown.is_some();
            match effect {
                Effect::Send { resource, output } => {
                    let bytes = usize::from(output.message.capacity());
                    if (!final_output && latched) || self.get(resource.key()).is_none() {
                        self.messages += 1;
                        self.credits.entry(resource.key()).or_default().1 += 1;
                        self.pending.push_back(OwnedEvent::Write(WriteOutcome {
                            context: output.context,
                            id: output.id,
                            resource,
                            bytes_written: 0,
                            status: WriteStatus::Cancelled,
                        }));
                    } else {
                        self.bytes += bytes;
                        self.messages += 1;
                        let credit = self.credits.entry(resource.key()).or_default();
                        credit.0 += bytes;
                        credit.1 += 1;
                        let r = self.get_mut(resource.key()).expect("validated key");
                        r.output.push_back(output);
                        r.write_ready = true;
                    }
                }
                Effect::Close(handle) => self.close(handle.key(), true),
                Effect::Pause(handle, paused) => {
                    if let Some(r) = self.get_mut(handle.key()) {
                        r.paused = paused;
                        r.read_ready = !paused;
                    }
                }
                Effect::Tcp(id, socket, options) => {
                    let result = self.register_tcp(socket, options).map(ResourceHandle::Tcp);
                    self.pending.push_back(OwnedEvent::Registered(id, result));
                }
                Effect::Udp(id, socket, options) => {
                    let result = self.register_udp(socket, options).map(ResourceHandle::Udp);
                    self.pending.push_back(OwnedEvent::Registered(id, result));
                }
                Effect::Listener(id, socket, options) => {
                    let result = self
                        .register_listener(socket, options)
                        .map(ResourceHandle::Listener);
                    self.pending.push_back(OwnedEvent::Registered(id, result));
                }
                Effect::Shutdown(deadline) => {
                    let mut admission = control::lock(&self.admission);
                    admission.shutdown = Some(match admission.shutdown {
                        Some(None) => None,
                        Some(Some(old)) => deadline.map(|d| d.min(old)),
                        None => deadline,
                    });
                }
            }
        }
        self.saturation_transition();
    }
    fn saturation_transition(&mut self) {
        let saturated = self.bytes >= self.config.total_bytes
            || self.messages >= self.config.total_messages
            || self.credits.values().any(|(bytes, messages)| {
                *bytes >= self.config.per_resource_bytes
                    || *messages >= self.config.per_resource_messages
            });
        if saturated && !self.queue_saturated {
            crate::diagnostics::event!(
                warn,
                "osmocore_rs::runtime",
                operation = "queue_saturated",
                queue_bytes = self.bytes,
                queue_messages = self.messages
            );
        }
        self.queue_saturated = saturated;
    }
    fn release_message(&mut self, key: Key) {
        self.messages -= 1;
        if let Some(credit) = self.credits.get_mut(&key) {
            credit.1 -= 1;
            if credit.1 == 0 {
                self.credits.remove(&key);
            }
        }
        self.saturation_transition();
    }
    fn complete(&mut self, key: Key, output: super::resource::Output, status: WriteStatus) {
        let resource = self.get(key).expect("live output resource").handle();
        let bytes = usize::from(output.message.capacity());
        self.bytes -= bytes;
        self.credits.get_mut(&key).expect("output credit").0 -= bytes;
        output.context.scope(|| {
            crate::diagnostics::event!(
                debug,
                "osmocore_rs::runtime",
                operation = "write_complete",
                slot = key.slot,
                generation = key.generation,
                bytes_written = output.offset
            );
        });
        self.pending.push_back(OwnedEvent::Write(WriteOutcome {
            context: output.context,
            id: output.id,
            resource,
            bytes_written: output.offset,
            status,
        }));
    }
    fn close(&mut self, key: Key, notify: bool) {
        if self.get(key).is_none() {
            return;
        }
        while let Some(output) = self.get_mut(key).and_then(|r| r.output.pop_front()) {
            self.complete(key, output, WriteStatus::Cancelled);
        }
        let mut resource = self.resources[key.slot].take().expect("live resource");
        if let Some(token) = resource.token {
            self.tokens.remove(&token);
            if let Err(e) = self.poll.registry().deregister(resource.source())
                && notify
            {
                self.pending
                    .push_back(OwnedEvent::EffectFailed(resource.handle(), e));
            }
        }
        if notify {
            self.pending
                .push_back(OwnedEvent::Closed(resource.handle()));
        }
        for listener in self
            .resources
            .iter_mut()
            .flatten()
            .filter(|r| matches!(r.socket, Socket::Listener(..)) && !r.paused)
        {
            listener.read_ready = true;
        }
        crate::diagnostics::event!(
            debug,
            "osmocore_rs::runtime",
            operation = "close",
            slot = key.slot,
            generation = key.generation
        );
    }
    fn queued_outputs(&self) -> usize {
        self.resources
            .iter()
            .flatten()
            .map(|r| r.output.len())
            .sum()
    }
    fn stop(&mut self) {
        if self.state == Lifecycle::Stopped {
            return;
        }
        self.state = Lifecycle::Stopped;
        {
            let mut admission = control::lock(&self.admission);
            admission.state = Lifecycle::Stopped;
            admission.waker = None;
        }
        for slot in 0..self.resources.len() {
            if let Some(key) = self.resources[slot].as_ref().map(|r| r.key) {
                self.close(key, false);
            }
        }
        while let Some(event) = self.pending.pop_front() {
            match event {
                OwnedEvent::Write(outcome) => self.report.writes.push(outcome),
                OwnedEvent::Registered(id, outcome) => {
                    self.report.registrations.push((id, outcome))
                }
                _ => {}
            }
        }
        self.credits.clear();
        self.bytes = 0;
        self.messages = 0;
        crate::diagnostics::event!(
            debug,
            "osmocore_rs::runtime",
            operation = "stopped",
            timed_out = self.report.timed_out
        );
    }
    fn service<A: Application>(
        &mut self,
        key: Key,
        app: &mut A,
    ) -> Result<(), FailureCause<A::Error>> {
        let Some(r) = self.get(key) else {
            return Ok(());
        };
        if r.read_ready
            && !r.paused
            && !r.eof
            && self.state == Lifecycle::Running
            && control::lock(&self.admission).shutdown.is_none()
        {
            let mut scratch = std::mem::take(&mut self.scratch);
            let result = self.read(key, app, &mut scratch);
            self.scratch = scratch;
            result?;
        }
        if self.normal_room() < 3 {
            return Ok(());
        }
        self.write(key);
        if self
            .get(key)
            .is_some_and(|r| r.close_after_flush && r.output.is_empty())
            && self.normal_room() >= 2
        {
            self.close(key, true);
        }
        if let Err(source) = self.interest(key) {
            if let Some(r) = self.get(key) {
                self.pending
                    .push_back(OwnedEvent::EffectFailed(r.handle(), source));
            }
            self.close(key, true);
        }
        Ok(())
    }
    fn read<A: Application>(
        &mut self,
        key: Key,
        app: &mut A,
        scratch: &mut [u8],
    ) -> Result<(), FailureCause<A::Error>> {
        let mut bytes = 0;
        let mut accepts = 0;
        for _ in 0..self.config.io_calls_per_resource {
            if control::lock(&self.admission).shutdown.is_some() || self.normal_room() < 3 {
                break;
            }
            let limit = self
                .config
                .bytes_per_resource
                .saturating_sub(bytes)
                .min(scratch.len());
            if limit == 0 {
                break;
            }
            let max_datagram = self.config.max_datagram_size;
            let resource_count = self.resources.iter().flatten().count();
            let resource_cap = self.config.max_resources;
            let accept_cap = self.config.accepts_per_resource;
            let Some(r) = self
                .get_mut(key)
                .filter(|r| !r.paused && !r.eof && r.read_ready)
            else {
                break;
            };
            enum Input {
                Tcp(usize),
                Udp(usize, net::SocketAddr),
                Accepted(mio::net::TcpStream, net::SocketAddr, ListenerOptions),
            }
            let handle = r.handle();
            let input = match &mut r.socket {
                Socket::Tcp(socket, _) => socket.read(&mut scratch[..limit]).map(Input::Tcp),
                Socket::Udp(socket, _) => socket
                    .recv_from(&mut scratch[..max_datagram + 1])
                    .map(|(n, a)| Input::Udp(n, a)),
                Socket::Listener(socket, options) => {
                    if resource_count >= resource_cap {
                        r.read_ready = false;
                        break;
                    }
                    if accepts >= accept_cap {
                        break;
                    }
                    socket
                        .accept()
                        .map(|(s, a)| Input::Accepted(s, a, *options))
                }
            };
            match input {
                Ok(Input::Tcp(0)) => {
                    let r = self.get_mut(key).expect("read resource");
                    r.eof = true;
                    r.read_ready = false;
                    if let Socket::Tcp(_, options) = r.socket {
                        r.close_after_flush = !options.retain_write_half;
                    }
                    self.pending.push_back(OwnedEvent::Eof(TcpHandle(key)));
                    break;
                }
                Ok(Input::Tcp(n)) => {
                    crate::diagnostics::event!(
                        trace,
                        "osmocore_rs::net",
                        operation = "read",
                        resource_kind = "tcp",
                        slot = key.slot,
                        generation = key.generation,
                        bytes = n
                    );
                    bytes += n;
                    self.callback(false, |cx| {
                        app.on_event(
                            cx,
                            RuntimeEvent::TcpBytes {
                                stream: TcpHandle(key),
                                bytes: &scratch[..n],
                            },
                        )
                    })
                    .map_err(FailureCause::Application)?;
                }
                Ok(Input::Udp(n, source)) => {
                    crate::diagnostics::event!(
                        trace,
                        "osmocore_rs::net",
                        operation = "receive",
                        resource_kind = "udp",
                        slot = key.slot,
                        generation = key.generation,
                        bytes = n
                    );
                    bytes += n;
                    if n > max_datagram {
                        self.pending
                            .push_back(OwnedEvent::Oversized(UdpHandle(key)));
                    } else {
                        self.callback(false, |cx| {
                            app.on_event(
                                cx,
                                RuntimeEvent::UdpDatagram {
                                    socket: UdpHandle(key),
                                    bytes: &scratch[..n],
                                    source,
                                },
                            )
                        })
                        .map_err(FailureCause::Application)?;
                    }
                }
                Ok(Input::Accepted(socket, peer, options)) => {
                    accepts += 1;
                    // Mio's accept creates a nonblocking source on every platform.
                    // Set the accepted stream option explicitly before installation.
                    let result = socket
                        .set_nodelay(options.accepted.nodelay)
                        .map_err(|e| registration_io("accepted_nodelay", e))
                        .and_then(|()| self.install(Socket::Tcp(socket, options.accepted), true));
                    match result {
                        Ok(ResourceHandle::Tcp(stream)) => {
                            self.callback(false, |cx| {
                                app.on_event(
                                    cx,
                                    RuntimeEvent::Accepted {
                                        listener: ListenerHandle(key),
                                        stream,
                                        peer,
                                    },
                                )
                            })
                            .map_err(FailureCause::Application)?;
                            // Setup callback may close or explicitly pause the stream.
                            // Accepted streams start paused; app resumes when configured.
                        }
                        Err(RegistrationError::Io { source, .. }) => self
                            .pending
                            .push_back(OwnedEvent::Transport(handle, "accept_setup", source)),
                        _ => {}
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if let Some(r) = self.get_mut(key) {
                        r.read_ready = false;
                    }
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    crate::diagnostics::event!(warn, "osmocore_rs::net", operation = "read_failure", slot = key.slot, generation = key.generation, error_category = ?e.kind());
                    self.pending
                        .push_back(OwnedEvent::Transport(handle, "read", e));
                    self.close(key, true);
                    break;
                }
            }
        }
        Ok(())
    }
    fn write(&mut self, key: Key) {
        let mut bytes = 0;
        for _ in 0..self.config.io_calls_per_resource {
            let limit = self.config.bytes_per_resource.saturating_sub(bytes);
            if limit == 0 {
                break;
            }
            let Some(r) = self.get_mut(key).filter(|r| r.write_ready) else {
                break;
            };
            let Some(front) = r.output.front_mut() else {
                break;
            };
            let is_tcp = matches!(r.socket, Socket::Tcp(..));
            let result = super::output::attempt(front, is_tcp, limit, |data, destination| {
                match &mut r.socket {
                    Socket::Tcp(socket, _) => socket.write(data),
                    Socket::Udp(socket, _) => match destination {
                        Some(destination) => socket.send_to(data, destination),
                        None => socket.send(data),
                    },
                    Socket::Listener(..) => unreachable!("listener has no output"),
                }
            });
            match result {
                super::output::Attempt::Progress(n) => bytes += n,
                super::output::Attempt::Complete(n) => {
                    bytes += n;
                    let output = self
                        .get_mut(key)
                        .expect("write resource")
                        .output
                        .pop_front()
                        .expect("write entry");
                    self.complete(key, output, WriteStatus::Complete);
                }
                super::output::Attempt::Blocked => {
                    self.get_mut(key).expect("write resource").write_ready = false;
                    break;
                }
                super::output::Attempt::Interrupted => continue,
                super::output::Attempt::Failed(e) => {
                    let output = self
                        .get_mut(key)
                        .expect("write resource")
                        .output
                        .pop_front()
                        .expect("write entry");
                    self.complete(key, output, WriteStatus::Failed(e));
                    if is_tcp {
                        self.close(key, true);
                        break;
                    }
                }
            }
        }
    }
    fn drive<A: Application>(
        &mut self,
        app: &mut A,
        drivers: &mut DriverSet<'_, A>,
    ) -> Result<Duration, FailureCause<A::Error>> {
        let count = drivers.entries.len();
        for offset in 0..count.min(self.config.driver_invocations_per_step) {
            if control::lock(&self.admission).shutdown.is_some() || self.normal_room() < 3 {
                break;
            }
            let index = (drivers.cursor + offset) % count;
            let entry = &mut drivers.entries[index];
            if entry.disabled {
                continue;
            }
            crate::diagnostics::event!(
                trace,
                "osmocore_rs::runtime",
                operation = "driver_check",
                driver_label = entry.label
            );
            let result = entry.driver.prepare(app).and_then(|_| {
                let mut progress = DriverProgress::Idle;
                self.callback(false, |cx| {
                    progress = entry.driver.drive(app, cx)?;
                    Ok(())
                })
                .map(|()| {
                    if progress == DriverProgress::Progress {
                        self.pending
                            .push_back(OwnedEvent::Driver(entry.label, false));
                    }
                })
            });
            if let Err(failure) = result {
                crate::diagnostics::event!(
                    warn,
                    "osmocore_rs::runtime",
                    operation = "driver_failure",
                    driver_label = entry.label
                );
                if entry.policy == DriverFailurePolicy::Optional {
                    entry.disabled = true;
                    entry.failure = Some(failure);
                    self.pending
                        .push_back(OwnedEvent::Driver(entry.label, true));
                } else {
                    return Err(FailureCause::Driver {
                        label: entry.label,
                        failure,
                    });
                }
            }
        }
        if count != 0 {
            drivers.cursor =
                (drivers.cursor + self.config.driver_invocations_per_step.min(count)) % count;
        }
        let mut wait = self.config.max_poll_interval;
        for entry in &mut drivers.entries {
            if entry.disabled {
                continue;
            }
            match entry.driver.prepare(app) {
                Ok(WakeHint::After(d)) => wait = wait.min(d),
                Ok(_) => {}
                Err(failure) => {
                    if entry.policy == DriverFailurePolicy::Optional {
                        entry.disabled = true;
                        entry.failure = Some(failure);
                        if self.normal_room() != 0 {
                            self.pending
                                .push_back(OwnedEvent::Driver(entry.label, true));
                        }
                    } else {
                        return Err(FailureCause::Driver {
                            label: entry.label,
                            failure,
                        });
                    }
                }
            }
        }
        Ok(wait)
    }
}
