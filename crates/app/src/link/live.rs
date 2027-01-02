use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::task::{Context, Poll, Wake};
use std::thread::JoinHandle;
use std::time::Duration;

use herdr_client::{
    AttachStream, Connection, Error, MachineUpdate, MachineWatcher, Mark, POLL_EVERY, Pending,
    StreamControl, Supervisor, SupervisorOptions, Transport, Update,
};
use herdr_proto::methods::{
    DocGetResult, DocSetResult, ExecResult, MachineAdd, MachineConnect, MachineRename, MachineRm,
    ReadResult, RemoveResult, RunResult, TerminalAttach,
};
use herdr_proto::types::{Machine, MachineView};
use herdr_proto::{CloseReason, RpcError, Terminal};
use herdr_shared::Round;
use model::machines::MachineCall;
use model::moves::Ask;
use model::{Event, Request, TerminalUpdate, Token};

use super::flow::{Pull, Source};
use super::logout::{self, EarlierLogin};
use super::{Attachment, Link, News, Out, PutFailed, Upload, unavailable};

pub struct Live {
    options: SupervisorOptions,
    supervisor: Option<Supervisor>,
    machines: Option<MachineWatcher>,
    streams: Option<Streams>,
    generation: u64,
    calls: Vec<(Token, CallAnswer)>,
    docs: Vec<(Option<String>, DocAnswer)>,
    machine_calls: Vec<(MachineCall, MachineAnswer)>,
    controls: HashMap<String, StreamControl>,
    typed: HashMap<String, Mark>,
    ready: Vec<News>,
    puts: (Sender<News>, Receiver<News>),
    stops: HashMap<u64, Arc<AtomicBool>>,
    wake: Option<rune::Waker>,
    earlier_login: EarlierLogin,
}

enum CallAnswer {
    Run(Pending<RunResult>),
    Record(Pending<Terminal>),
    Exec(Pending<ExecResult>),
    Read(Pending<ReadResult>),
}

enum MachineAnswer {
    Machine(Pending<Machine>),
    View(Pending<MachineView>),
    Removed(Pending<RemoveResult>),
}

impl MachineAnswer {
    fn try_take(&mut self) -> Option<Result<(), Error>> {
        match self {
            MachineAnswer::Machine(p) => p.try_take().map(|r| r.map(drop)),
            MachineAnswer::View(p) => p.try_take().map(|r| r.map(drop)),
            MachineAnswer::Removed(p) => p.try_take().map(|r| r.map(drop)),
        }
    }
}

const MACHINE_CALL: Duration = Duration::from_secs(120);

enum DocAnswer {
    Read(Pending<DocGetResult>),
    Write(Pending<DocSetResult>),
}

impl Live {
    pub fn new(transport: Transport) -> Live {
        Live::with_options(SupervisorOptions::new(transport))
    }

    pub fn with_options(options: SupervisorOptions) -> Live {
        Live {
            options,
            supervisor: None,
            machines: None,
            streams: None,
            generation: 0,
            calls: Vec::new(),
            docs: Vec::new(),
            machine_calls: Vec::new(),
            controls: HashMap::new(),
            typed: HashMap::new(),
            ready: Vec::new(),
            puts: mpsc::channel(),
            stops: HashMap::new(),
            wake: None,
            earlier_login: logout::earlier_login(),
        }
    }

    pub fn with_earlier_login(
        mut self,
        earlier: impl Fn(u32) -> bool + Send + Sync + 'static,
    ) -> Live {
        self.earlier_login = Arc::new(earlier);
        self
    }

    fn connection(&self) -> Option<Connection> {
        let connection = self.supervisor.as_ref()?.connection()?;
        (connection.generation() == self.generation).then_some(connection)
    }
}

fn in_doubt(typed: &HashMap<String, Mark>) -> Vec<String> {
    let lost = typed.iter().filter(|(_, mark)| !mark.arrived());
    lost.map(|(address, _)| address.clone()).collect()
}

fn rpc(error: Error) -> RpcError {
    match error {
        Error::Rpc(error) => error,
        other => unavailable(other.to_string()),
    }
}

impl Link for Live {
    fn close_in_background(self: Box<Self>) {
        let spawned = std::thread::Builder::new()
            .name("hc-close".into())
            .spawn(move || drop(self));
        if let Err(e) = spawned {
            eprintln!("horde: can't close the core's connection off the UI thread: {e}");
        }
    }

    fn abandon_in_background(mut self: Box<Self>) {
        let Some(supervisor) = self.supervisor.take() else {
            return self.close_in_background();
        };
        let spawned = std::thread::Builder::new()
            .name("hc-abandon".into())
            .spawn(move || {
                supervisor.abandon();
                drop(self);
            });
        if let Err(e) = spawned {
            eprintln!("horde: can't drop the core's connection off the UI thread: {e}");
        }
    }

    fn connected(&self) -> bool {
        self.supervisor
            .as_ref()
            .is_some_and(|supervisor| supervisor.connection().is_some())
    }

    fn in_doubt(&self) -> Vec<String> {
        in_doubt(&self.typed)
    }

    fn refused(&self) -> bool {
        self.supervisor.as_ref().is_some_and(Supervisor::refused)
    }

    fn network_changed(&mut self) {
        if let Some(supervisor) = &self.supervisor {
            supervisor.network_changed();
        }
    }

    fn round_trip(&self) -> Option<Duration> {
        self.connection()?.round_trip()
    }

    fn start(&mut self, wake: rune::Waker) {
        if self.supervisor.is_some() {
            return;
        }
        self.wake = Some(wake.clone());
        let supervisor = Supervisor::start(self.options.clone(), wake.clone());
        self.machines = Some(MachineWatcher::start(
            supervisor.handle(),
            POLL_EVERY,
            wake.clone(),
        ));
        self.streams = Some(Streams::start(wake));
        self.supervisor = Some(supervisor);
    }

    fn poll(&mut self, news: &mut Vec<News>) {
        news.append(&mut self.ready);
        for item in self.puts.1.try_iter() {
            if let News::Put { id, .. } = &item {
                self.stops.remove(id);
            }
            news.push(item);
        }
        let Some(supervisor) = &self.supervisor else {
            return;
        };
        while let Some(update) = supervisor.try_recv() {
            match update {
                Update::Connected { generation, hello } => {
                    self.generation = generation;
                    self.controls.clear();
                    news.push(News::Connected(Some(hello)));
                    let update = supervisor.with_terminals(|set| TerminalUpdate {
                        resynced: true,
                        terminals: set.iter().cloned().collect(),
                        ..Default::default()
                    });
                    news.push(News::Event(Event::Terminals(update)));
                    if logout::applies(&self.options.transport)
                        && let Some(connection) = self.connection()
                    {
                        let pids = supervisor.with_terminals(logout::stranded);
                        logout::reopen(connection, pids, self.earlier_login.clone());
                    }
                }
                Update::Changed {
                    generation,
                    changes,
                } if generation == self.generation => {
                    let update = supervisor
                        .with_terminals(|set| TerminalUpdate::from_changes(&changes, set));
                    if !changes.sizes.is_empty() {
                        news.push(News::Sizes(changes.sizes.clone()));
                    }
                    news.push(News::Event(Event::Terminals(update)));
                    if !changes.restarted.is_empty() {
                        news.push(News::Restarted(changes.restarted.into_iter().collect()));
                    }
                }
                Update::Changed { .. } => {}
                Update::Waiting {
                    generation,
                    waiting,
                } if generation == self.generation => news.push(News::Waiting(waiting)),
                Update::Waiting { .. } => {}
                Update::Replacing {
                    generation,
                    replacing,
                } if generation == self.generation => news.push(News::Replacing(replacing)),
                Update::Replacing { .. } => {}
                Update::Lost { generation, error } if generation == self.generation => {
                    self.controls.clear();
                    news.push(News::InDoubt(in_doubt(&self.typed)));
                    self.typed.clear();
                    news.push(News::Lost(error.to_string()));
                }
                Update::Lost { .. } => {}
                Update::Unavailable { error, .. } => {
                    news.push(News::Unavailable(error.to_string()))
                }
            }
        }
        if let Some(machines) = &self.machines {
            while let Some(update) = machines.try_recv() {
                if let MachineUpdate::Machines(list) = update
                    && list.generation == self.generation
                {
                    let views = list.machines.into_iter().map(|m| m.view).collect();
                    news.push(News::Event(Event::Machines(views)));
                }
            }
        }
        self.calls.retain_mut(|(token, answer)| {
            let token = *token;
            let event = match answer {
                CallAnswer::Run(p) => p.try_take().map(|r| Event::Reply {
                    token,
                    result: r.map(|r| Box::new(r.terminal)).map_err(rpc),
                }),
                CallAnswer::Record(p) => p.try_take().map(|r| Event::Reply {
                    token,
                    result: r.map(Box::new).map_err(rpc),
                }),
                CallAnswer::Exec(p) => p.try_take().map(|r| Event::Executed {
                    token,
                    result: r.map_err(rpc),
                }),
                CallAnswer::Read(p) => p.try_take().map(|r| Event::Read {
                    token,
                    result: r.map_err(rpc),
                }),
            };
            let Some(event) = event else { return true };
            news.push(News::Event(event));
            false
        });
        let before = self.machine_calls.len();
        self.machine_calls.retain_mut(|(call, answer)| {
            let Some(result) = answer.try_take() else {
                return true;
            };
            news.push(News::Machine {
                call: call.clone(),
                result: result.map_err(rpc),
            });
            false
        });
        if self.machine_calls.len() != before
            && let Some(machines) = &self.machines
        {
            machines.poke();
        }
        self.docs.retain_mut(|(machine, answer)| {
            let event = match answer {
                DocAnswer::Read(p) => p.try_take().map(|result| Event::DocRead {
                    machine: machine.clone(),
                    result: result.map_err(rpc),
                }),
                DocAnswer::Write(p) => p.try_take().map(|result| Event::DocWritten {
                    machine: machine.clone(),
                    result: result.map_err(rpc),
                }),
            };
            let Some(event) = event else { return true };
            news.push(News::Event(event));
            false
        });
        if let Some(streams) = &self.streams {
            while let Ok(item) = streams.news.try_recv() {
                if item.generation() != self.generation {
                    continue;
                }
                match item {
                    StreamNews::Attached {
                        address, result, ..
                    } => {
                        let result = result.map(|(terminal, control)| {
                            let caps = control.caps();
                            self.controls.insert(address.clone(), control);
                            Attachment { terminal, caps }
                        });
                        news.push(News::Attached { address, result });
                    }
                    StreamNews::CaughtUp { address, .. } => news.push(News::CaughtUp(address)),
                    StreamNews::Ended {
                        address, reason, ..
                    } => {
                        self.controls.remove(&address);
                        news.push(News::Ended { address, reason });
                    }
                }
            }
        }
    }

    fn call(&mut self, token: Token, request: Request) {
        let Some(connection) = self.connection() else {
            let error = unavailable("not connected");
            self.ready.push(News::Event(match request {
                Request::Exec(_) => Event::Executed {
                    token,
                    result: Err(error),
                },
                Request::Read(_) => Event::Read {
                    token,
                    result: Err(error),
                },
                _ => Event::Reply {
                    token,
                    result: Err(error),
                },
            }));
            return;
        };
        let answer = match request {
            Request::Run(run) => CallAnswer::Run(connection.call(*run)),
            Request::Get(get) => CallAnswer::Record(connection.call(get)),
            Request::Kill(kill) => CallAnswer::Record(connection.call(kill)),
            Request::Keep(keep) => CallAnswer::Record(connection.call(keep)),
            Request::Label(label) => CallAnswer::Record(connection.call(label)),
            Request::Exec(exec) => {
                let wait = self.options.connect.call_timeout
                    + exec
                        .timeout
                        .and_then(|t| Duration::try_from_secs_f64(t).ok())
                        .unwrap_or_default();
                CallAnswer::Exec(connection.call_timeout(exec, Some(wait)))
            }
            Request::Read(read) => CallAnswer::Read(connection.call(read)),
        };
        self.calls.push((token, answer));
    }

    fn doc(&mut self, machine: Option<String>, round: Round) {
        let Some(connection) = self.connection() else {
            let error = unavailable("not connected");
            self.ready.push(News::Event(match round {
                Round::Read(_) => Event::DocRead {
                    machine,
                    result: Err(error),
                },
                Round::Write(_) => Event::DocWritten {
                    machine,
                    result: Err(error),
                },
            }));
            return;
        };
        let answer = match round {
            Round::Read(get) => DocAnswer::Read(connection.call(get)),
            Round::Write(set) => DocAnswer::Write(connection.call(set)),
        };
        self.docs.push((machine, answer));
    }

    fn machine(&mut self, call: MachineCall) {
        let Some(connection) = self.connection() else {
            self.ready.push(News::Machine {
                call,
                result: Err(unavailable("not connected")),
            });
            return;
        };
        let wait = Some(MACHINE_CALL);
        let answer = match &call {
            MachineCall::Add(target) => MachineAnswer::Machine(connection.call_timeout(
                MachineAdd {
                    target: Some(target.clone()),
                    ..Default::default()
                },
                wait,
            )),
            MachineCall::Connect(machine) => MachineAnswer::View(connection.call_timeout(
                MachineConnect {
                    machine: machine.clone(),
                    ..Default::default()
                },
                wait,
            )),
            MachineCall::Rename { machine, to } => {
                MachineAnswer::Machine(connection.call(MachineRename {
                    machine: machine.clone(),
                    new_name: to.clone(),
                    ..Default::default()
                }))
            }
            MachineCall::Remove(machine) => MachineAnswer::Removed(connection.call(MachineRm {
                machine: machine.clone(),
                ..Default::default()
            })),
            MachineCall::Move(step) => match &step.ask {
                Ask::Add(entry) => {
                    MachineAnswer::Machine(connection.call_timeout(entry.params(), wait))
                }
                Ask::Remove(name) => MachineAnswer::Removed(connection.call(MachineRm {
                    machine: name.clone(),
                    ..Default::default()
                })),
            },
        };
        self.machine_calls.push((call, answer));
    }

    fn attach(&mut self, params: TerminalAttach, writer: terminal::Writer, fresh: bool) {
        let address = params.terminal.clone();
        let (Some(connection), Some(streams)) = (self.connection(), &self.streams) else {
            self.ready.push(News::Attached {
                address,
                result: Err("not connected".into()),
            });
            return;
        };
        self.controls.remove(&address);
        let pending = connection.attach_with(params, streams.wake());
        streams.command(Command::Attach {
            address,
            generation: self.generation,
            pending,
            writer,
            fresh,
        });
    }

    fn send(&mut self, address: &str, out: Out) {
        let Some(control) = self.controls.get(address) else {
            return;
        };
        match out {
            Out::Input(bytes) => {
                control.input(&bytes);
                self.typed.insert(address.to_owned(), control.mark());
            }
            Out::Automatic(bytes) if control.caps().automatic_input => control.automatic(&bytes),
            Out::Automatic(_) => {}
            Out::Resize { cols, rows } => control.resize(cols, rows),
            Out::GiveUpSize => control.give_up_size(),
            Out::Focus(gained) => control.focus(gained),
            Out::Facts(display) => control.facts(&display),
        }
    }

    fn detach(&mut self, address: &str) {
        self.controls.remove(address);
        if let Some(streams) = &self.streams {
            streams.command(Command::Detach(address.to_owned()));
        }
    }

    fn hide(&mut self, address: &str) {
        if let Some(streams) = &self.streams {
            streams.command(Command::Hide(address.to_owned()));
        }
    }

    fn show(&mut self, params: TerminalAttach) {
        if let (Some(connection), Some(streams)) = (self.connection(), &self.streams) {
            streams.command(Command::Show {
                connection,
                params: TerminalAttach {
                    observe: true,
                    ..params
                },
            });
        }
    }

    fn put(&mut self, id: u64, address: &str, uploads: Vec<Upload>) {
        let Some(connection) = self.connection() else {
            let failed = uploads
                .iter()
                .map(|upload| PutFailed {
                    name: upload.name().unwrap_or_default(),
                    why: "herdr-core isn't connected".into(),
                    lost: true,
                })
                .collect();
            self.ready.push(News::Put {
                id,
                address: address.to_owned(),
                paths: Vec::new(),
                failed,
            });
            return;
        };
        let (news, wake, address) = (self.puts.0.clone(), self.wake.clone(), address.to_owned());
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(id, stop.clone());
        let _ = std::thread::Builder::new()
            .name("hc-put".into())
            .spawn(move || {
                super::put::send(&connection, id, &address, &uploads, &stop, |item| {
                    let _ = news.send(item);
                    if let Some(wake) = &wake {
                        wake();
                    }
                });
            });
    }

    fn stop_put(&mut self, id: u64) {
        if let Some(stop) = self.stops.get(&id) {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Default)]
struct Signal {
    set: Mutex<bool>,
    changed: Condvar,
}

impl Signal {
    fn notify(&self) {
        *self.set.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.changed.notify_one();
    }

    fn wait(&self, timeout: Duration) {
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut set, _) = self
            .changed
            .wait_timeout_while(set, timeout, |set| !*set)
            .unwrap_or_else(PoisonError::into_inner);
        *set = false;
    }
}

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.notify();
    }
}

enum Command {
    Attach {
        address: String,
        generation: u64,
        pending: Pending<AttachStream>,
        writer: terminal::Writer,
        fresh: bool,
    },
    Detach(String),
    Hide(String),
    Show {
        connection: Connection,
        params: TerminalAttach,
    },
    Stop,
}

enum StreamNews {
    Attached {
        address: String,
        generation: u64,
        result: Result<(Box<Terminal>, StreamControl), String>,
    },
    CaughtUp {
        address: String,
        generation: u64,
    },
    Ended {
        address: String,
        generation: u64,
        reason: Option<CloseReason>,
    },
}

impl StreamNews {
    fn generation(&self) -> u64 {
        match self {
            StreamNews::Attached { generation, .. }
            | StreamNews::CaughtUp { generation, .. }
            | StreamNews::Ended { generation, .. } => *generation,
        }
    }
}

struct Streams {
    signal: Arc<Signal>,
    commands: Sender<Command>,
    news: Receiver<StreamNews>,
    thread: Option<JoinHandle<()>>,
}

impl Streams {
    fn start(wake: rune::Waker) -> Streams {
        let signal = Arc::new(Signal::default());
        let (commands, inbox) = mpsc::channel();
        let (outbox, news) = mpsc::channel();
        let thread = {
            let signal = signal.clone();
            std::thread::Builder::new()
                .name("hc-streams".into())
                .spawn(move || read_streams(&signal, &inbox, &outbox, &wake))
                .expect("spawning the stream reader")
        };
        Streams {
            signal,
            commands,
            news,
            thread: Some(thread),
        }
    }

    fn wake(&self) -> herdr_client::Wake {
        let signal = self.signal.clone();
        Arc::new(move || signal.notify())
    }

    fn command(&self, command: Command) {
        let _ = self.commands.send(command);
        self.signal.notify();
    }
}

impl Drop for Streams {
    fn drop(&mut self) {
        self.command(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Attaching {
    address: String,
    generation: u64,
    pending: Pending<AttachStream>,
    writer: terminal::Writer,
    fresh: bool,
}

enum View {
    Closed,
    Asked(Pending<AttachStream>),
    Open(Box<Source>),
}

struct Reading {
    first: Source,
    view: View,
    writer: terminal::Writer,
}

impl Reading {
    fn hide(&mut self) {
        match &self.view {
            View::Open(view) => view.hold(),
            _ => {
                self.view = View::Closed;
                self.first.hold();
            }
        }
    }

    fn release(&self) -> bool {
        match &self.view {
            View::Open(view) => view.release(),
            _ => self.first.release(),
        }
    }
}

fn read_streams(
    signal: &Arc<Signal>,
    inbox: &Receiver<Command>,
    outbox: &Sender<StreamNews>,
    wake: &rune::Waker,
) {
    let post = |news: StreamNews| {
        let _ = outbox.send(news);
        wake();
    };
    let waker = std::task::Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    let mut attaching: Vec<Attaching> = Vec::new();
    let mut reading: HashMap<String, Reading> = HashMap::new();
    let mut more = false;
    loop {
        if !more {
            signal.wait(Duration::from_millis(250));
        }
        more = false;
        while let Ok(command) = inbox.try_recv() {
            match command {
                Command::Attach {
                    address,
                    generation,
                    pending,
                    writer,
                    fresh,
                } => {
                    reading.remove(&address);
                    attaching.retain(|a| a.address != address);
                    attaching.push(Attaching {
                        address,
                        generation,
                        pending,
                        writer,
                        fresh,
                    });
                }
                Command::Detach(address) => {
                    reading.remove(&address);
                    attaching.retain(|a| a.address != address);
                }
                Command::Hide(address) => {
                    if let Some(r) = reading.get_mut(&address) {
                        r.hide();
                    }
                }
                Command::Show { connection, params } => {
                    let Some(r) = reading.get_mut(&params.terminal) else {
                        continue;
                    };
                    if r.release() {
                        post(StreamNews::CaughtUp {
                            address: params.terminal,
                            generation: r.first.control().generation(),
                        });
                    } else {
                        let signal = signal.clone();
                        let wake = Arc::new(move || signal.notify());
                        r.writer.outdated();
                        r.view = View::Asked(connection.attach_with(params, wake));
                    }
                }
                Command::Stop => return,
            }
        }
        attaching.retain_mut(|a| {
            let Poll::Ready(result) = Pin::new(&mut a.pending).poll(&mut cx) else {
                return true;
            };
            let (address, generation) = (&a.address, a.generation);
            match result {
                Ok(stream) => {
                    let terminal = Box::new(stream.terminal().clone());
                    if a.fresh {
                        a.writer.outdated();
                    }
                    let first = Source::new(stream, a.fresh);
                    post(StreamNews::Attached {
                        address: address.clone(),
                        generation,
                        result: Ok((terminal, first.control())),
                    });
                    reading.insert(
                        address.clone(),
                        Reading {
                            first,
                            view: View::Closed,
                            writer: a.writer.clone(),
                        },
                    );
                    more = true;
                }
                Err(error) => post(StreamNews::Attached {
                    address: address.clone(),
                    generation,
                    result: Err(error.to_string()),
                }),
            }
            false
        });
        reading.retain(|address, r| {
            let generation = r.first.control().generation();
            if let View::Asked(pending) = &mut r.view
                && let Poll::Ready(result) = Pin::new(pending).poll(&mut cx)
            {
                r.view = match result {
                    Ok(stream) => {
                        post(StreamNews::CaughtUp {
                            address: address.clone(),
                            generation,
                        });
                        View::Open(Box::new(Source::new(stream, true)))
                    }
                    Err(_) => {
                        post(StreamNews::Ended {
                            address: address.clone(),
                            generation,
                            reason: None,
                        });
                        return false;
                    }
                };
            }
            let pulls = match &mut r.view {
                View::Open(view) => [r.first.pull(None), view.pull(Some(&r.writer))],
                _ => [r.first.pull(Some(&r.writer)), Pull::Idle],
            };
            for pull in pulls {
                match pull {
                    Pull::Idle => {}
                    Pull::More => more = true,
                    Pull::Ended(reason) => {
                        post(StreamNews::Ended {
                            address: address.clone(),
                            generation,
                            reason,
                        });
                        return false;
                    }
                }
            }
            true
        });
    }
}
