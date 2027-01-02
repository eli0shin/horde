use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use herdr_proto::methods::{DocGetResult, DocSetResult, ExecResult, ReadResult, TerminalAttach};
use herdr_proto::types::{CoreInfo, Machine, MachineState, MachineView};
use herdr_proto::{
    CloseReason, ErrorKind, Hello, Reason, RpcError, StreamCaps, Terminal, TerminalState,
};
use herdr_shared::Round;
use model::machines::MachineCall;
use model::moves::{Ask, Entry};
use model::{Event, Request, TerminalUpdate, Token};
use serde_json::Value;

use super::{Attachment, Link, News, Out, PutFailed, Upload};

#[derive(Default)]
pub struct FakeCore {
    pub docs: BTreeMap<Option<String>, (Value, u64)>,
    pub terminals: BTreeMap<String, Terminal>,
    pub screens: BTreeMap<String, Vec<u8>>,
    pub echo: bool,
    pub docs_down: bool,
    pub no_automatic_input: bool,
    pub attaches: Vec<TerminalAttach>,
    pub sent: Vec<(String, Out)>,
    pub detached: Vec<String>,
    pub hidden: BTreeMap<String, Vec<u8>>,
    pub calls: Vec<Request>,
    pub puts: Vec<(String, Vec<Upload>)>,
    pub put_fails: BTreeMap<String, String>,
    pub hold_puts: bool,
    held_puts: Vec<News>,
    pub stopped_puts: Vec<u64>,
    pub writes: usize,
    pub exec: Option<Result<ExecResult, RpcError>>,
    pub exec_by: BTreeMap<Vec<String>, Result<ExecResult, RpcError>>,
    /// What a Pi's chat feed answers, by the rest of the address after `/v1/`. What isn't here waits.
    pub feed: BTreeMap<String, Result<ExecResult, RpcError>>,
    pub feed_asked: Vec<String>,
    /// What went with the calls that send something, in order.
    pub feed_sent: Vec<Value>,
    feed_waits: Vec<(Token, String)>,
    pub files: BTreeMap<(Option<String>, String), Vec<u8>>,
    pub hold_files: bool,
    held_files: Vec<News>,
    pub repos: Vec<(Option<String>, String, Option<String>)>,
    pub git: Vec<(String, Option<String>)>,
    pub machines: Vec<MachineView>,
    pub machine_calls: Vec<MachineCall>,
    pub network_changes: usize,
    pub round_trip: Option<Duration>,
    pub machine_fails: BTreeMap<String, RpcError>,
    pub answers_as: BTreeMap<String, String>,
    pub fails_once_removed: BTreeMap<String, RpcError>,
    pub loses_answer: Option<String>,
    pub lists_before_answers: bool,
    pub hold_lists: bool,
    listed: Option<Vec<MachineView>>,
    away: BTreeMap<String, Vec<Terminal>>,
    pub quiet: bool,
    pub refuse_attaches: Option<String>,
    pub id: Option<String>,
    pub unreachable: bool,
    pub refuses: bool,
    pub closed: bool,
    pub abandoned: bool,
    in_doubt: BTreeSet<String>,
    pub hold_attaches: bool,
    held_attaches: Vec<News>,
    connected: bool,
    news: VecDeque<News>,
    writers: BTreeMap<String, terminal::Writer>,
    next: u32,
}

impl FakeCore {
    /// What `dd` prints of a file here, for the pictures' reader.
    fn file_piece(
        &self,
        argv: &[String],
        on: Option<&str>,
    ) -> Option<Result<ExecResult, RpcError>> {
        use base64::Engine;
        let [dd, path, size, skip, _] = argv else {
            return None;
        };
        let path = path.strip_prefix("if=").filter(|_| dd == "dd")?;
        let size: usize = size.strip_prefix("bs=")?.parse().ok()?;
        let skip: usize = skip.strip_prefix("skip=")?.parse().ok()?;
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let file = self.files.get(&(on.map(str::to_owned), path.to_owned()));
        Some(Ok(match file {
            Some(bytes) => ExecResult {
                code: Some(0),
                stdout: b64(bytes.chunks(size).nth(skip).unwrap_or_default()),
                ..Default::default()
            },
            None => ExecResult {
                code: Some(1),
                stderr: b64(format!("dd: {path}: No such file or directory\n").as_bytes()),
                ..Default::default()
            },
        }))
    }
}

/// An answer as a chat feed packs it.
pub fn packed(answer: &Value) -> Result<ExecResult, RpcError> {
    use base64::Engine;
    let text = answer.to_string();
    let pieces: Vec<&[u8]> = text.as_bytes().chunks(usize::from(u16::MAX)).collect();
    let mut deflated = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let len = u16::try_from(piece.len()).expect("a chunk's length");
        deflated.push(u8::from(i + 1 == pieces.len()));
        deflated.extend(len.to_le_bytes());
        deflated.extend((!len).to_le_bytes());
        deflated.extend(*piece);
    }
    Ok(ExecResult {
        code: Some(0),
        stdout: base64::engine::general_purpose::STANDARD.encode(deflated),
        ..Default::default()
    })
}

pub fn printed(stdout: &str) -> Result<ExecResult, RpcError> {
    use base64::Engine;
    Ok(ExecResult {
        code: Some(0),
        stdout: base64::engine::general_purpose::STANDARD.encode(stdout),
        ..Default::default()
    })
}

fn checkout_lookup(argv: &[String]) -> Option<&str> {
    match argv {
        [git, c, cwd, rev_parse, top, ..]
            if git == "git"
                && c == "-C"
                && rev_parse == "rev-parse"
                && top == "--show-toplevel" =>
        {
            Some(cwd)
        }
        _ => None,
    }
}

impl FakeCore {
    pub fn finish_puts(&mut self) {
        let held = std::mem::take(&mut self.held_puts);
        self.news.extend(held);
    }

    pub fn finish_attaches(&mut self) {
        self.hold_attaches = false;
        let held = std::mem::take(&mut self.held_attaches);
        self.news.extend(held);
    }

    pub fn runs(&self) -> Vec<herdr_proto::methods::TerminalRun> {
        self.calls
            .iter()
            .filter_map(|c| match c {
                Request::Run(run) => Some((**run).clone()),
                _ => None,
            })
            .collect()
    }

    fn git_answer(&self, cwd: &str, machine: Option<&str>) -> Result<ExecResult, RpcError> {
        use base64::Engine;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        let found = self.repos.iter().find(|(m, top, _)| {
            m.as_deref() == machine
                && (cwd == top || cwd.starts_with(&format!("{}/", top.trim_end_matches('/'))))
        });
        Ok(match found {
            Some((_, top, branch)) => ExecResult {
                code: Some(0),
                stdout: b64(&format!("{top}\n{}\n", branch.as_deref().unwrap_or("HEAD"))),
                ..Default::default()
            },
            None => ExecResult {
                code: Some(128),
                stderr: b64(
                    "fatal: not a git repository (or any of the parent directories): .git\n",
                ),
                ..Default::default()
            },
        })
    }
}

#[derive(Clone, Default)]
pub struct Fake(Rc<RefCell<FakeCore>>);

fn failure(kind: ErrorKind, message: &str) -> RpcError {
    RpcError {
        code: -32000,
        message: message.into(),
        kind,
        hint: None,
        data: Default::default(),
    }
}

fn not_found() -> RpcError {
    RpcError {
        code: -32000,
        message: "no such terminal".into(),
        kind: ErrorKind::NotFound,
        hint: None,
        data: Default::default(),
    }
}

impl Fake {
    pub fn new(doc: Value, terminals: Vec<Terminal>) -> Fake {
        let fake = Fake::default();
        {
            let mut core = fake.core();
            core.docs.insert(None, (doc, 1));
            core.terminals = terminals
                .into_iter()
                .map(|t| (t.address.clone(), t))
                .collect();
        }
        fake
    }

    pub fn core(&self) -> RefMut<'_, FakeCore> {
        self.0.borrow_mut()
    }

    pub fn sent_to(&self, address: &str) -> Vec<Out> {
        self.0
            .borrow()
            .sent
            .iter()
            .filter(|(a, _)| a == address)
            .map(|(_, out)| out.clone())
            .collect()
    }

    pub fn output(&self, address: &str, bytes: &[u8]) {
        let mut core = self.0.borrow_mut();
        if let Some(missed) = core.hidden.get_mut(address) {
            missed.extend_from_slice(bytes);
        } else if let Some(writer) = core.writers.get(address) {
            writer.write(bytes.to_vec());
        }
    }

    pub fn release_next_file(&self) {
        let mut core = self.core();
        if !core.held_files.is_empty() {
            let next = core.held_files.remove(0);
            core.news.push_back(next);
        }
    }

    pub fn release_files(&self) {
        let mut core = self.core();
        core.hold_files = false;
        let held = std::mem::take(&mut core.held_files);
        core.news.extend(held);
    }

    /// Answers the chat request that waits, by how it starts.
    pub fn feed_says(&self, call: &str, result: Result<ExecResult, RpcError>) {
        let mut core = self.core();
        let at = core
            .feed_waits
            .iter()
            .position(|(_, c)| c.starts_with(call));
        let at = at.unwrap_or_else(|| panic!("no {call} waits: {:?}", core.feed_waits));
        let (token, _) = core.feed_waits.remove(at);
        core.news
            .push_back(News::Event(Event::Executed { token, result }));
    }

    pub fn update(&self, t: Terminal) {
        let mut core = self.core();
        core.terminals.insert(t.address.clone(), t.clone());
        core.changed(t);
    }

    pub fn resize_elsewhere(&self, address: &str, cols: u16, rows: u16) {
        self.core().set_size(address, cols, rows);
    }

    pub fn write_elsewhere(&self, doc: Value, terminals: Vec<Terminal>) {
        let mut core = self.core();
        let version = {
            let entry = core.docs.entry(None).or_insert((Value::Null, 0));
            entry.0 = doc;
            entry.1 += 1;
            entry.1
        };
        for t in &terminals {
            core.terminals.insert(t.address.clone(), t.clone());
        }
        core.news
            .push_back(News::Event(Event::Terminals(TerminalUpdate {
                terminals,
                docs: vec![(None, version)],
                ..Default::default()
            })));
    }

    pub fn set_machines(&self, machines: Vec<MachineView>) {
        let mut core = self.core();
        core.machines = machines;
        core.post_machines();
    }

    pub fn restart(&self, address: &str, pid: u32) {
        let mut core = self.core();
        let Some(t) = core.terminals.get_mut(address) else {
            return;
        };
        t.pid = Some(pid);
        let t = t.clone();
        core.changed(t);
        core.news
            .push_back(News::Restarted(vec![address.to_owned()]));
    }

    pub fn wait(&self, waiting: bool) {
        self.core().news.push_back(News::Waiting(waiting));
    }

    pub fn replace(&self, replacing: bool) {
        self.core().news.push_back(News::Replacing(replacing));
    }

    pub fn drop_connection(&self) {
        self.lose_connection();
        self.core().connect();
    }

    /// Answers something sent after all that was typed.
    pub fn confirm(&self) {
        self.core().in_doubt.clear();
    }

    pub fn come_back(&self) {
        let mut core = self.core();
        core.unreachable = false;
        core.connect();
    }

    pub fn lose_connection(&self) {
        let mut core = self.core();
        core.connected = false;
        let ended: Vec<String> = core.writers.keys().cloned().collect();
        core.writers.clear();
        core.held_attaches.clear();
        core.hidden.clear();
        let in_doubt = std::mem::take(&mut core.in_doubt);
        core.news
            .push_back(News::InDoubt(in_doubt.into_iter().collect()));
        core.news.push_back(News::Lost("dropped".into()));
        for address in ended {
            core.news.push_back(News::Ended {
                address,
                reason: None,
            });
        }
    }
}

impl FakeCore {
    fn connect(&mut self) {
        self.connected = true;
        self.listed = None;
        let hello = self.id.as_ref().map(|id| {
            Box::new(Hello {
                core: CoreInfo {
                    id: id.clone(),
                    ..Default::default()
                },
                ..Default::default()
            })
        });
        self.news.push_back(News::Connected(hello));
        self.news
            .push_back(News::Event(Event::Terminals(TerminalUpdate {
                resynced: true,
                terminals: self.terminals.values().cloned().collect(),
                ..Default::default()
            })));
        if !self.machines.is_empty() {
            self.post_machines();
        }
    }

    fn post_machines(&mut self) {
        let list = self.machines.clone();
        if !self.hold_lists && self.listed.as_ref() != Some(&list) {
            self.listed = Some(list.clone());
            self.news.push_back(News::Event(Event::Machines(list)));
        }
    }

    fn machine(&mut self, call: &MachineCall) -> Result<(), RpcError> {
        let subject = match call {
            MachineCall::Move(step) => match &step.ask {
                Ask::Add(entry) => &entry.address,
                Ask::Remove(name) => name,
            },
            _ => call.machine(),
        };
        if let Some(error) = self.machine_fails.get(subject) {
            return Err(error.clone());
        }
        let unknown = || failure(ErrorKind::MachineUnknown, "no such machine");
        let find = |machines: &[MachineView], name: &str| {
            machines.iter().position(|m| m.machine.name == name)
        };
        match call {
            MachineCall::Add(target) => {
                if self.machines.iter().any(|m| m.machine.target == *target) {
                    return Err(failure(ErrorKind::AlreadyAdded, "already added"));
                }
                let host = target.rsplit('@').next().unwrap_or(target);
                let name = host.split(':').next().unwrap_or(host).to_owned();
                self.machines.push(MachineView {
                    state: MachineState::Connected,
                    since_ms: None,
                    why: None,
                    machine: Machine {
                        host: name.clone(),
                        name,
                        target: target.clone(),
                        version: herdr_proto::MIN_CORE.to_string(),
                        ..Default::default()
                    },
                });
            }
            MachineCall::Connect(name) => {
                let i = find(&self.machines, name).ok_or_else(unknown)?;
                self.machines[i].state = MachineState::Connected;
            }
            MachineCall::Rename { machine, to } => {
                let i = find(&self.machines, machine).ok_or_else(unknown)?;
                self.machines[i].machine.name = to.clone();
            }
            MachineCall::Remove(name) => {
                let i = find(&self.machines, name).ok_or_else(unknown)?;
                self.machines.remove(i);
            }
            MachineCall::Move(step) => match &step.ask {
                Ask::Add(entry) => self.add(entry)?,
                Ask::Remove(name) => {
                    let i = find(&self.machines, name).ok_or_else(unknown)?;
                    let id = self.machines.remove(i).machine.id;
                    self.take_away(name, id);
                }
            },
        }
        Ok(())
    }

    pub fn add(&mut self, entry: &Entry) -> Result<(), RpcError> {
        if self.machines.iter().any(|m| m.machine.name == entry.name) {
            return Err(failure(ErrorKind::NameTaken, "already a machine here"));
        }
        let id = self
            .answers_as
            .get(&entry.address)
            .cloned()
            .unwrap_or_else(|| format!("{}-id", entry.address));
        if let Some(m) = self.machines.iter().find(|m| m.machine.id == id) {
            let said = format!("that core is already added as {}", m.machine.name);
            return Err(failure(ErrorKind::AlreadyAdded, &said));
        }
        self.machines.push(MachineView {
            state: MachineState::Connected,
            since_ms: None,
            why: None,
            machine: Machine {
                host: format!("host-{}", entry.name),
                name: entry.name.clone(),
                target: entry.address.clone(),
                via: entry.via,
                session: entry.session.clone(),
                temporary: entry.temporary,
                version: herdr_proto::MIN_CORE.to_string(),
                id: id.clone(),
                ..Default::default()
            },
        });
        for t in self.away.remove(&id).unwrap_or_default() {
            self.terminals.insert(t.address.clone(), t.clone());
            self.changed(t);
        }
        Ok(())
    }

    fn take_away(&mut self, machine: &str, id: String) {
        let on = |a: &str| herdr_shared::machine_of(a) == Some(machine);
        let (gone, kept) = std::mem::take(&mut self.terminals)
            .into_iter()
            .partition::<BTreeMap<_, _>, _>(|(a, _)| on(a));
        self.terminals = kept;
        self.writers.retain(|a, _| !on(a));
        for address in gone.keys() {
            self.news.push_back(News::Ended {
                address: address.clone(),
                reason: Some(CloseReason {
                    reason: Some(Reason::Killed),
                    ..Default::default()
                }),
            });
        }
        self.news
            .push_back(News::Event(Event::Terminals(TerminalUpdate {
                removed: gone.keys().cloned().collect(),
                ..Default::default()
            })));
        self.away.insert(id, gone.into_values().collect());
        let fails = std::mem::take(&mut self.fails_once_removed);
        self.machine_fails.extend(fails);
    }

    fn changed(&mut self, t: Terminal) {
        let seen = herdr_shared::labels::seen(&t.labels)
            .map(|turn| (t.address.clone(), turn))
            .into_iter()
            .collect();
        self.news
            .push_back(News::Event(Event::Terminals(TerminalUpdate {
                terminals: vec![t],
                seen,
                ..Default::default()
            })));
    }

    fn set_size(&mut self, address: &str, cols: u16, rows: u16) {
        let Some(t) = self.terminals.get_mut(address) else {
            return;
        };
        if (t.cols, t.rows) == (cols, rows) {
            return;
        }
        t.cols = cols;
        t.rows = rows;
        let t = t.clone();
        self.news
            .push_back(News::Sizes(vec![(address.to_owned(), cols, rows)]));
        self.changed(t);
    }

    fn answer(&mut self, request: &Request) -> Result<Box<Terminal>, RpcError> {
        match request {
            Request::Run(run) => {
                let address = loop {
                    self.next += 1;
                    let address = match &run.on {
                        Some(m) => format!("{m}/t{}", self.next),
                        None => format!("t{}", self.next),
                    };
                    if !self.terminals.contains_key(&address) {
                        break address;
                    }
                };
                let t = Terminal {
                    address: address.clone(),
                    labels: run.labels.clone(),
                    cwd: run.cwd.clone().unwrap_or_default(),
                    keep: run.keep,
                    cols: 80,
                    rows: 24,
                    ..Default::default()
                };
                self.terminals.insert(address, t.clone());
                self.changed(t.clone());
                Ok(Box::new(t))
            }
            Request::Get(get) => self
                .terminals
                .get(&get.terminal)
                .cloned()
                .map(Box::new)
                .ok_or_else(not_found),
            Request::Kill(kill) => {
                let t = self
                    .terminals
                    .get_mut(&kill.terminal)
                    .ok_or_else(not_found)?;
                t.state = TerminalState::Finished;
                t.reason = Some(Reason::Killed);
                let t = t.clone();
                self.changed(t.clone());
                Ok(Box::new(t))
            }
            Request::Keep(keep) => {
                let t = self
                    .terminals
                    .get_mut(&keep.terminal)
                    .ok_or_else(not_found)?;
                t.keep = keep.keep;
                let t = t.clone();
                self.changed(t.clone());
                Ok(Box::new(t))
            }
            Request::Exec(_) => unreachable!("answered with Event::Executed"),
            Request::Read(_) => unreachable!("answered with Event::Read"),
            Request::Label(label) => {
                let t = self
                    .terminals
                    .get_mut(&label.terminal)
                    .ok_or_else(not_found)?;
                for (k, v) in &label.labels {
                    if v.is_empty() {
                        t.labels.remove(k);
                    } else {
                        t.labels.insert(k.clone(), v.clone());
                    }
                }
                let t = t.clone();
                self.changed(t.clone());
                Ok(Box::new(t))
            }
        }
    }
}

impl Link for Fake {
    fn start(&mut self, _wake: rune::Waker) {
        let mut core = self.core();
        if core.unreachable || core.refuses {
            core.news.push_back(News::Unavailable("no answer".into()));
        } else if !core.connected {
            core.connect();
        }
    }

    fn connected(&self) -> bool {
        self.core().connected
    }

    fn in_doubt(&self) -> Vec<String> {
        self.core().in_doubt.iter().cloned().collect()
    }

    fn refused(&self) -> bool {
        self.core().refuses
    }

    fn close_in_background(self: Box<Self>) {
        self.core().closed = true;
    }

    fn abandon_in_background(self: Box<Self>) {
        self.core().abandoned = true;
    }

    fn poll(&mut self, news: &mut Vec<News>) {
        let mut core = self.core();
        if !core.quiet {
            news.extend(core.news.drain(..));
        }
    }

    fn call(&mut self, token: Token, request: Request) {
        let mut core = self.core();
        if let Request::Exec(exec) = &request
            && let Some(cwd) = checkout_lookup(&exec.argv)
        {
            core.git.push((cwd.to_owned(), exec.on.clone()));
            let result = core.git_answer(cwd, exec.on.as_deref());
            core.news
                .push_back(News::Event(Event::Executed { token, result }));
            return;
        }
        core.calls.push(request.clone());
        if let Request::Exec(exec) = &request
            && let Some(result) = core.file_piece(&exec.argv, exec.on.as_deref())
        {
            let answer = News::Event(Event::Executed { token, result });
            if core.hold_files {
                core.held_files.push(answer);
            } else {
                core.news.push_back(answer);
            }
            return;
        }
        if let Request::Exec(exec) = &request
            && let Some(url) = exec.argv.last()
            && let Some(asked) = url.strip_prefix("http://pi/v1/")
        {
            core.feed_asked.push(asked.to_owned());
            if let Some(input) = &exec.input {
                use base64::Engine;
                let body = base64::engine::general_purpose::STANDARD.decode(input);
                let body = serde_json::from_slice(&body.expect("base64")).expect("JSON");
                core.feed_sent.push(body);
            }
            match core.feed.get(asked).cloned() {
                Some(result) => core
                    .news
                    .push_back(News::Event(Event::Executed { token, result })),
                None => core.feed_waits.push((token, asked.to_owned())),
            }
            return;
        }
        if let Request::Exec(exec) = &request {
            let result = core
                .exec_by
                .get(&exec.argv)
                .or(core.exec.as_ref())
                .cloned()
                .unwrap_or_else(|| {
                    Ok(ExecResult {
                        code: Some(0),
                        ..Default::default()
                    })
                });
            core.news
                .push_back(News::Event(Event::Executed { token, result }));
            return;
        }
        if let Request::Read(read) = &request {
            let result = match core.screens.get(&read.terminal) {
                Some(bytes) => Ok(ReadResult {
                    text: String::from_utf8_lossy(bytes).into_owned(),
                    complete: true,
                    ..Default::default()
                }),
                None => Err(not_found()),
            };
            core.news
                .push_back(News::Event(Event::Read { token, result }));
            return;
        }
        let result = core.answer(&request);
        core.news
            .push_back(News::Event(Event::Reply { token, result }));
    }

    fn doc(&mut self, machine: Option<String>, round: Round) {
        let mut core = self.core();
        if core.docs_down {
            let result = Err(super::unavailable("the machine can't be reached"));
            let event = match round {
                Round::Read(_) => Event::DocRead { machine, result },
                Round::Write(_) => Event::DocWritten {
                    machine,
                    result: Err(super::unavailable("the machine can't be reached")),
                },
            };
            core.news.push_back(News::Event(event));
            return;
        }
        let event = match round {
            Round::Read(_) => {
                let (value, version) = core.docs.get(&machine).cloned().unwrap_or((Value::Null, 0));
                Event::DocRead {
                    machine,
                    result: Ok(DocGetResult {
                        value,
                        version,
                        ..Default::default()
                    }),
                }
            }
            Round::Write(set) => {
                let entry = core.docs.entry(machine.clone()).or_insert((Value::Null, 0));
                let result = if set.version == entry.1 {
                    entry.0 = set.value;
                    entry.1 += 1;
                    let version = entry.1;
                    core.writes += 1;
                    Ok(DocSetResult {
                        version,
                        ..Default::default()
                    })
                } else {
                    Err(RpcError {
                        code: -32000,
                        message: "conflict".into(),
                        kind: ErrorKind::Conflict,
                        hint: None,
                        data: Default::default(),
                    })
                };
                Event::DocWritten { machine, result }
            }
        };
        core.news.push_back(News::Event(event));
    }

    fn attach(&mut self, params: TerminalAttach, writer: terminal::Writer, fresh: bool) {
        let mut core = self.core();
        let address = params.terminal.clone();
        let (resumed, cols, rows) = (params.resumed, params.cols, params.rows);
        core.attaches.push(params);
        core.hidden.remove(&address);
        if let Some(why) = core.refuse_attaches.clone() {
            core.news.push_back(News::Attached {
                address,
                result: Err(why),
            });
            return;
        }
        if !resumed {
            core.set_size(&address, cols, rows);
        }
        let result = match core.terminals.get(&address) {
            Some(t) if t.state == TerminalState::Live => {
                if fresh {
                    writer.reset();
                }
                if let Some(screen) = core.screens.get(&address) {
                    writer.write(screen.clone());
                }
                Ok(Attachment {
                    terminal: Box::new(t.clone()),
                    caps: StreamCaps {
                        automatic_input: !core.no_automatic_input,
                        resize_notifications: false,
                    },
                })
            }
            _ => Err("no such terminal".to_owned()),
        };
        if result.is_ok() {
            core.writers.insert(address.clone(), writer);
        }
        let news = News::Attached { address, result };
        if core.hold_attaches {
            core.held_attaches.push(news);
        } else {
            core.news.push_back(news);
        }
    }

    fn send(&mut self, address: &str, out: Out) {
        let mut core = self.core();
        if !core.writers.contains_key(address) {
            return;
        }
        if matches!(out, Out::Input(_)) {
            core.in_doubt.insert(address.to_owned());
        }
        match &out {
            Out::Resize { cols, rows } => core.set_size(address, *cols, *rows),
            Out::Input(bytes) if core.echo => {
                let echoed: Vec<u8> = bytes
                    .iter()
                    .flat_map(|&b| {
                        if b == b'\r' {
                            vec![b'\r', b'\n']
                        } else {
                            vec![b]
                        }
                    })
                    .collect();
                if let Some(writer) = core.writers.get(address) {
                    writer.write(echoed);
                }
            }
            _ => {}
        }
        core.sent.push((address.to_owned(), out));
    }

    fn detach(&mut self, address: &str) {
        let mut core = self.core();
        if core.writers.remove(address).is_some() {
            core.detached.push(address.to_owned());
        }
        core.hidden.remove(address);
    }

    fn hide(&mut self, address: &str) {
        self.core().hidden.insert(address.to_owned(), Vec::new());
    }

    fn show(&mut self, params: TerminalAttach) {
        let mut core = self.core();
        if let Some(missed) = core.hidden.remove(&params.terminal)
            && let Some(writer) = core.writers.get(&params.terminal)
        {
            writer.write(missed);
        }
        core.news.push_back(News::CaughtUp(params.terminal));
    }

    fn put(&mut self, id: u64, address: &str, uploads: Vec<Upload>) {
        let mut core = self.core();
        let (mut paths, mut failed) = (Vec::new(), Vec::new());
        for name in uploads.iter().filter_map(Upload::name) {
            match core.put_fails.get(&name) {
                Some(why) => failed.push(PutFailed {
                    name,
                    why: why.clone(),
                    lost: why.contains("dropped"),
                }),
                None => paths.push(format!("/there/{name}")),
            }
        }
        let total = uploads
            .iter()
            .map(|upload| match upload {
                Upload::File(path) => std::fs::metadata(path).map_or(0, |m| m.len()),
                Upload::Bytes { data, .. } => data.len() as u64,
                Upload::Open { file, .. } => file.metadata().map_or(0, |m| m.len()),
            })
            .sum();
        core.puts.push((address.to_owned(), uploads));
        let done = News::Put {
            id,
            address: address.to_owned(),
            paths,
            failed,
        };
        core.news.push_back(News::Sending { id, sent: 0, total });
        if core.hold_puts {
            let sent = total / 2;
            core.news.push_back(News::Sending { id, sent, total });
            core.held_puts.push(done);
        } else {
            core.news.push_back(News::Sending {
                id,
                sent: total,
                total,
            });
            core.news.push_back(done);
        }
    }

    fn stop_put(&mut self, id: u64) {
        self.core().stopped_puts.push(id);
    }

    fn network_changed(&mut self) {
        self.core().network_changes += 1;
    }

    fn round_trip(&self) -> Option<Duration> {
        self.core().round_trip
    }

    fn machine(&mut self, call: MachineCall) {
        let mut core = self.core();
        core.machine_calls.push(call.clone());
        let mut result = core.machine(&call);
        let changed = result.is_ok();
        if let MachineCall::Move(step) = &call
            && let Ask::Add(entry) = &step.ask
            && changed
            && core.loses_answer.take_if(|a| *a == entry.address).is_some()
        {
            result = Err(super::unavailable("lost the core"));
        }
        if changed && core.lists_before_answers {
            core.post_machines();
        }
        core.news.push_back(News::Machine { call, result });
        if changed {
            core.post_machines();
        }
    }
}
