use std::time::SystemTime;

use herdr_frontend::State;
use herdr_frontend::chats::targeted;
use herdr_frontend::link::Upload;
use herdr_frontend::mobile::{Machine, Press};
use herdr_frontend::state::Status;
use herdr_frontend::toast;
use rune::{AppSpec, Runtime, TouchPhase, Waker};

use crate::boot::{Boot, Connection};
use crate::keys;
use crate::log::span;
use crate::network::Path;
use crate::reach::Reach;

pub struct Session {
    pub boot: Boot,
    pub connection: Option<Connection>,
    pub era: u64,
    landed: Option<(u64, f32, f32)>,
    away: Option<Core>,
    left: Option<SystemTime>,
    pub(crate) waiting: Vec<Waiting>,
    pub(crate) reach: Reach,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Core {
    Kept,
    LetGo,
}

pub enum Waiting {
    Files {
        era: u64,
        address: String,
        uploads: Vec<Upload>,
    },
    Toast {
        era: u64,
        title: String,
        body: String,
    },
}

impl Session {
    pub fn start(boot: Boot) -> (Session, AppSpec<State>, State) {
        let (spec, state, connection) = boot.state(None, None);
        let session = Session {
            boot,
            connection,
            era: 0,
            landed: None,
            away: None,
            left: None,
            waiting: Vec::new(),
            reach: Reach::default(),
        };
        (session, spec, state)
    }

    pub fn switch(&mut self, rt: &mut Runtime<State>, machine: Option<Machine>, waker: Waker) {
        if let Some(Connection { machine: old, .. }) = &self.connection {
            let why = match &machine {
                None => "The machine was deleted".to_owned(),
                Some(new) if new.name != old.name => format!("You picked {}", new.name),
                Some(new) if new.destination() == old.destination() => "You picked it again".into(),
                Some(_) => "Its address changed".into(),
            };
            self.boot.log.let_go(&old.name, &why);
        }
        self.reach.stop(&self.boot.log, "You changed the machine");
        rt.state.release_link();
        let mobile = rt.state.mobile.take().map(|mobile| *mobile);
        let (_, mut state, connection) = self.boot.state(machine, mobile);
        state.laid_out_as(&rt.state);
        rt.state = state;
        State::setup(&mut rt.state, waker);
        self.connection = connection;
        self.era += 1;
    }

    pub fn away(&self) -> bool {
        self.away.is_some()
    }

    pub fn leave(&mut self, state: &mut State) -> Core {
        self.boot.log.app("Horde went to the background", "");
        self.left = Some(SystemTime::now());
        self.reach
            .stop(&self.boot.log, "Horde went to the background");
        state.pause();
        self.away = Some(Core::Kept);
        if self.connection.is_none() {
            self.let_go(state);
        }
        self.away.unwrap_or(Core::LetGo)
    }

    pub fn let_go(&mut self, state: &mut State) -> bool {
        if self.away != Some(Core::Kept) {
            return false;
        }
        self.away = Some(Core::LetGo);
        if let Some(connection) = &self.connection {
            let why = "Horde was in the background";
            self.boot.log.let_go(&connection.machine.name, why);
        }
        state.disconnect("in the background");
        true
    }

    pub fn back(&mut self, state: &mut State) -> Option<Core> {
        let core = self.away.take()?;
        let gone = self.left.take().and_then(|left| left.elapsed().ok());
        let gone = gone.map_or(String::new(), |gone| format!("After {}", span(gone)));
        self.boot.log.app("Horde came back", &gone);
        self.boot.log.network(None);
        if core == Core::LetGo
            && let Some(connection) = &self.connection
        {
            state.connect(connection.link());
        }
        state.resume();
        Some(core)
    }

    /// What the system says about the network, each time it says it.
    pub fn networks(&self, path: &Path) {
        self.boot.log.network(Some(path.satisfied));
    }

    pub fn wait(&mut self, waiting: Waiting) {
        self.waiting.extend(self.reach.follow(waiting));
    }

    pub fn unwait(&mut self, rt: &mut Runtime<State>) -> bool {
        if self.waiting.is_empty() || self.away() {
            return false;
        }
        let waited = self.waiting.len();
        let can_send = matches!(rt.state.status, Status::Connected | Status::Down(_));
        for waiting in std::mem::take(&mut self.waiting) {
            match waiting {
                Waiting::Files {
                    address, uploads, ..
                } if targeted(&address).is_some() => {
                    rt.update(|s, tx| s.mobile_send(&address, uploads, tx));
                }
                Waiting::Files { era, .. } | Waiting::Toast { era, .. } if era != self.era => {}
                Waiting::Files {
                    address, uploads, ..
                } if can_send => rt.update(|s, tx| s.mobile_send(&address, uploads, tx)),
                Waiting::Files { .. } => self.waiting.push(waiting),
                Waiting::Toast { title, body, .. } => rt.state.mobile_error(&title, &body),
            }
        }
        self.waiting.len() < waited
    }

    pub fn pinned(&mut self, rt: &mut Runtime<State>) {
        let Some(connection) = &mut self.connection else {
            return;
        };
        let pinned = connection.host_key.lock().ok().and_then(|k| k.clone());
        if let Some(key) = pinned
            && connection.machine.host_key.as_deref() != Some(key.as_str())
        {
            rt.state.mobile_pinned(&connection.machine.name, &key);
            connection.machine.host_key = Some(key);
        }
    }

    pub fn land(&mut self, rt: &mut Runtime<State>, id: u64, x: f32, y: f32) {
        let on_toast = toast::under(rt, in_view(rt, (x, y)));
        rt.state.mobile_on_toast(on_toast);
        self.landed = Some((id, x, y));
    }

    pub fn lift(&mut self, id: u64, x: f32, y: f32) -> bool {
        const SLOP: f32 = 10.0;
        self.landed
            .take()
            .is_some_and(|(i, lx, ly)| i == id && (x - lx).abs() < SLOP && (y - ly).abs() < SLOP)
    }

    pub fn touch(
        &mut self,
        rt: &mut Runtime<State>,
        id: u64,
        phase: TouchPhase,
        (x, y): (f32, f32),
        time: f64,
    ) {
        match phase {
            TouchPhase::Started => {
                rt.state.mobile_finger(true);
                self.land(rt, id, x, y);
            }
            TouchPhase::Moved => {}
            TouchPhase::Ended => {
                if self.lift(id, x, y) {
                    rt.state.mobile_tapped();
                }
            }
            TouchPhase::Cancelled => self.landed = None,
        }
        let (x, y) = in_view(rt, (x, y));
        rt.touch(id, phase, x, y, time);
    }
}

/// Rune takes input in the points of the zoomed view, and a phone gives the window's.
pub fn in_view(rt: &Runtime<State>, (x, y): (f32, f32)) -> (f32, f32) {
    let zoom = rt.zoom();
    (x / zoom, y / zoom)
}

pub fn send(rt: &mut Runtime<State>, press: Press) {
    match press
        .base
        .and_then(keys::physical_of)
        .or_else(|| keys::physical_of_key(&press.event.key))
    {
        Some(physical) => rt.key_with(press.event, physical, press.base),
        None => rt.key(press.event),
    }
}

pub fn type_text(rt: &mut Runtime<State>, text: &str) {
    for event in keys::typed(text) {
        for press in rt.state.mobile_typed(event) {
            send(rt, press);
        }
    }
}

pub fn deliver(rt: &mut Runtime<State>, press: keys::Press, down: bool, repeat: bool) {
    match press {
        keys::Press::Key {
            event,
            physical,
            base,
        } => {
            let input = rune::PhysicalInput::Key {
                key: physical,
                mods: event.mods,
                pressed: down,
                repeat,
                text: None,
                consumed_mods: Default::default(),
            };
            rt.physical_key_input(input, event, base);
        }
        keys::Press::Modifiers(mods) => rt.update(|s, tx| State::on_modifiers(s, mods, tx)),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use herdr_frontend::link::{Fake, Out};
    use herdr_frontend::mobile::{Device, Machines};
    use herdr_frontend::{app, fixtures};
    use rune::Env;

    use super::*;
    use crate::Turns;

    #[test]
    fn a_switch_that_never_draws_without_a_terminal_still_sizes_the_new_one() {
        const PHONE: (f32, f32) = (402.0, 874.0);
        let folder = std::env::temp_dir().join(format!("horde-switch-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("state")).unwrap();
        let mut machines = Machines::default();
        machines.add("MacBook", "eli@127.0.0.1:1").unwrap();
        let devbox = machines.add("devbox", "eli@127.0.0.1:1").unwrap().clone();
        machines.last = Some("MacBook".into());
        std::fs::write(folder.join("state/machines.json"), machines.to_json()).unwrap();

        let boot = Boot::new(&folder, Device::Phone, "a phone", "iOS 27.2");
        let (mut session, _, state) = Session::start(boot);
        let mut rt = app().headless_runtime(PHONE, Env::new(true, 2.0));
        rt.state = state;
        let connect = |rt: &mut Runtime<State>| {
            let core = fixtures::demo_core();
            rt.state.window_sized(PHONE.0, PHONE.1);
            rt.state.connect(Box::new(core.clone()));
            rt.state.settle();
            for _ in 0..3 {
                rt.invalidate();
                rt.frame(1.0 / 60.0);
            }
            let core = core.core();
            let resized = core.sent.iter().filter_map(|(address, out)| match out {
                Out::Resize { cols, rows } => Some((address.clone(), *cols, *rows)),
                _ => None,
            });
            resized.collect::<Vec<_>>()
        };
        let first = connect(&mut rt);
        session.switch(&mut rt, Some(devbox), Arc::new(|| {}));
        let second = connect(&mut rt);
        std::fs::remove_dir_all(&folder).unwrap();

        assert!(!first.is_empty());
        assert_eq!(second.last(), first.last());
    }

    const MACHINES: &str = r#"{
        "list": [{"name": "MacBook", "host": "127.0.0.1", "port": 1, "user": "eli"}],
        "last": "MacBook"
    }"#;

    fn session(name: &str, machines: &str) -> (Session, Runtime<State>, Fake) {
        let dir = std::env::temp_dir().join(format!("horde-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("state/machines.json"), machines).unwrap();
        let (session, _, state) =
            Session::start(Boot::new(&dir, Device::Phone, "a test", "iOS 27.2"));
        let mut rt = app().headless_runtime((412.0, 915.0), Env::new(true, 2.0));
        rt.state = state;
        let fake = fixtures::demo_core();
        rt.state.connect(Box::new(fake.clone()));
        State::setup(&mut rt.state, Arc::new(|| {}));
        rt.state.window_sized(412.0, 915.0);
        rt.state.settle();
        frames(&mut rt);
        (session, rt, fake)
    }

    fn frames(rt: &mut Runtime<State>) {
        for _ in 0..3 {
            rt.invalidate();
            rt.frame(1.0 / 60.0);
        }
    }

    fn file(era: u64) -> Waiting {
        Waiting::Files {
            era,
            address: "t1".into(),
            uploads: vec![Upload::Bytes {
                name: "shot.png".into(),
                data: vec![1].into(),
            }],
        }
    }

    fn toasts(rt: &Runtime<State>) -> Vec<String> {
        let shown = &rt.state.toasts.shown;
        shown.iter().map(|t| t.toast.title.clone()).collect()
    }

    #[test]
    fn back_in_time_the_core_is_the_same_one() {
        let (mut session, mut rt, fake) = session("in-time", MACHINES);
        let attached = fake.core().attaches.len();
        assert!(attached > 0);
        assert_eq!(session.leave(&mut rt.state), Core::Kept);
        assert!(session.away());
        assert_eq!(
            fake.core().detached.len(),
            attached,
            "every pane detaches as the app leaves"
        );
        assert_eq!(session.back(&mut rt.state), Some(Core::Kept));
        assert_eq!(rt.state.status, Status::Connected);
        frames(&mut rt);
        assert_eq!(fake.core().attaches.len(), 2 * attached);
        assert!(!session.let_go(&mut rt.state), "a timer that fires late");
        assert_eq!(rt.state.status, Status::Connected);
        assert_eq!(session.back(&mut rt.state), None);
    }

    #[test]
    fn once_let_go_coming_back_connects_again() {
        let (mut session, mut rt, fake) = session("let-go", MACHINES);
        session.leave(&mut rt.state);
        assert!(session.let_go(&mut rt.state));
        assert_eq!(rt.state.status, Status::Down("in the background".into()));
        assert!(!session.let_go(&mut rt.state));
        let attached = fake.core().attaches.len();
        assert_eq!(session.back(&mut rt.state), Some(Core::LetGo));
        assert_eq!(rt.state.status, Status::Connecting);
        assert_eq!(fake.core().attaches.len(), attached);
    }

    #[test]
    fn with_no_machine_theres_nothing_to_keep() {
        let (mut session, mut rt, _) = session("no-machine", "{}");
        assert_eq!(session.leave(&mut rt.state), Core::LetGo);
        assert_eq!(session.back(&mut rt.state), Some(Core::LetGo));
        assert!(!session.away());
    }

    #[test]
    fn files_read_while_away_go_once_the_app_is_back_and_connected() {
        let (mut session, mut rt, fake) = session("files", MACHINES);
        session.leave(&mut rt.state);
        session.wait(file(session.era));
        session.wait(Waiting::Toast {
            era: session.era,
            title: "Couldn't send a.heic".into(),
            body: "It can't be read".into(),
        });
        session.unwait(&mut rt);
        assert!(fake.core().puts.is_empty());
        assert!(toasts(&rt).is_empty());
        session.back(&mut rt.state);
        rt.state.status = Status::Connecting;
        session.unwait(&mut rt);
        assert!(fake.core().puts.is_empty());
        assert_eq!(toasts(&rt), ["Couldn't send a.heic"]);
        rt.state.status = Status::Connected;
        assert!(session.unwait(&mut rt));
        assert!(!session.unwait(&mut rt));
        assert_eq!(fake.core().puts.len(), 1);
    }

    #[test]
    fn the_hosts_swipe_to_the_left_closes_the_drawer_unless_it_started_on_a_toast() {
        for steps in [-3, 0, 3] {
            let (mut session, mut rt, _) = session(&format!("swipe-left{steps}"), MACHINES);
            rt.update(|s, tx| {
                s.zoom_by(steps);
                s.mobile_sidebar(true, tx);
            });
            session.wait(Waiting::Toast {
                era: session.era,
                title: "Couldn't send a.heic".into(),
                body: "It can't be read".into(),
            });
            session.unwait(&mut rt);
            frames(&mut rt);
            let zoom = rt.zoom();
            let card = format!("toast-{}", rt.state.toasts.shown[0].id);
            let [x, y, _, h] = rt.presented(&card).unwrap().0;
            let (x, y) = ((x + 60.0) * zoom, (y + h / 2.0) * zoom);
            let mut swipe = |rt: &mut Runtime<State>, y: f32| {
                session.touch(rt, 1, TouchPhase::Started, (x, y), 0.0);
                session.touch(rt, 1, TouchPhase::Moved, (x - 50.0, y), 0.02);
                rt.update(|s, tx| s.mobile_swiped_left(x, tx));
                session.touch(rt, 1, TouchPhase::Ended, (x - 50.0, y), 0.04);
                frames(rt);
                rt.state.sidebar.shown().is_some()
            };
            assert!(swipe(&mut rt, y), "{steps}: on the toast");
            assert!(toasts(&rt).is_empty(), "{steps}");
            assert!(!swipe(&mut rt, y), "{steps}: where it was");
        }
    }

    #[test]
    fn files_picked_for_another_machine_are_dropped() {
        let (mut session, mut rt, fake) = session("other-machine", MACHINES);
        let era = session.era;
        session.era += 1;
        session.wait(file(era));
        session.unwait(&mut rt);
        assert!(fake.core().puts.is_empty());
        assert!(session.waiting.is_empty());
    }

    #[test]
    fn letters_typed_while_the_app_is_busy_reach_the_terminal_in_order() {
        let (_, mut rt, fake) = session("busy", MACHINES);
        rt.update(|s, tx| s.mobile_sidebar(false, tx));
        frames(&mut rt);
        fake.core().sent.clear();
        let app = Rc::new(Turns::new());
        app.install(rt);
        let typed = |app: &Turns<Runtime<State>>, text: &'static str| {
            app.take(move |rt| type_text(rt, text));
        };
        typed(&app, "a");
        let keyboard = app.clone();
        app.take(move |rt| {
            for text in ["b", "c", "\u{8}", "d"] {
                typed(&keyboard, text);
            }
            frames(rt);
        });
        typed(&app, "e");
        app.ask(frames);
        let core = fake.core();
        let sent = core.sent.iter().filter_map(|(_, out)| match out {
            Out::Input(bytes) => Some(bytes.as_slice()),
            _ => None,
        });
        assert_eq!(sent.collect::<Vec<_>>().concat(), b"abc\x7fde");
    }

    fn wait_for(log: &crate::Log, machine: &str, what: &str) {
        let logged = || log.entries(Some(machine)).iter().any(|e| e.what == what);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !logged() {
            assert!(std::time::Instant::now() < deadline, "never logged {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn the_log_has_what_the_app_did_and_its_still_there_at_the_next_launch() {
        const BOTH: &str = r#"{
            "list": [
                {"name": "omarchy", "host": "127.0.0.1", "port": 1, "user": "eli"},
                {"name": "devbox", "host": "127.0.0.1", "port": 1, "user": "eli"}
            ],
            "last": "omarchy"
        }"#;
        let (mut session, mut rt, _) = session("log", BOTH);
        session.leave(&mut rt.state);
        session.let_go(&mut rt.state);
        session.back(&mut rt.state);
        wait_for(&session.boot.log, "omarchy", "Couldn't connect to omarchy");
        let path = Path {
            satisfied: false,
            interfaces: Vec::new(),
        };
        session.networks(&path);
        let devbox = rt.state.mobile().unwrap().machines.get("devbox").cloned();
        session.switch(&mut rt, devbox, Arc::new(|| {}));
        wait_for(&session.boot.log, "devbox", "Couldn't connect to devbox");
        let folder = session.boot.home.state().parent().unwrap().to_owned();
        drop((session, rt));

        let boot = Boot::new(&folder, Device::Phone, "a test", "iOS 27.2");
        let entries = boot.log.entries(None);
        let find = |what: &str| {
            let at = entries.iter().position(|e| e.what == what);
            at.unwrap_or_else(|| panic!("no {what}: {entries:#?}"))
        };
        let order = [
            "Horde opened",
            "Network",
            "Horde went to the background",
            "Let go of omarchy",
            "Horde came back",
            "Connecting to omarchy",
            "Couldn't connect to omarchy",
            "Network changed",
            "Connecting to devbox",
        ];
        assert!(order.map(find).is_sorted(), "{entries:#?}");
        let detail = |what: &str| entries[find(what)].detail.as_str();
        assert_eq!(detail("Let go of omarchy"), "Horde was in the background");
        assert_eq!(detail("Horde came back"), "After 0 s");
        assert_eq!(detail("Connecting to omarchy"), "eli@127.0.0.1:1");
        let failed = detail("Couldn't connect to omarchy");
        assert!(failed.contains("refused"), "{failed}");
        let picked = entries.iter().rfind(|e| e.what == "Let go of omarchy");
        assert_eq!(picked.unwrap().detail, "You picked devbox");
        let opened = entries.iter().filter(|e| e.what == "Horde opened");
        assert_eq!(opened.count(), 2);
    }

    #[test]
    fn nothing_typed_or_shown_and_no_key_reaches_the_log() {
        const TYPED: &str = "hunter2";
        const SHOWN: &str = "for your eyes only";
        let (mut session, mut rt, fake) = session("private", MACHINES);
        rt.update(|s, tx| s.mobile_sidebar(false, tx));
        frames(&mut rt);
        fake.output("t1", format!("\x1bc{SHOWN}").as_bytes());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let shows = |rt: &Runtime<State>| {
            let viewer = rt.state.viewers.get("t1");
            let pane = viewer.and_then(|v| v.pane.as_ref());
            pane.is_some_and(|pane| pane.snapshot.text().contains(SHOWN))
        };
        while !shows(&rt) {
            assert!(std::time::Instant::now() < deadline, "never shown");
            rt.state.settle();
            frames(&mut rt);
        }
        type_text(&mut rt, TYPED);
        rt.paste(TYPED);
        frames(&mut rt);
        let sent = fake.core().sent.iter().any(
            |(_, out)| matches!(out, Out::Input(bytes) if String::from_utf8_lossy(bytes).contains(TYPED)),
        );
        assert!(sent, "it reached the terminal");
        session.leave(&mut rt.state);
        session.let_go(&mut rt.state);
        session.back(&mut rt.state);
        wait_for(&session.boot.log, "MacBook", "Couldn't connect to MacBook");
        let shared = session.boot.log.share(None).unwrap();
        let text = std::fs::read_to_string(shared).unwrap();
        assert!(text.contains("Horde came back"), "{text}");
        assert!(!text.contains(TYPED) && !text.contains(SHOWN), "{text}");
        let secret = session.boot.identity.to_openssh();
        for line in secret
            .lines()
            .chain([session.boot.identity.public_line().as_str()])
        {
            assert!(!text.contains(line), "{text}");
        }
    }

    #[test]
    fn at_every_zoom_a_touch_lands_on_what_is_drawn_under_it() {
        for steps in [-5, -1, 0, 3] {
            let (mut session, mut rt, _) = session(&format!("zoom{steps}"), MACHINES);
            rt.state.zoom_by(steps);
            rt.update(|s, tx| s.mobile_sidebar(false, tx));
            frames(&mut rt);
            let zoom = rt.zoom();
            assert_eq!(zoom, rt.state.zoom());
            let on_screen = |rt: &Runtime<State>, key: &str| {
                let [x, y, w, h] = rt.presented(key).expect("it's drawn").0.map(|v| v * zoom);
                (x + w / 2.0, y + h / 2.0)
            };
            let tap = |session: &mut Session, rt: &mut Runtime<State>, at, time| {
                session.touch(rt, 1, TouchPhase::Started, at, time);
                session.touch(rt, 1, TouchPhase::Ended, at, time + 0.05);
                frames(rt);
            };
            let keyboard = on_screen(&rt, "keybar-keyboard");
            tap(&mut session, &mut rt, keyboard, 0.0);
            assert!(rt.state.mobile().unwrap().keyboard, "{zoom}: brought up");
            tap(&mut session, &mut rt, keyboard, 1.0);
            assert!(!rt.state.mobile().unwrap().keyboard, "{zoom}: put away");
            let sidebar = on_screen(&rt, "mobile-sidebar-button");
            tap(&mut session, &mut rt, sidebar, 2.0);
            assert!(rt.state.sidebar.shown().is_some(), "{zoom}");
        }
    }
}
