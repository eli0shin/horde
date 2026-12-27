use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use herdr_proto::methods::EventsSubscribe;
use herdr_proto::{Changes, Hello, Snapshot, TerminalSet};

use crate::connection::{Canceller, ConnectOptions, Connection};
use crate::error::Error;
use crate::flow::Health;
use crate::observer::{Observer, Step};
use crate::stream::{EventItem, EventStream};
use crate::transport::Transport;
use crate::{Wake, no_wake};

const PUMP_TICK: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backoff {
    pub first: Duration,
    pub max: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff {
            first: Duration::from_millis(250),
            max: Duration::from_secs(1),
        }
    }
}

impl Backoff {
    pub fn delay(&self, failures: u32) -> Duration {
        let factor = 1u32.checked_shl(failures.min(16)).unwrap_or(u32::MAX);
        self.first.saturating_mul(factor).min(self.max)
    }
}

#[derive(Clone, Debug)]
pub struct SupervisorOptions {
    pub transport: Transport,
    pub connect: ConnectOptions,
    pub backoff: Backoff,
    pub observer: Observer,
}

impl SupervisorOptions {
    pub fn new(transport: Transport) -> Self {
        SupervisorOptions {
            transport,
            connect: ConnectOptions::default(),
            backoff: Backoff::default(),
            observer: Observer::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Update {
    Connected {
        generation: u64,
        hello: Box<Hello>,
    },
    Changed {
        generation: u64,
        changes: Changes,
    },
    Waiting {
        generation: u64,
        waiting: bool,
    },
    /// It has stopped answering, and another is being opened beside it.
    Replacing {
        generation: u64,
        replacing: bool,
    },
    Lost {
        generation: u64,
        error: Error,
    },
    Unavailable {
        error: Error,
        retry_in: Duration,
    },
}

pub struct Supervisor {
    shared: Arc<Shared>,
    updates: mpsc::Receiver<Update>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct SupervisorHandle {
    shared: Arc<Shared>,
}

pub(crate) type Poke = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    wake: Wake,
    pokes: Mutex<Vec<Weak<dyn Fn() + Send + Sync>>>,
}

#[derive(Default)]
struct State {
    stop: bool,
    generation: u64,
    connection: Option<Connection>,
    dialing: Option<Arc<Dial>>,
    renew: bool,
    refused: bool,
    terminals: TerminalSet,
}

#[derive(Default)]
struct Dial {
    cancelled: AtomicBool,
    opening: Mutex<Option<Canceller>>,
}

impl Dial {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(opening) = lock(&self.opening).take() {
            opening.cancel();
        }
    }

    fn ending(&self) -> Option<String> {
        lock(&self.opening).as_ref()?.ending()
    }

    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn opening(&self, canceller: Canceller) -> bool {
        *lock(&self.opening) = Some(canceller);
        !self.cancelled()
    }
}

struct Dialed {
    took: Duration,
    connection: Connection,
    snapshot: Snapshot,
    events: EventStream,
}

struct Beside {
    dial: Arc<Dial>,
    answer: mpsc::Receiver<Result<Dialed, Error>>,
    ready: Option<Result<Dialed, Error>>,
}

impl Beside {
    fn start(shared: &Arc<Shared>, options: &SupervisorOptions) -> Option<Beside> {
        let dial = shared.dial()?;
        let (tx, answer) = mpsc::channel();
        let (shared, options, dialing) = (shared.clone(), options.clone(), dial.clone());
        std::thread::Builder::new()
            .name("hc-beside".into())
            .spawn(move || {
                let _ = tx.send(connect(&shared, &options, &dialing));
            })
            .ok()?;
        Some(Beside {
            dial,
            answer,
            ready: None,
        })
    }

    fn poll(&mut self) -> Option<&Result<Dialed, Error>> {
        if self.ready.is_none() {
            self.ready = match self.answer.try_recv() {
                Ok(answer) => Some(answer),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(Error::Closed)),
            };
        }
        self.ready.as_ref()
    }

    fn finish(mut self) -> Result<Dialed, Error> {
        self.ready
            .take()
            .unwrap_or_else(|| self.answer.recv().unwrap_or(Err(Error::Closed)))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Supervisor {
    pub fn start(options: SupervisorOptions, wake: Wake) -> Supervisor {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            wake,
            pokes: Mutex::new(Vec::new()),
        });
        let (tx, updates) = mpsc::channel();
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("hc-supervisor".into())
                .spawn(move || run(&shared, &options, &tx))
                .expect("spawning the supervisor thread")
        };
        Supervisor {
            shared,
            updates,
            thread: Some(thread),
        }
    }

    pub fn try_recv(&self) -> Option<Update> {
        self.updates.try_recv().ok()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Option<Update> {
        self.updates.recv_timeout(timeout).ok()
    }

    pub fn handle(&self) -> SupervisorHandle {
        SupervisorHandle {
            shared: self.shared.clone(),
        }
    }

    pub fn connection(&self) -> Option<Connection> {
        self.handle().connection()
    }

    pub fn generation(&self) -> u64 {
        self.handle().generation()
    }

    pub fn with_terminals<R>(&self, f: impl FnOnce(&TerminalSet) -> R) -> R {
        self.handle().with_terminals(f)
    }

    pub fn network_changed(&self) {
        self.handle().network_changed();
    }

    /// Whether the last connect was answered with a refusal.
    pub fn refused(&self) -> bool {
        lock(&self.shared.state).refused
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    /// Stops, and drops what was sent and hasn't arrived.
    pub fn abandon(mut self) {
        if let Some(connection) = self.connection() {
            connection.abandon();
        }
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let (connection, dialing) = {
            let mut state = lock(&self.shared.state);
            state.stop = true;
            (state.connection.take(), state.dialing.take())
        };
        self.shared.changed.notify_all();
        if let Some(dialing) = dialing {
            dialing.cancel();
        }
        if let Some(connection) = connection {
            connection.close();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl SupervisorHandle {
    pub fn connection(&self) -> Option<Connection> {
        lock(&self.shared.state).connection.clone()
    }

    pub fn generation(&self) -> u64 {
        lock(&self.shared.state).generation
    }

    pub fn with_terminals<R>(&self, f: impl FnOnce(&TerminalSet) -> R) -> R {
        f(&lock(&self.shared.state).terminals)
    }

    pub fn network_changed(&self) {
        let Some(connection) = self.connection() else {
            self.shared.renew(None);
            return;
        };
        if connection.route().is_some_and(|route| route.left()) {
            self.shared.renew(Some(connection.generation()));
            return;
        }
        if let Some(dialing) = &lock(&self.shared.state).dialing {
            dialing.cancel();
        }
        connection.ask();
    }

    pub(crate) fn on_poke(&self, poke: &Poke) {
        let mut pokes = lock(&self.shared.pokes);
        pokes.retain(|p| p.strong_count() > 0);
        pokes.push(Arc::downgrade(poke));
    }
}

impl Shared {
    fn stopped(&self) -> bool {
        lock(&self.state).stop
    }

    fn renew(&self, only: Option<u64>) {
        let (connection, dialing) = {
            let mut state = lock(&self.state);
            let current = state.connection.as_ref().map(Connection::generation);
            if state.stop || only.is_some_and(|g| current != Some(g)) {
                return;
            }
            state.renew = true;
            (state.connection.clone(), state.dialing.clone())
        };
        self.changed.notify_all();
        if let Some(dialing) = dialing {
            dialing.cancel();
        }
        if let Some(connection) = connection {
            connection.abandon();
        }
    }

    fn dial(&self) -> Option<Arc<Dial>> {
        let mut state = lock(&self.state);
        if state.stop {
            return None;
        }
        let dial = Arc::new(Dial::default());
        state.dialing = Some(dial.clone());
        Some(dial)
    }

    fn poke(&self) {
        let pokes: Vec<_> = lock(&self.pokes).iter().filter_map(Weak::upgrade).collect();
        for poke in pokes {
            poke();
        }
    }

    fn sleep(&self, delay: Duration) -> bool {
        let state = lock(&self.state);
        let (state, _) = self
            .changed
            .wait_timeout_while(state, delay, |s| !s.stop && !s.renew)
            .unwrap_or_else(PoisonError::into_inner);
        state.stop
    }
}

fn run(shared: &Arc<Shared>, options: &SupervisorOptions, updates: &mpsc::Sender<Update>) {
    let post = |update: Update| {
        let _ = updates.send(update);
        (shared.wake)();
    };
    let mut failures = 0u32;
    let mut beside: Option<Beside> = None;
    let mut slowest = Duration::ZERO;
    while !shared.stopped() {
        let dialed = match beside.take() {
            Some(beside) => beside.finish(),
            None => {
                lock(&shared.state).renew = false;
                let Some(dial) = shared.dial() else { return };
                connect(shared, options, &dial)
            }
        };
        match dialed.and_then(|dialed| publish(shared, options, dialed)) {
            Ok((connection, events)) => {
                failures = 0;
                connection.expect_slow(slowest);
                let generation = connection.generation();
                post(Update::Connected {
                    generation,
                    hello: Box::new(connection.hello().clone()),
                });
                shared.poke();
                let ended = pump(shared, options, &connection, events, &post);
                let renewed = {
                    let mut state = lock(&shared.state);
                    if state
                        .connection
                        .as_ref()
                        .is_some_and(|c| c.generation() == generation)
                    {
                        state.connection = None;
                    }
                    state.renew
                };
                if shared.stopped() {
                    connection.close();
                    return;
                }
                slowest = connection.slowest();
                connection.abandon();
                let error = if renewed {
                    network_changed()
                } else {
                    beside = ended.beside;
                    ended.error
                };
                let why = match connection.ending() {
                    _ if renewed => error.for_log(),
                    _ if ended.quiet => "it stopped answering".into(),
                    Some(ending) => ending,
                    None => error.for_log(),
                };
                options.observer.see(Step::Lost { why });
                post(Update::Lost { generation, error });
            }
            Err(_) if lock(&shared.state).renew => failures = 0,
            Err(error) => {
                let retry_in = options.backoff.delay(failures);
                failures = failures.saturating_add(1);
                if shared.stopped() {
                    return;
                }
                lock(&shared.state).refused = error.is_refusal();
                post(Update::Unavailable { error, retry_in });
                if shared.sleep(retry_in) {
                    return;
                }
            }
        }
    }
}

fn connect(shared: &Shared, options: &SupervisorOptions, dial: &Dial) -> Result<Dialed, Error> {
    let started = Instant::now();
    options.observer.see(Step::Connecting);
    let dialed = open(shared, options, dial, started);
    if let Err(error) = &dialed {
        options.observer.see(if dial.cancelled() {
            Step::Stopped {
                after: started.elapsed(),
            }
        } else {
            let ending = match error {
                Error::Lost | Error::Io(_) => dial.ending(),
                _ => None,
            };
            Step::Failed {
                why: ending.unwrap_or_else(|| error.for_log()),
            }
        });
    }
    dialed
}

fn open(
    shared: &Shared,
    options: &SupervisorOptions,
    dial: &Dial,
    started: Instant,
) -> Result<Dialed, Error> {
    let connect = ConnectOptions {
        generation: lock(&shared.state).generation + 1,
        wake: shared.wake.clone(),
        ..options.connect.clone()
    };
    let connection = Connection::open_cancellable(
        &options.transport,
        &connect,
        &|canceller| dial.opening(canceller),
        &|| dial.cancelled(),
    )?;
    let subscribed = connection
        .subscribe_with(EventsSubscribe::default(), no_wake())
        .wait();
    match subscribed {
        Ok((snapshot, events)) if !dial.cancelled() => Ok(Dialed {
            took: started.elapsed(),
            connection,
            snapshot,
            events,
        }),
        Ok(_) => Err(Error::Closed),
        Err(error) => {
            connection.close();
            Err(error)
        }
    }
}

fn publish(
    shared: &Shared,
    options: &SupervisorOptions,
    dialed: Dialed,
) -> Result<(Connection, EventStream), Error> {
    let Dialed {
        took,
        connection,
        snapshot,
        events,
    } = dialed;
    let mut state = lock(&shared.state);
    state.dialing = None;
    if state.stop || state.renew {
        drop(state);
        connection.close();
        options.observer.see(Step::Stopped { after: took });
        return Err(Error::Closed);
    }
    state.refused = false;
    state.generation = connection.generation();
    state.terminals = TerminalSet::new(snapshot.seq, snapshot.terminals);
    state.connection = Some(connection.clone());
    drop(state);
    options.observer.see(Step::Connected {
        peer: connection.route().map(|route| route.peer),
        took,
    });
    Ok((connection, events))
}

fn network_changed() -> Error {
    Error::from(std::io::Error::other("the network changed"))
}

struct Ended {
    error: Error,
    quiet: bool,
    beside: Option<Beside>,
}

struct Watch<'a> {
    shared: &'a Arc<Shared>,
    options: &'a SupervisorOptions,
    connection: &'a Connection,
    waiting: bool,
    replacing: bool,
    beside: Option<Beside>,
    failures: u32,
    retry_at: Option<Instant>,
}

impl Watch<'_> {
    fn check(&mut self, post: &dyn Fn(Update)) -> bool {
        let health = self.connection.check();
        let waiting = health != Health::Answering;
        if waiting != self.waiting {
            self.waiting = waiting;
            self.options.observer.see(if waiting {
                Step::Quiet
            } else {
                Step::Answering
            });
            post(Update::Waiting {
                generation: self.connection.generation(),
                waiting,
            });
        }
        let replacing = health == Health::Gone;
        if replacing != self.replacing {
            self.replacing = replacing;
            post(Update::Replacing {
                generation: self.connection.generation(),
                replacing,
            });
        }
        if !replacing {
            if let Some(mut beside) = self.beside.take() {
                beside.dial.cancel();
                if let Some(Ok(unused)) = beside.poll() {
                    self.options
                        .observer
                        .see(Step::Stopped { after: unused.took });
                }
            }
            self.failures = 0;
            self.retry_at = None;
            return false;
        }
        match self.beside.as_mut().map(Beside::poll) {
            Some(Some(Ok(_))) => return true,
            Some(Some(Err(_))) => {
                self.beside = None;
                self.retry_at = Some(Instant::now() + self.options.backoff.delay(self.failures));
                self.failures = self.failures.saturating_add(1);
            }
            Some(None) => {}
            None if self.retry_at.is_none_or(|at| Instant::now() >= at) => {
                self.beside = Beside::start(self.shared, self.options);
            }
            None => {}
        }
        false
    }
}

fn pump(
    shared: &Arc<Shared>,
    options: &SupervisorOptions,
    connection: &Connection,
    mut events: EventStream,
    post: &dyn Fn(Update),
) -> Ended {
    let generation = connection.generation();
    let mut watch = Watch {
        shared,
        options,
        connection,
        waiting: false,
        replacing: false,
        beside: None,
        failures: 0,
        retry_at: None,
    };
    loop {
        if watch.check(post) {
            return Ended {
                error: Error::Lost,
                quiet: true,
                beside: watch.beside,
            };
        }
        let Some(first) = events.next_timeout(PUMP_TICK) else {
            if shared.stopped() {
                return Ended {
                    error: Error::Closed,
                    quiet: false,
                    beside: None,
                };
            }
            continue;
        };
        let mut changes = Changes::default();
        let mut membership = false;
        let mut end = None;
        {
            let mut state = lock(&shared.state);
            let mut item = Some(first);
            while let Some(next) = item.take() {
                match next {
                    EventItem::Notification(notification) => {
                        let before = state.terminals.len();
                        state.terminals.apply_into(notification, &mut changes);
                        membership |= state.terminals.len() != before;
                    }
                    EventItem::Malformed(_) => {}
                    EventItem::Closed(_) => {
                        end = Some(Error::Protocol("the core ended the subscription".into()));
                        break;
                    }
                    EventItem::Lost => {
                        end = Some(Error::Lost);
                        break;
                    }
                }
                item = events.try_next();
            }
        }
        membership |= !changes.removed.is_empty() || changes.resynced;
        if !changes.is_empty() {
            post(Update::Changed {
                generation,
                changes,
            });
        }
        if membership {
            shared.poke();
        }
        if let Some(error) = end {
            return Ended {
                error,
                quiet: false,
                beside: watch.beside,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::Patience;
    use herdr_proto::methods::TerminalAttach;

    #[test]
    fn backoff_doubles_up_to_its_cap() {
        let backoff = Backoff {
            first: Duration::from_millis(250),
            max: Duration::from_secs(1),
        };
        let delays: Vec<_> = (0..5).map(|n| backoff.delay(n).as_millis()).collect();
        assert_eq!(delays, [250, 500, 1000, 1000, 1000]);
        assert_eq!(backoff.delay(u32::MAX), Duration::from_secs(1));
    }

    const PROMPT: Duration = Duration::from_secs(2);

    fn timed(f: impl FnOnce()) -> Duration {
        let start = std::time::Instant::now();
        f();
        start.elapsed()
    }

    #[cfg(unix)]
    #[test]
    fn stopping_ends_a_connect_stuck_in_its_handshake() {
        let core = crate::test_core::FakeCore::serve(|peer| peer.hold());
        let supervisor = Supervisor::start(SupervisorOptions::new(core.transport()), no_wake());
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            supervisor.try_recv().is_none(),
            "the handshake should still be waiting"
        );
        let took = timed(|| supervisor.stop());
        assert!(took < PROMPT, "stop took {took:?}");
    }

    #[cfg(unix)]
    #[test]
    fn dropping_ends_a_connect_stuck_in_its_subscribe() {
        let core = crate::test_core::FakeCore::serve(|mut peer| {
            if peer.answer_hello().is_some() {
                peer.ignore();
            }
        });
        let supervisor = Supervisor::start(SupervisorOptions::new(core.transport()), no_wake());
        std::thread::sleep(Duration::from_millis(200));
        assert!(
            supervisor.try_recv().is_none(),
            "the subscribe should still be waiting"
        );
        assert!(supervisor.connection().is_none());
        let took = timed(|| drop(supervisor));
        assert!(took < PROMPT, "drop took {took:?}");
    }

    fn probed_core(answers: bool) -> (crate::test_core::FakeCore, Arc<Mutex<u32>>) {
        let connections = Arc::new(Mutex::new(0));
        let counted = connections.clone();
        let core = crate::test_core::FakeCore::serve(move |mut peer| {
            *lock(&counted) += 1;
            peer.answer_hello();
            let Some(subscribe) = peer.message() else {
                return;
            };
            peer.reply(
                &subscribe["id"],
                serde_json::json!({"seq": 0, "terminals": [], "channel": 1}),
            );
            while let Some(message) = peer.message() {
                if answers && message["method"] == "server.status" {
                    peer.reply(&message["id"], serde_json::json!({"version": "0.1.22"}));
                }
            }
        });
        (core, connections)
    }

    fn quick(transport: Transport) -> SupervisorOptions {
        let mut options = SupervisorOptions::new(transport);
        options.connect.patience = Patience {
            ask_after: Duration::from_millis(100),
            waiting_after: Duration::from_millis(100),
            gone_after: Duration::from_millis(300),
        };
        options
    }

    fn next_connected(supervisor: &Supervisor) -> u64 {
        loop {
            match supervisor.recv_timeout(Duration::from_secs(5)) {
                Some(Update::Connected { generation, .. }) => return generation,
                Some(Update::Changed { .. }) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    fn waits(supervisor: &Supervisor, expected: bool) {
        match supervisor.recv_timeout(Duration::from_secs(5)) {
            Some(Update::Waiting { waiting, .. }) => assert_eq!(waiting, expected),
            other => panic!("{other:?}"),
        }
    }

    fn replaces(supervisor: &Supervisor, expected: bool) {
        match supervisor.recv_timeout(Duration::from_secs(5)) {
            Some(Update::Replacing { replacing, .. }) => assert_eq!(replacing, expected),
            other => panic!("{other:?}"),
        }
    }

    fn type_into(supervisor: &Supervisor) -> crate::AttachStream {
        let connection = supervisor.connection().expect("connected");
        let stream = connection
            .attach(TerminalAttach {
                terminal: "t1".into(),
                ..Default::default()
            })
            .wait()
            .expect("attached");
        stream.input(b"a");
        stream
    }

    #[cfg(unix)]
    #[test]
    fn whats_typed_has_arrived_once_the_core_answers_something_sent_after_it() {
        let core = crate::test_core::FakeCore::serve(|mut peer| {
            peer.answer_hello();
            let mut answered = 0;
            while let Some(message) = peer.message() {
                match message["method"].as_str() {
                    Some("events.subscribe") => peer.reply(
                        &message["id"],
                        serde_json::json!({"seq": 0, "terminals": [], "channel": 1}),
                    ),
                    Some("terminal.attach") => peer.attached(&message["id"], 2),
                    _ if answered == 0 => {
                        answered += 1;
                        peer.reply(&message["id"], serde_json::json!({}))
                    }
                    _ => None,
                };
            }
        });
        let supervisor = Supervisor::start(SupervisorOptions::new(core.transport()), no_wake());
        assert_eq!(next_connected(&supervisor), 1);
        let control = type_into(&supervisor).control();
        let first = control.mark();
        assert!(!first.arrived());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !first.arrived() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(first.arrived());
        control.input(b"b");
        let second = control.mark();
        assert!(matches!(
            supervisor.recv_timeout(Duration::from_secs(10)),
            Some(Update::Waiting { waiting: true, .. })
        ));
        assert!(first.arrived() && !second.arrived());
    }

    #[cfg(unix)]
    #[test]
    fn a_key_a_dead_connection_never_answers_gets_it_replaced_in_seconds() {
        let core = crate::test_core::FakeCore::serve(|mut peer| {
            peer.answer_hello();
            while let Some(message) = peer.message() {
                match message["method"].as_str() {
                    Some("events.subscribe") => peer.reply(
                        &message["id"],
                        serde_json::json!({"seq": 0, "terminals": [], "channel": 1}),
                    ),
                    Some("terminal.attach") => {
                        peer.attached(&message["id"], 2);
                        return peer.ignore();
                    }
                    _ => None,
                };
            }
        });
        let supervisor = Supervisor::start(SupervisorOptions::new(core.transport()), no_wake());
        assert_eq!(next_connected(&supervisor), 1);
        let _stream = type_into(&supervisor);
        let typed = Instant::now();
        waits(&supervisor, true);
        assert!(typed.elapsed() < Duration::from_secs(4));
        replaces(&supervisor, true);
        assert!(matches!(
            supervisor.recv_timeout(Duration::from_secs(5)),
            Some(Update::Lost { generation: 1, .. })
        ));
        assert_eq!(next_connected(&supervisor), 2);
        assert!(
            typed.elapsed() < Duration::from_secs(8),
            "took {:?}",
            typed.elapsed()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_connection_that_answers_first_is_kept_time_after_time() {
        const SLOW: Duration = Duration::from_millis(1200);
        let dials = Arc::new(Mutex::new(0));
        let counted = dials.clone();
        let core = crate::test_core::FakeCore::serve(move |mut peer| {
            let first = {
                let mut dials = lock(&counted);
                *dials += 1;
                *dials == 1
            };
            if !first {
                std::thread::sleep(SLOW * 2);
            }
            peer.answer_hello();
            while let Some(message) = peer.message() {
                let id = &message["id"];
                match message["method"].as_str() {
                    Some("events.subscribe") => peer.reply(
                        id,
                        serde_json::json!({"seq": 0, "terminals": [], "channel": 1}),
                    ),
                    Some("terminal.attach") => peer.attached(id, 2),
                    Some("server.status") => {
                        std::thread::sleep(SLOW);
                        peer.reply(id, serde_json::json!({"version": "0.1.22"}))
                    }
                    _ => None,
                };
            }
        });
        let supervisor = Supervisor::start(quick(core.transport()), no_wake());
        assert_eq!(next_connected(&supervisor), 1);
        let stream = type_into(&supervisor);
        waits(&supervisor, true);
        replaces(&supervisor, true);
        waits(&supervisor, false);
        replaces(&supervisor, false);
        for _ in 0..3 {
            stream.input(b"b");
            assert!(
                supervisor.recv_timeout(SLOW * 3 / 2).is_none(),
                "a link known to be slow isn't suspected again"
            );
        }
        assert_eq!(supervisor.generation(), 1);
        assert_eq!(*lock(&dials), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_network_change_keeps_a_connection_that_answers() {
        let (core, connections) = probed_core(true);
        let supervisor = Supervisor::start(quick(core.transport()), no_wake());
        assert_eq!(next_connected(&supervisor), 1);
        supervisor.network_changed();
        assert!(
            supervisor.recv_timeout(Duration::from_secs(1)).is_none(),
            "the connection answered, so it stays"
        );
        assert_eq!(supervisor.generation(), 1);
        assert_eq!(*lock(&connections), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_network_change_replaces_a_connection_that_doesnt_answer() {
        let (core, connections) = probed_core(false);
        let supervisor = Supervisor::start(quick(core.transport()), no_wake());
        assert_eq!(next_connected(&supervisor), 1);
        let started = std::time::Instant::now();
        supervisor.network_changed();
        waits(&supervisor, true);
        replaces(&supervisor, true);
        match supervisor.recv_timeout(Duration::from_secs(5)) {
            Some(Update::Lost {
                generation: 1,
                error,
            }) => {
                assert_eq!(error.to_string(), "lost the core");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(next_connected(&supervisor), 2);
        assert!(started.elapsed() < PROMPT, "took {:?}", started.elapsed());
        assert_eq!(*lock(&connections), 2);
    }

    fn observed(options: &mut SupervisorOptions) -> mpsc::Receiver<Step> {
        let (tx, steps) = mpsc::channel();
        options.observer = Observer::new(move |step| {
            let _ = tx.send(step);
        });
        steps
    }

    fn next(steps: &mpsc::Receiver<Step>) -> Step {
        steps
            .recv_timeout(Duration::from_secs(5))
            .expect("another step")
    }

    #[cfg(unix)]
    #[test]
    fn an_observer_sees_a_connection_come_go_quiet_and_be_replaced() {
        let (core, _) = probed_core(false);
        let mut options = quick(core.transport());
        let steps = observed(&mut options);
        let supervisor = Supervisor::start(options, no_wake());
        assert_eq!(next(&steps), Step::Connecting);
        assert!(matches!(next(&steps), Step::Connected { .. }));
        supervisor.network_changed();
        assert_eq!(next(&steps), Step::Quiet);
        assert_eq!(next(&steps), Step::Connecting);
        let why = "it stopped answering".to_owned();
        assert_eq!(next(&steps), Step::Lost { why });
        assert!(matches!(next(&steps), Step::Connected { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn an_observer_sees_what_a_failed_connect_got_but_never_what_was_received() {
        let core = crate::test_core::FakeCore::serve(|mut peer| {
            peer.say(b"secret words\n");
            peer.hold();
        });
        let mut options = quick(core.transport());
        let steps = observed(&mut options);
        let _supervisor = Supervisor::start(options, no_wake());
        assert_eq!(next(&steps), Step::Connecting);
        match next(&steps) {
            Step::Failed { why } => assert_eq!(why, "it sent something Horde can't read"),
            other => panic!("{other:?}"),
        }
        assert_eq!(next(&steps), Step::Connecting);
    }

    #[cfg(unix)]
    #[test]
    fn an_observer_sees_a_connect_stopped_before_its_answer() {
        let core = crate::test_core::FakeCore::serve(|peer| peer.hold());
        let mut options = quick(core.transport());
        let steps = observed(&mut options);
        let supervisor = Supervisor::start(options, no_wake());
        assert_eq!(next(&steps), Step::Connecting);
        std::thread::sleep(Duration::from_millis(100));
        supervisor.stop();
        assert!(matches!(next(&steps), Step::Stopped { .. }));
    }

    #[test]
    fn a_network_change_ends_a_backoff_wait() {
        let mut options =
            SupervisorOptions::new(Transport::Hc(crate::HcCommand::new("/nonexistent/hc")));
        options.backoff = Backoff {
            first: Duration::from_secs(30),
            max: Duration::from_secs(30),
        };
        let supervisor = Supervisor::start(options, no_wake());
        assert!(matches!(
            supervisor.recv_timeout(Duration::from_secs(5)),
            Some(Update::Unavailable { .. })
        ));
        let started = std::time::Instant::now();
        supervisor.network_changed();
        assert!(matches!(
            supervisor.recv_timeout(Duration::from_secs(5)),
            Some(Update::Unavailable { .. })
        ));
        assert!(started.elapsed() < PROMPT, "took {:?}", started.elapsed());
    }

    #[test]
    fn a_missing_hc_reports_unavailable_and_retries() {
        let mut options =
            SupervisorOptions::new(Transport::Hc(crate::HcCommand::new("/nonexistent/hc")));
        options.backoff = Backoff {
            first: Duration::from_millis(10),
            max: Duration::from_millis(10),
        };
        let supervisor = Supervisor::start(options, no_wake());
        for _ in 0..2 {
            match supervisor.recv_timeout(Duration::from_secs(5)) {
                Some(Update::Unavailable {
                    error: Error::Io(_),
                    ..
                }) => {}
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(supervisor.generation(), 0);
        assert!(supervisor.connection().is_none());
        supervisor.stop();
    }
}
