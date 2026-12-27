use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use herdr_frontend::link::{Fake, Out, Upload};
use herdr_frontend::mobile::{Device, Line, Machines, machines};
use herdr_frontend::{app, fixtures};
use herdr_proto::types::MachineState;
use rune::Env;

use super::*;
use crate::session::Core;

const PHONE: (f32, f32) = (402.0, 874.0);

/// Three machines that show the same sessions, which run on omarchy.
struct Rig {
    session: Session,
    rt: Runtime<State>,
    omarchy: Fake,
    devbox: Fake,
    macbook: Fake,
    dialed: Rc<RefCell<Vec<String>>>,
    start: Instant,
    folder: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn own(id: &str) -> Fake {
    let fake = fixtures::demo_core();
    fake.core().id = Some(id.into());
    for (i, t) in fake.core().terminals.values_mut().enumerate() {
        t.pid = Some(100 + i as u32);
    }
    fake
}

/// A core that shows another's sessions, and whose own have the same ids.
fn relay(id: &str, name: &str, other: &Fake) -> Fake {
    let fake = own(id);
    let theirs = other.core();
    let mut core = fake.core();
    for t in core.terminals.values_mut() {
        t.pid = Some(900);
    }
    core.machines = vec![fixtures::machine(name, name, MachineState::Connected)];
    core.machines[0].machine.id = theirs.id.clone().unwrap();
    let doc = theirs.docs[&None].clone();
    core.docs.insert(Some(name.into()), doc);
    let own = |t: &&herdr_proto::Terminal| !t.address.contains('/');
    for t in theirs.terminals.values().filter(own) {
        let address = format!("{name}/{}", t.address);
        let t = herdr_proto::Terminal {
            address: address.clone(),
            ..t.clone()
        };
        core.terminals.insert(address.clone(), t);
        core.screens.insert(address, b"$ ".to_vec());
    }
    drop(core);
    fake
}

fn launch(
    folder: &std::path::Path,
    cores: [Fake; 3],
    dialed: &Rc<RefCell<Vec<String>>>,
) -> (Session, Runtime<State>) {
    let (mut session, _, state) =
        Session::start(Boot::new(folder, Device::Phone, "a test", "iOS 27.2"));
    let of = move |name: &str| {
        let at = ["omarchy", "devbox", "MacBook"]
            .iter()
            .position(|n| *n == name);
        cores[at.unwrap()].clone()
    };
    let chosen = of(&session.connection.as_ref().unwrap().machine.name);
    let seen = dialed.clone();
    session.reach.dial = Box::new(move |connection| {
        let name = &connection.machine.name;
        seen.borrow_mut().push(name.clone());
        Box::new(of(name))
    });
    let mut rt = app().headless_runtime(PHONE, Env::new(true, 2.0));
    rt.state = state;
    rt.state.connect(Box::new(chosen));
    State::setup(&mut rt.state, Arc::new(|| {}));
    rt.state.window_sized(PHONE.0, PHONE.1);
    rt.state.settle();
    (session, rt)
}

impl Rig {
    fn new(name: &str) -> Rig {
        let folder =
            std::env::temp_dir().join(format!("horde-reach-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("state")).unwrap();
        let mut machines = Machines::default();
        for name in ["devbox", "MacBook", "omarchy"] {
            machines.add(name, "eli@127.0.0.1:1").unwrap();
            machines.pin(name, "ssh-ed25519 AAAA");
        }
        machines.last = Some("omarchy".into());
        std::fs::write(folder.join("state/machines.json"), machines.to_json()).unwrap();

        let omarchy = own("omarchy-id");
        let (devbox, macbook) = (
            relay("devbox-id", "arch", &omarchy),
            relay("macbook-id", "arch", &omarchy),
        );
        macbook.core().unreachable = true;
        let dialed = Rc::new(RefCell::new(Vec::new()));
        let cores = [&omarchy, &devbox, &macbook].map(Clone::clone);
        let (session, rt) = launch(&folder, cores, &dialed);
        let mut rig = Rig {
            session,
            rt,
            omarchy,
            devbox,
            macbook,
            dialed,
            start: Instant::now(),
            folder,
        };
        rig.frames();
        rig.show("pn-4");
        rig.rt.update(|s, tx| s.mobile_sidebar(false, tx));
        rig.frames();
        assert_eq!(rig.at(0.0), Reached::default());
        rig
    }

    /// Starts Horde again, once what it keeps for that is on disk.
    fn launch_again(&mut self) {
        let state = self.folder.join("state");
        let place = self.rt.state.place();
        assert!(place.is_some());
        let last = self.on().to_owned();
        let read = |file: &str| std::fs::read_to_string(state.join(file)).unwrap_or_default();
        let saved = || {
            model::View::from_json(&read("view.json")).is_ok_and(|v| v.place == place)
                && Machines::from_json(&read(machines::FILE)).last.as_ref() == Some(&last)
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while !saved() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(saved());
        let cores = [&self.omarchy, &self.devbox, &self.macbook].map(Clone::clone);
        (self.session, self.rt) = launch(&self.folder, cores, &self.dialed);
        self.frames();
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.rt.invalidate();
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn show(&mut self, pane: &str) {
        let pane = pane.to_owned();
        self.rt
            .update(|s, tx| s.act(model::Action::FocusPane(pane), tx));
        self.frames();
    }

    fn at(&mut self, secs: f64) -> Reached {
        let now = self.start + Duration::from_secs_f64(secs);
        let reached = self
            .session
            .reach(&mut self.rt, now, &(Arc::new(|| {}) as Waker));
        self.frames();
        reached
    }

    fn on(&self) -> &str {
        self.rt
            .state
            .mobile()
            .unwrap()
            .connected
            .as_deref()
            .unwrap()
    }

    fn focused(&self) -> Option<String> {
        self.rt.state.model.focused_pane()
    }

    fn dots(&self) -> [Line; 3] {
        let rows = self.rt.state.mobile_machines();
        ["omarchy", "devbox", "MacBook"]
            .map(|name| rows.iter().find(|row| row.name == name).unwrap().line)
    }

    fn typed(&mut self, text: &str) {
        crate::session::type_text(&mut self.rt, text);
        self.frames();
    }

    /// What the log has about each machine, without the attempts, which `Connection::link` logs.
    fn logged(&self) -> Vec<(String, String)> {
        let entries = self.session.boot.log.entries(None).into_iter();
        let entries = entries.filter(|e| e.machine.is_some() && !e.what.contains("onnect"));
        entries.map(|e| (e.what, e.detail)).collect()
    }

    fn dialed(&self) -> Vec<String> {
        self.dialed.borrow().clone()
    }
}

fn input(fake: &Fake, address: &str) -> String {
    let sent = fake.sent_to(address);
    let bytes = sent.iter().filter_map(|out| match out {
        Out::Input(bytes) => Some(bytes.as_slice()),
        _ => None,
    });
    String::from_utf8(bytes.collect::<Vec<_>>().concat()).unwrap()
}

fn entry(what: &str, why: &str) -> (String, String) {
    (what.to_owned(), why.to_owned())
}

const TRYING: Line = Line::Connecting;

#[test]
fn back_with_the_chosen_machine_out_of_reach_his_session_goes_on_through_another() {
    let mut rig = Rig::new("back");
    rig.session.leave(&mut rig.rt.state);
    rig.session.let_go(&mut rig.rt.state);
    assert_eq!(rig.at(1.0), Reached::default());
    assert_eq!(rig.session.back(&mut rig.rt.state), Some(Core::LetGo));

    assert_eq!(rig.at(60.0).wake_after, Some(5.0));
    assert_eq!(rig.dots(), [TRYING, Line::Down, Line::Down]);
    assert!(rig.rt.state.reconnecting());
    assert!(rig.at(64.9).wake_after.is_some_and(|after| after < 0.11));
    assert!(rig.dialed().is_empty());

    assert!(rig.at(65.0).switched);
    assert_eq!(rig.dialed(), ["devbox", "MacBook"]);
    assert_eq!(rig.on(), "devbox");
    assert_eq!(rig.rt.state.status, Status::Connected);
    assert_eq!(rig.focused().as_deref(), Some("arch/pn-4"));
    assert_eq!(rig.dots(), [Line::Down, Line::Up, Line::Down]);
    assert!(rig.macbook.core().closed);
    let attached = |fake: &Fake| -> Vec<String> {
        let core = fake.core();
        core.attaches.iter().map(|a| a.terminal.clone()).collect()
    };
    assert_eq!(
        attached(&rig.devbox),
        ["arch/t4"],
        "and no other on the way"
    );
    assert!(!rig.rt.state.reconnecting());
    rig.typed("ls");
    assert_eq!(input(&rig.devbox, "arch/t4"), "ls");

    rig.omarchy.come_back();
    assert_eq!(rig.at(120.0), Reached::default());
    assert_eq!(rig.on(), "devbox", "it stays there");
    let file = rig.folder.join("state").join(machines::FILE);
    let deadline = Instant::now() + Duration::from_secs(5);
    let last = || Machines::from_json(&std::fs::read_to_string(&file).unwrap()).last;
    while last().as_deref() != Some("devbox") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(last().as_deref(), Some("devbox"), "at the next launch too");
}

#[test]
fn launched_with_the_chosen_machine_out_of_reach_his_session_opens_through_another() {
    let mut rig = Rig::new("launch-away");
    rig.omarchy.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.launch_again();
    assert_eq!(rig.focused(), None);
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    assert_eq!(rig.on(), "devbox");
    assert_eq!(rig.focused().as_deref(), Some("arch/pn-4"));

    rig.devbox.lose_connection();
    rig.frames();
    rig.launch_again();
    assert_eq!(rig.on(), "devbox");
    assert_eq!(rig.focused().as_deref(), Some("arch/pn-4"), "it was kept");
}

#[test]
fn launched_with_the_chosen_machine_in_reach_his_session_opens_there() {
    let mut rig = Rig::new("launch");
    rig.omarchy.lose_connection();
    rig.frames();
    rig.launch_again();
    for secs in [0.0, 5.0, 60.0] {
        assert_eq!(rig.at(secs), Reached::default());
    }
    assert_eq!(rig.on(), "omarchy");
    assert_eq!(rig.focused().as_deref(), Some("pn-4"));
    assert!(rig.dialed().is_empty());
}

#[test]
fn a_launch_that_loses_its_machine_before_his_session_is_in_still_finds_it() {
    let mut rig = Rig::new("launch-lost");
    rig.omarchy.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    rig.devbox.lose_connection();
    rig.frames();
    rig.devbox.core().hold_lists = true;
    rig.launch_again();
    assert_eq!(rig.on(), "devbox");
    let first = rig.focused();
    assert!(first.is_some() && first.as_deref() != Some("arch/pn-4"));
    rig.devbox.core().unreachable = true;
    rig.devbox.lose_connection();
    rig.omarchy.core().unreachable = false;
    rig.frames();
    rig.at(10.0);
    assert!(rig.at(15.0).switched);
    assert_eq!(rig.on(), "omarchy");
    assert_eq!(rig.focused().as_deref(), Some("pn-4"));
}

#[test]
fn a_session_he_started_on_while_his_last_one_loads_is_the_one_that_goes_on() {
    let mut rig = Rig::new("launch-started");
    rig.omarchy.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    rig.devbox.lose_connection();
    rig.frames();
    rig.devbox.core().hold_lists = true;
    rig.macbook = relay("macbook-id", "dev", &rig.devbox);
    rig.launch_again();
    assert_eq!(rig.focused().as_deref(), Some("pn-4"), "devbox's own");
    rig.rt.update(|s, tx| s.mobile_sidebar(false, tx));
    rig.frames();
    rig.typed("x");
    rig.devbox.confirm();
    rig.devbox.core().unreachable = true;
    rig.devbox.lose_connection();
    rig.frames();
    rig.typed("y");
    rig.at(10.0);
    assert!(rig.at(15.0).switched);
    rig.typed("z");
    assert_eq!(rig.on(), "MacBook");
    assert_eq!(rig.focused().as_deref(), Some("dev/pn-4"));
    assert_eq!(input(&rig.devbox, "t4"), "x");
    assert_eq!(input(&rig.macbook, "dev/t4"), "yz");
    assert_eq!(input(&rig.macbook, "t4"), "");
}

#[test]
fn what_he_types_while_its_frozen_goes_to_the_same_session_and_nothing_goes_twice() {
    let mut rig = Rig::new("typed");
    rig.typed("a");
    assert_eq!(input(&rig.omarchy, "t4"), "a");
    rig.omarchy.confirm();
    rig.omarchy.wait(true);
    rig.frames();
    rig.typed("b");
    assert_eq!(rig.at(10.0).wake_after, Some(5.0));
    assert_eq!(rig.dots(), [TRYING, Line::Down, Line::Down]);
    rig.typed("c");
    assert!(rig.at(15.0).switched);
    rig.typed("d");
    assert_eq!(input(&rig.devbox, "arch/t4"), "bcd");
    assert_eq!(input(&rig.devbox, "t4"), "", "devbox has a t4 of its own");
    assert_eq!(input(&rig.omarchy, "t4"), "a");
    assert!(rig.omarchy.core().abandoned, "a can't arrive after them");
}

#[test]
fn whats_held_behind_letters_that_may_have_gone_is_dropped() {
    let mut rig = Rig::new("sent");
    rig.typed("te");
    assert_eq!(input(&rig.omarchy, "t4"), "te");
    rig.omarchy.wait(true);
    rig.frames();
    rig.typed("h");
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    rig.typed("x");
    assert_eq!(input(&rig.omarchy, "t4"), "te");
    assert_eq!(input(&rig.devbox, "arch/t4"), "x");
}

#[test]
fn letters_sent_right_before_he_leaves_count_when_he_types_on_after_coming_back() {
    for (name, let_go) in [("kept", false), ("let-go", true)] {
        let mut rig = Rig::new(name);
        rig.typed("te");
        rig.session.leave(&mut rig.rt.state);
        if let_go {
            rig.session.let_go(&mut rig.rt.state);
            rig.omarchy.core().unreachable = true;
        }
        rig.rt.frame(40.0);
        rig.session.back(&mut rig.rt.state);
        rig.omarchy.wait(true);
        rig.frames();
        rig.typed("h");
        rig.at(0.0);
        assert!(rig.at(5.0).switched);
        rig.typed("x");
        assert_eq!(input(&rig.omarchy, "t4"), "te");
        assert_eq!(input(&rig.devbox, "arch/t4"), "x", "{name}");
    }
}

/// The orchestrator in t4 asks, which every core shows.
fn asks(rig: &mut Rig) {
    let watch = serde_json::json!({"role": "orchestrator", "orchestration": "o1"});
    let working = herdr_proto::StatusState::Working;
    for (fake, address) in [(&rig.omarchy, "t4"), (&rig.devbox, "arch/t4")] {
        let agent = fixtures::pi(address, working.clone(), "orchestrate", watch.clone());
        fake.update(fixtures::asking(&agent, &[("q1", "Merge?")]));
    }
    rig.rt.state.settle();
    rig.frames();
    assert_eq!(rig.rt.state.model.questions().open().len(), 1);
}

#[test]
fn a_half_typed_answer_goes_on_and_none_of_it_reaches_a_terminal() {
    let mut rig = Rig::new("answer");
    asks(&mut rig);
    let open = model::Action::Open(model::Popup::Questions);
    rig.rt.update(|s, tx| s.act(open, tx));
    rig.frames();
    rig.typed("do ");
    rig.omarchy.lose_connection();
    rig.frames();
    rig.typed("not ");
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    rig.typed("merge");
    let s = &rig.rt.state;
    assert_eq!(s.answer.text, "do not merge");
    let shown = s.model.questions().shown().unwrap();
    assert_eq!(shown.key.machine.as_deref(), Some("arch"));
    assert_eq!(s.model.questions().draft(&shown.key), "do not merge");
    for (fake, address) in [(&rig.omarchy, "t4"), (&rig.devbox, "arch/t4")] {
        assert_eq!(input(fake, address), "");
    }
}

#[test]
fn an_answer_sent_while_its_frozen_is_said_to_be_unsent_unless_it_got_there() {
    for (name, got_there) in [("unsent", false), ("answered", true)] {
        let mut rig = Rig::new(name);
        asks(&mut rig);
        let open = model::Action::Open(model::Popup::Questions);
        rig.rt.update(|s, tx| s.act(open, tx));
        rig.frames();
        rig.typed("yes");
        rig.omarchy.wait(true);
        rig.omarchy.core().quiet = true;
        rig.rt.state.waiting = true;
        rig.typed("\n");
        assert_eq!(*rig.rt.state.model.mode(), model::Mode::Normal);
        assert!(rig.rt.state.model.questions().listed().is_empty());
        if got_there {
            let asker = rig.devbox.core().terminals["arch/t4"].clone();
            rig.devbox.update(fixtures::asking(&asker, &[]));
        }
        rig.at(0.0);
        assert!(rig.at(5.0).switched);
        let s = &rig.rt.state;
        let said = s.toasts.shown.iter().map(|t| t.toast.title.as_str());
        let unsent = said.filter(|t| *t == "Your answer wasn't sent").count();
        assert_eq!(unsent, usize::from(!got_there), "{name}");
        assert_eq!(s.model.questions().listed().len(), unsent, "{name}");
        let calls = &rig.devbox.core().calls;
        let answers = calls.iter().filter(
            |c| matches!(c, model::Request::Exec(e) if e.argv.iter().any(|a| a == "answer")),
        );
        assert_eq!(answers.count(), 0, "it's never sent again by itself");
    }
}

#[test]
fn a_draft_left_in_a_closed_question_is_there_after_it() {
    let mut rig = Rig::new("draft");
    asks(&mut rig);
    let act = |rig: &mut Rig, action: model::Action| {
        rig.rt.update(|s, tx| s.act(action, tx));
        rig.frames();
    };
    act(&mut rig, model::Action::Open(model::Popup::Questions));
    rig.typed("later");
    act(&mut rig, model::Action::Popup(model::PopupAction::Close));
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    assert_eq!(*rig.rt.state.model.mode(), model::Mode::Normal);
    act(&mut rig, model::Action::Open(model::Popup::Questions));
    assert_eq!(rig.rt.state.answer.text, "later");
}

fn act(rig: &mut Rig, action: model::Action) {
    rig.rt.update(|s, tx| s.act(action, tx));
    rig.frames();
}

fn half_answered(name: &str) -> Rig {
    let mut rig = Rig::new(name);
    asks(&mut rig);
    act(&mut rig, model::Action::Open(model::Popup::Questions));
    rig.typed("half");
    rig
}

fn goes_over(rig: &mut Rig) {
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    assert_eq!(
        *rig.rt.state.model.mode(),
        model::Mode::Normal,
        "it still waits"
    );
}

fn question_is_back(rig: &mut Rig) {
    let s = &rig.rt.state;
    let shown = s.model.questions().shown().expect("the question");
    assert_eq!(shown.key.machine.as_deref(), Some("arch"));
    assert!(matches!(s.model.mode(), model::Mode::Popup(_)));
    rig.typed("!");
    assert_eq!(rig.rt.state.answer.text, "half!");
    assert_eq!(input(&rig.devbox, "arch/t4"), "");
}

#[test]
fn a_question_waiting_behind_a_file_comes_back_after_it() {
    for (name, closes_it) in [("file-closed", true), ("file-left", false)] {
        let mut rig = half_answered(name);
        let cwd = rig.rt.state.model.world().folder_of("t4").unwrap_or("");
        let argv = model::links::Lookup::of("/a.md").unwrap().argv(cwd);
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        fixtures::exec_answers(&rig.omarchy, &argv, 0, "0\tf\t/a.md\n");
        let link = model::Action::OpenLink {
            address: "t4".into(),
            link: "/a.md".into(),
            click: None,
        };
        act(&mut rig, link);
        let file = rig.rt.state.model.focused_terminal().unwrap().to_owned();
        assert_ne!(file, "t4");
        {
            let theirs = rig.omarchy.core();
            let mut core = rig.devbox.core();
            let doc = theirs.docs[&None].clone();
            core.docs.insert(Some("arch".into()), doc);
            let address = format!("arch/{file}");
            let terminal = herdr_proto::Terminal {
                address: address.clone(),
                ..theirs.terminals[&file].clone()
            };
            core.terminals.insert(address, terminal);
        }
        rig.rt.update(|s, tx| s.mobile_sidebar(true, tx));
        rig.frames();

        goes_over(&mut rig);
        let model = &rig.rt.state.model;
        assert_eq!(model.focused_terminal(), Some(&*format!("arch/{file}")));
        assert!(
            rig.rt.state.sidebar.shown().is_some(),
            "{name}: the drawer stays as he left it"
        );
        if closes_it {
            let tab = model.shown_tab().unwrap().id.clone();
            act(&mut rig, model::Action::CloseTabOf(tab));
        } else {
            act(&mut rig, model::Action::FocusAgent("arch/t4".into()));
        }
        question_is_back(&mut rig);
    }
}

#[test]
fn a_question_waiting_behind_a_peek_comes_back_after_it() {
    let mut rig = half_answered("peek");
    act(&mut rig, model::Action::Peek("t2".into()));
    goes_over(&mut rig);
    assert_eq!(rig.rt.state.model.peeked(), Some("arch/t2"));
    act(&mut rig, model::Action::ClosePeek);
    question_is_back(&mut rig);
}

#[test]
fn copy_mode_goes_on_in_the_same_session() {
    let mut rig = Rig::new("copy");
    let copy = model::Action::CopyMode;
    rig.rt.update(|s, tx| s.act(copy, tx));
    rig.frames();
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    let model::Mode::Copy(copy) = rig.rt.state.model.mode() else {
        panic!("{:?}", rig.rt.state.model.mode());
    };
    assert_eq!(copy.address, "arch/t4");
    rig.typed("j");
    rig.typed("q");
    assert_eq!(*rig.rt.state.model.mode(), model::Mode::Normal);
    assert_eq!(input(&rig.devbox, "arch/t4"), "");
}

#[test]
fn a_popup_that_lists_what_this_core_has_holds_the_move_until_its_closed() {
    let mut rig = Rig::new("popup");
    let open = model::Action::Open(model::Popup::Palette);
    rig.rt.update(|s, tx| s.act(open, tx));
    rig.frames();
    rig.omarchy.lose_connection();
    rig.frames();
    rig.typed("new");
    rig.at(0.0);
    rig.at(5.0);
    assert_eq!(rig.at(30.0), Reached::default(), "nothing to wake for");
    assert_eq!(rig.dots(), [TRYING; 3]);
    rig.typed("tab");
    assert_eq!(rig.rt.state.popup_field.text, "newtab");
    let close = model::Action::Popup(model::PopupAction::Close);
    rig.rt.update(|s, tx| s.act(close, tx));
    rig.frames();
    assert!(rig.at(31.0).switched);
    assert_eq!(rig.focused().as_deref(), Some("arch/pn-4"));
    assert_eq!(input(&rig.devbox, "arch/t4"), "");
}

#[test]
fn typing_for_a_program_that_has_ended_since_goes_nowhere() {
    let mut rig = Rig::new("ended");
    rig.omarchy.lose_connection();
    rig.frames();
    rig.typed("rm");
    let mut theirs = rig.devbox.core();
    theirs.terminals.get_mut("arch/t4").unwrap().pid = Some(7);
    drop(theirs);
    rig.at(0.0);
    assert!(rig.at(5.0).switched);
    rig.typed("x");
    assert_eq!(input(&rig.devbox, "arch/t4"), "x");
}

#[test]
fn with_all_of_them_out_of_reach_the_first_one_back_is_used() {
    let mut rig = Rig::new("none");
    rig.devbox.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    for secs in [5.0, 30.0, 600.0] {
        assert!(!rig.at(secs).switched);
        assert_eq!(rig.dots(), [TRYING; 3]);
        assert_eq!(rig.on(), "omarchy");
    }
    assert_eq!(rig.dialed().len(), 2, "one connect each, which retries");
    rig.devbox.come_back();
    assert!(rig.at(601.0).switched);
    assert_eq!(rig.on(), "devbox");
    let why = "It was out of reach for 10 min, and devbox answered";
    assert_eq!(
        rig.logged(),
        [
            entry("Let go of omarchy", why),
            entry(
                "Horde switched to devbox",
                "omarchy was out of reach for 10 min"
            ),
        ]
    );
    assert_eq!(rig.focused().as_deref(), Some("arch/pn-4"));
    assert_eq!(rig.dots(), [Line::Down, Line::Up, Line::Down]);
}

#[test]
fn with_all_of_them_out_of_reach_the_chosen_one_is_used_when_its_first_back() {
    let mut rig = Rig::new("chosen");
    rig.devbox.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    rig.at(5.0);
    rig.omarchy.come_back();
    rig.frames();
    assert_eq!(rig.at(30.0), Reached::default());
    assert_eq!(rig.on(), "omarchy");
    assert_eq!(rig.dots(), [Line::Up, Line::Down, Line::Down]);
    assert!(rig.devbox.core().closed && rig.macbook.core().closed);
}

#[test]
fn a_short_drop_doesnt_change_machines_and_each_drop_is_timed_alone() {
    let mut rig = Rig::new("short");
    for start in [0.0, 6.0] {
        rig.omarchy.lose_connection();
        rig.frames();
        assert_eq!(rig.at(start).wake_after, Some(5.0));
        assert_eq!(rig.dots(), [TRYING, Line::Down, Line::Down]);
        assert!(!rig.at(start + 3.4).switched);
        rig.omarchy.come_back();
        rig.frames();
        assert_eq!(rig.at(start + 3.5), Reached::default());
        assert_eq!(rig.dots(), [Line::Up, Line::Down, Line::Down]);
    }
    assert!(rig.dialed().is_empty());
    assert_eq!(rig.on(), "omarchy");
}

#[test]
fn on_another_network_the_chosen_machine_gets_its_time_again() {
    let mut rig = Rig::new("network");
    rig.devbox.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    rig.at(5.0);
    rig.session.network_changed(&mut rig.rt.state);
    assert_eq!(rig.omarchy.core().network_changes, 1);
    assert!(rig.devbox.core().closed);
    rig.devbox.core().unreachable = false;
    assert_eq!(rig.at(6.0).wake_after, Some(5.0));
    assert!(!rig.at(10.9).switched);
    assert!(rig.at(11.0).switched);
}

#[test]
fn a_machine_that_answers_with_a_refusal_is_stayed_on_so_its_reason_shows() {
    let mut rig = Rig::new("refused");
    rig.omarchy.core().refuses = true;
    rig.rt.state.connect(Box::new(rig.omarchy.clone()));
    rig.frames();
    for secs in [0.0, 5.0, 60.0] {
        assert_eq!(rig.at(secs), Reached::default());
    }
    assert!(rig.dialed().is_empty());
    let rows = rig.rt.state.mobile_machines();
    let row = rows.iter().find(|row| row.connected).unwrap();
    assert_eq!((row.status.as_str(), row.line), ("no answer", TRYING));
}

#[test]
fn another_that_refuses_is_asked_once_and_one_never_reached_isnt() {
    let mut rig = Rig::new("others");
    rig.devbox.core().refuses = true;
    let list = &mut rig.rt.state.mobile.as_mut().unwrap().machines.list;
    let macbook = list.iter_mut().find(|m| m.name == "MacBook").unwrap();
    macbook.host_key = None;
    rig.omarchy.lose_connection();
    rig.frames();
    for secs in [0.0, 5.0, 6.0, 60.0] {
        assert!(!rig.at(secs).switched);
    }
    assert_eq!(rig.dialed(), ["devbox"]);
    assert!(rig.devbox.core().closed);
    assert_eq!(rig.dots(), [TRYING, Line::Down, Line::Down]);
}

#[test]
fn a_machine_deleted_while_its_tried_isnt_gone_over_to() {
    let mut rig = Rig::new("deleted");
    rig.devbox.core().unreachable = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    rig.at(5.0);
    rig.rt.state.mobile_remove_machine("devbox");
    rig.devbox.come_back();
    assert!(!rig.at(6.0).switched);
    assert!(rig.devbox.core().closed);
}

#[test]
fn the_log_says_why_a_machine_that_answered_wasnt_used() {
    let leave = |rig: &mut Rig| {
        rig.session.leave(&mut rig.rt.state);
    };
    let network = |rig: &mut Rig| rig.session.network_changed(&mut rig.rt.state);
    let delete = |rig: &mut Rig| rig.rt.state.mobile_remove_machine("devbox");
    let another = |rig: &mut Rig| {
        rig.macbook.come_back();
        rig.devbox.core().hold_lists = false;
        let machines = rig.devbox.core().machines.clone();
        rig.devbox.set_machines(machines);
    };
    let quiet = |rig: &mut Rig| rig.devbox.wait(true);
    type Happens<'a> = &'a dyn Fn(&mut Rig);
    let cases: [(&str, Happens, f64, &str, &str); 5] = [
        (
            "left",
            &leave,
            6.0,
            "devbox",
            "Horde went to the background",
        ),
        ("moved", &network, 6.0, "devbox", "The network changed"),
        ("edited", &delete, 6.0, "devbox", GONE),
        (
            "beaten",
            &another,
            6.0,
            "MacBook",
            "Another machine answered first",
        ),
        ("quiet", &quiet, 8.0, "devbox", "It stopped answering"),
    ];
    for (name, happens, secs, machine, why) in cases {
        let mut rig = Rig::new(&format!("log-{name}"));
        rig.devbox.core().hold_lists = true;
        rig.omarchy.lose_connection();
        rig.frames();
        rig.at(0.0);
        assert!(!rig.at(5.0).switched);
        happens(&mut rig);
        rig.at(secs);
        let expected = entry(&format!("Let go of {machine}"), why);
        assert!(
            rig.logged().contains(&expected),
            "{name}: {:?}",
            rig.logged()
        );
    }
}

#[test]
fn a_layout_thats_slow_to_load_is_waited_for_behind_the_frozen_one() {
    let mut rig = Rig::new("slow");
    rig.devbox.core().hold_lists = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert_eq!(rig.at(5.0).wake_after, Some(2.0));
    assert_eq!(rig.focused().as_deref(), Some("pn-4"));
    assert_eq!(rig.dots(), [TRYING; 3]);
    assert!(!rig.at(6.0).switched);
    assert!(rig.devbox.core().attaches.is_empty());
    let mut theirs = rig.devbox.core();
    theirs.hold_lists = false;
    let machines = theirs.machines.clone();
    drop(theirs);
    rig.devbox.set_machines(machines);
    assert!(rig.at(6.5).switched);
    assert_eq!(rig.focused().as_deref(), Some("arch/pn-4"));
}

#[test]
fn a_session_the_other_machine_doesnt_show_doesnt_hold_it_up() {
    let mut rig = Rig::new("elsewhere");
    rig.devbox.core().machines.clear();
    rig.devbox.core().hold_lists = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.typed("ls");
    rig.at(0.0);
    assert!(!rig.at(5.0).switched);
    assert!(rig.at(7.0).switched);
    assert_eq!(rig.on(), "devbox");
    for address in ["t1", "t2", "t3", "t4"] {
        assert_eq!(input(&rig.devbox, address), "");
    }
}

#[test]
fn the_chosen_machine_back_while_the_other_loads_is_kept() {
    let mut rig = Rig::new("photo-finish");
    rig.devbox.core().hold_lists = true;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    assert!(!rig.at(5.0).switched);
    rig.omarchy.come_back();
    rig.frames();
    assert_eq!(rig.at(6.0), Reached::default());
    assert_eq!(rig.on(), "omarchy");
    assert!(rig.devbox.core().closed);
    rig.at(7.0);
    let why = "The chosen machine answered";
    assert_eq!(rig.logged(), [entry("Let go of devbox", why)]);
}

#[test]
fn a_file_chosen_before_the_move_goes_to_the_same_session_after_it() {
    let mut rig = Rig::new("file");
    let file = |era: u64, address: &str| Waiting::Files {
        era,
        address: address.into(),
        uploads: vec![Upload::Bytes {
            name: "shot.png".into(),
            data: vec![1].into(),
        }],
    };
    let era = rig.session.era;
    rig.omarchy.lose_connection();
    rig.frames();
    rig.at(0.0);
    rig.session.wait(file(era, "t4"));
    assert!(rig.at(5.0).switched);
    rig.session.wait(file(era, "t2"));
    rig.session.unwait(&mut rig.rt);
    let core = rig.devbox.core();
    let to: Vec<&str> = core.puts.iter().map(|(a, _)| a.as_str()).collect();
    assert_eq!(to, ["arch/t4", "arch/t2"]);
}
