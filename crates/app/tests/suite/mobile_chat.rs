use std::path::{Path, PathBuf};
use std::time::Duration;

use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::home::Home;
use herdr_frontend::link::packed;
use herdr_frontend::link::{Fake, Offline, Out};
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile, Request, Round, Side, Strip};
use herdr_frontend::state::Attach;
use herdr_frontend::window::Keeper;
use herdr_frontend::{State, app};
use herdr_proto::types::MachineState;
use herdr_proto::{Status, StatusState};
use rune::{ElementInfo, Env, Runtime, TouchPhase};
use serde_json::{Value, json};

const CLOSED: (f32, f32) = (466.0, 678.0);

struct Phone {
    rt: Runtime<State>,
    fake: Fake,
    home: PathBuf,
}

fn launch(home: &Path, link: Option<Fake>, on: bool) -> Runtime<State> {
    let mut rt = app().headless_runtime(CLOSED, Env::new(true, 2.0));
    rt.state = State::new(Box::new(Offline), Some(Home::at(home)), Keeper::default());
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings {
        chat_view: on,
        ..Settings::fixture()
    });
    let mut machines = Machines::default();
    machines.add("MacBook", "eli@macbook.local").unwrap();
    machines.last = Some("MacBook".into());
    rt.state
        .set_mobile(Mobile::new(Device::Phone, machines, AppKey::default()));
    rt.state.window_sized(CLOSED.0, CLOSED.1);
    rt.state.sidebar.hidden = true;
    if let Some(fake) = link {
        rt.state.connect(Box::new(fake));
    }
    rt.state.settle();
    frames(&mut rt, 3);
    rt
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.state.settle();
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.state.settle();
}

impl Phone {
    fn new(name: &str) -> Phone {
        Phone::with(name, true)
    }

    fn on(name: &str, fake: Fake) -> Phone {
        let home = std::env::temp_dir().join(format!("horde-chat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        Phone {
            rt: launch(&home, Some(fake.clone()), true),
            fake,
            home,
        }
    }

    fn session(&mut self, session: &str) {
        let mut t = self.fake.core().terminals["t1"].clone();
        let label = format!("1 {session} /tmp/pi-chat/{session}.sock");
        t.labels.insert(model::chat::LABEL.into(), label);
        self.fake.update(t);
        self.frames(3);
    }

    /// Waits until so many conversations are on the device, with where he is.
    fn kept(&self, conversations: usize) {
        self.until(|home| {
            let folders = std::fs::read_dir(home.join("chats")).into_iter();
            let folders = folders.flatten().flatten();
            let whole = folders.filter(|f| f.path().join("conversation.json").exists());
            whole.count() >= conversations
        });
        self.view_kept();
    }

    /// Waits until the device has where he is now, and how each session shows.
    fn view_kept(&self) {
        let now = self.rt.state.model.saved_view().to_json();
        self.until(|home| std::fs::read_to_string(home.join("view.json")).is_ok_and(|t| t == now));
    }

    fn until(&self, done: impl Fn(&Path) -> bool) {
        for _ in 0..1000 {
            if done(&self.home) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never saved");
    }

    /// The saved sessions, as the next launch lists them.
    fn saved(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.home.join("chats/index.json"));
        let list: Value = serde_json::from_str(&text.unwrap_or("[]".into())).unwrap();
        let of = |k: &Value| k["session"].as_str().unwrap().to_owned();
        list.as_array().unwrap().iter().rev().map(of).collect()
    }

    fn with(name: &str, on: bool) -> Phone {
        let home = std::env::temp_dir().join(format!("horde-chat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let fake = fixtures::chat_core();
        Phone {
            rt: launch(&home, Some(fake.clone()), on),
            fake,
            home,
        }
    }

    /// On the session, with its whole conversation here.
    fn reading(name: &str) -> Phone {
        let mut phone = Phone::new(name);
        phone.says(
            "new?n=5",
            json!({"a": null, "h": "21", "i": fixtures::chat_items(), "t": {"v": "1", "now": 0}}),
        );
        phone
    }

    fn frames(&mut self, n: usize) {
        frames(&mut self.rt, n);
    }

    fn says(&mut self, call: &str, answer: Value) {
        self.fake.feed_says(call, packed(&answer));
        self.frames(4);
    }

    fn tap(&mut self, key: &str) {
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        self.rt.touch(9, TouchPhase::Started, x, y, 0.0);
        self.rt.touch(9, TouchPhase::Ended, x, y, 0.05);
        self.frames(3);
    }

    fn hold(&mut self, at: (f32, f32)) {
        self.rt.set_touch_long_press(0.5);
        self.rt.touch(5, TouchPhase::Started, at.0, at.1, 0.0);
        for _ in 0..40 {
            self.frames(1);
        }
        self.rt.touch(5, TouchPhase::Ended, at.0, at.1, 0.9);
        self.frames(4);
    }

    fn attaches(&self) -> usize {
        let core = self.fake.core();
        core.attaches.iter().filter(|a| a.terminal == "t1").count()
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.rt.touch(7, TouchPhase::Started, from.0, from.1, 0.0);
        for i in 1..=8 {
            let k = i as f32 / 8.0;
            let at = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
            self.rt
                .touch(7, TouchPhase::Moved, at.0, at.1, 0.1 * f64::from(i));
            self.frames(1);
        }
        self.rt.touch(7, TouchPhase::Ended, to.0, to.1, 1.0);
        self.frames(3);
    }

    fn status(&mut self, state: StatusState, msg: &str) {
        let mut t = self.fake.core().terminals["t1"].clone();
        t.status = Some(Status {
            state,
            app: "pi".into(),
            msg: msg.into(),
            ..Default::default()
        });
        self.fake.update(t);
        self.frames(3);
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// The closed Duo, with its clock and battery at the right.
fn beside_the_clock(rt: &mut Runtime<State>) {
    rt.set_safe_area([0.0, 84.0, 34.0, 0.0]);
    let strip = Strip::Side {
        side: Side::Right,
        edge: 27.667,
        top: 148.333,
        clear: 15.0,
        bottom: 20.0,
        round: Round {
            top: 55.0,
            bottom: 55.0,
        },
    };
    rt.update(|s, _| s.mobile_strip(Some(strip)));
    frames(rt, 3);
}

fn message_box(rt: &Runtime<State>) -> [f32; 4] {
    element(rt, "chat-box-card").expect("the message box").rect
}

fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn texts(rt: &Runtime<State>) -> String {
    let all = rt.elements().into_iter().filter_map(|e| e.text);
    all.collect::<Vec<_>>().join("\n")
}

#[test]
fn off_a_pi_session_is_its_terminal_and_has_no_switch() {
    let phone = Phone::with("off", false);
    assert!(element(&phone.rt, "chat-talk").is_none());
    assert!(element(&phone.rt, "chat-switch").is_none());
    assert_eq!(phone.attaches(), 1);
    assert!(phone.fake.core().feed_asked.is_empty());
}

#[test]
fn a_session_shows_as_its_chat_and_its_terminal_is_left_alone() {
    let phone = Phone::reading("shows");
    let shown = texts(&phone.rt);
    for words in [
        "Convert them. Also make the chart readable in the dark, and show me both.",
        "2 commands, 2 reads, 2 edits",
        "Both are done. All 48 tests pass.",
        "Message Pi",
    ] {
        assert!(shown.contains(words), "{words:?} in {shown}");
    }
    assert!(element(&phone.rt, "chat-switch").is_some());
    assert_eq!(phone.attaches(), 0, "it doesn't attach");
    assert!(
        !phone
            .fake
            .sent_to("t1")
            .iter()
            .any(|o| matches!(o, Out::Resize { .. })),
        "nor resize"
    );
    let asked = phone.fake.core().feed_asked.clone();
    assert!(
        asked.contains(&"new?h=21&t=1&wait=25".to_owned()),
        "{asked:?}"
    );
}

#[test]
fn the_switch_goes_to_the_terminal_and_back() {
    let mut phone = Phone::reading("switch");
    phone.tap("chat-switch-terminal");
    assert!(element(&phone.rt, "chat-talk").is_none());
    assert_eq!(phone.attaches(), 1);
    assert_eq!(phone.rt.state.viewers["t1"].attach, Attach::Attached);
    phone.view_kept();
    phone.tap("chat-switch-chat");
    assert!(element(&phone.rt, "chat-talk").is_some());
    assert_eq!(phone.fake.core().detached, ["t1"]);
    assert_ne!(phone.rt.state.viewers["t1"].attach, Attach::Attached);
    phone.view_kept();
    phone.tap("chat-switch-terminal");
    phone.view_kept();
    let fake = fixtures::chat_core();
    let again = launch(&phone.home, Some(fake.clone()), true);
    assert!(element(&again, "chat-talk").is_none(), "it's remembered");
    assert!(element(&again, "chat-switch").is_some());
    assert_eq!(fake.core().attaches.len(), 1);
}

#[test]
fn a_reply_grows_as_it_comes_and_pi_shows_how_long_it_has_worked() {
    let mut phone = Phone::reading("live");
    phone.says(
        "new?h=21",
        json!({
            "l": {"m": "9", "p": [{"b": 0, "o": 0, "n": 16, "x": "The widget had i"}]},
            "t": {"v": "2", "now": 200_000, "w": 92_000},
        }),
    );
    let shown = texts(&phone.rt);
    assert!(shown.contains("The widget had i"), "{shown}");
    assert!(shown.contains("Working 1m 48s"), "{shown}");
    phone.says(
        "new?h=21&l=9.0.16",
        json!({"l": {"m": "9", "p": [{"b": 0, "o": 16, "n": 27, "x": "ts own copy"}]}}),
    );
    assert!(texts(&phone.rt).contains("The widget had its own copy"));
}

#[test]
fn the_time_pi_has_worked_goes_on_by_itself() {
    let mut phone = Phone::reading("works");
    phone.says("new?h=21", json!({"t": {"v": "2", "now": 5_000, "w": 0}}));
    while phone.rt.state.pump(1.0) {}
    std::thread::sleep(Duration::from_millis(1100));
    assert!(phone.rt.state.pump(2.5), "a second later it's drawn again");
}

#[test]
fn an_error_that_stopped_pi_shows_where_working_was() {
    let mut phone = Phone::reading("error");
    let error = "You've hit your usage limit. It resets at 3pm.";
    phone.says("new?h=21", json!({"t": {"v": "2", "now": 0, "e": error}}));
    assert!(texts(&phone.rt).contains(&format!("Pi stopped: {error}")));
    assert!(element(&phone.rt, "chat-working").is_none());
}

#[test]
fn what_pi_asks_only_in_its_terminal_is_said_with_the_way_there() {
    let mut phone = Phone::reading("asks");
    phone.status(StatusState::Blocked, "Dangerous command:");
    let shown = texts(&phone.rt);
    assert!(
        shown.contains("Pi asks in its terminal: Dangerous command\n"),
        "{shown}"
    );
    phone.tap("chat-to-terminal");
    assert!(element(&phone.rt, "chat-talk").is_none());
    assert_eq!(phone.attaches(), 1);
}

#[test]
fn a_question_in_the_questions_popup_isnt_in_the_chat() {
    let mut phone = Phone::reading("question");
    phone.status(StatusState::Blocked, "Which station?");
    let mut t = phone.fake.core().terminals["t1"].clone();
    let role = json!({"role": "orchestrator", "orchestration": "o1"});
    t.labels
        .insert(model::agents::WATCH_LABEL.into(), role.to_string());
    let asking = fixtures::asking(&t, &[("q1", "Which station?")]);
    phone.fake.update(asking);
    phone.frames(3);
    assert!(!phone.rt.state.model.questions().listed().is_empty());
    assert!(element(&phone.rt, "chat-asks").is_none());
}

#[test]
fn a_group_opens_in_place_and_closes() {
    let mut phone = Phone::reading("group");
    let group = |phone: &Phone| {
        let rows = phone.rt.elements();
        rows.iter()
            .filter(|e| e.key.as_deref() == Some("chat-group"))
            .count()
    };
    assert!(group(&phone) >= 1);
    let top = |phone: &Phone| phone.rt.presented("chat-17.0/chat-group").unwrap().0[1];
    let was = top(&phone);
    phone.tap("chat-17.0/chat-group");
    assert!(texts(&phone.rt).contains("Loading…"));
    phone.says(
        "open?d=17.0",
        json!({"r": [
            {"d": "17.0", "k": "t", "t": "read", "x": "src/tide/parse.ts"},
            {"d": "17.1", "k": "t", "t": "bash", "x": "npm test", "o": "48 passed\n0 failed"},
        ]}),
    );
    let shown = texts(&phone.rt);
    assert!(shown.contains("$ npm test"), "{shown}");
    assert!((top(&phone) - was).abs() < 1.0, "it opens downwards");
    assert!(shown.contains("48 passed\n0 failed"), "{shown}");
    phone.tap("chat-17.0/chat-group");
    assert!(!texts(&phone.rt).contains("$ npm test"));
}

#[test]
fn small_pictures_show_and_a_tap_opens_the_original() {
    let mut phone = Phone::reading("pictures");
    let asked = phone.fake.core().feed_asked.clone();
    assert!(
        asked.contains(&"pic?d=20.0&w=332&h=208".to_owned()),
        "{asked:?}"
    );
    let chart = fixtures::chart(1600, 1000, [122, 162, 247]);
    {
        let mut core = phone.fake.core();
        let list = json!({"pictures": ["/tmp/chart.png"], "at": 0}).to_string();
        core.files
            .insert((None, "/tmp/p.json".into()), list.into_bytes());
        core.files.insert((None, "/tmp/chart.png".into()), chart);
    }
    phone.tap("chat-picture-20.0");
    phone.says("file?d=20.0", json!({"list": "/tmp/p.json"}));
    assert!(phone.rt.state.model.pictures().is_some());
}

#[test]
fn a_long_press_selects_a_word_and_copy_takes_it() {
    let mut phone = Phone::reading("select");
    let bubble = "chat-16/chat-bubble";
    let [x, y, w, h] = phone.rt.presented(bubble).unwrap().0;
    let at = (x + w / 2.0, y + h / 2.0 - 10.0);
    phone.hold(at);
    assert!(element(&phone.rt, "mobile-edit-menu").is_some(), "the menu");
    phone.tap("mobile-edit-copy");
    let copied = phone.rt.state.take_mobile_requests();
    let [Request::Copy(word)] = copied.as_slice() else {
        panic!("{copied:?}");
    };
    assert!(
        "Convert them. Also make the chart readable in the dark, and show me both."
            .contains(word.as_str())
            && !word.is_empty()
            && !word.contains(' '),
        "{word:?}"
    );
    assert!(element(&phone.rt, "mobile-edit-menu").is_none());
}

#[test]
fn a_bubble_holds_all_the_lines_of_its_message() {
    let phone = Phone::reading("bubble");
    let bubble = phone.rt.presented("chat-16/chat-bubble").unwrap().0;
    assert!(bubble[3] >= 2.0 * 21.0 + 18.0, "{bubble:?}");
}

#[test]
fn scrolled_up_a_button_goes_to_the_newest_message() {
    let mut phone = Phone::reading("newest");
    assert!(element(&phone.rt, "chat-newest").is_none());
    phone.drag((200.0, 200.0), (200.0, 560.0));
    assert!(element(&phone.rt, "chat-newest").is_some());
    phone.tap("chat-newest");
    phone.frames(3);
    assert!(element(&phone.rt, "chat-newest").is_none());
}

#[test]
fn a_sideways_swipe_over_the_chat_opens_the_agents() {
    let mut phone = Phone::reading("swipe");
    phone.drag((60.0, 300.0), (260.0, 305.0));
    assert!(phone.rt.state.sidebar.shown().is_some());
}

#[test]
fn what_was_read_shows_at_the_next_launch_before_anything_connects() {
    let mut phone = Phone::reading("offline");
    phone.frames(2);
    phone.kept(1);
    phone.until(|home| {
        let folders = std::fs::read_dir(home.join("chats")).unwrap().flatten();
        let mut inside = folders.filter_map(|f| std::fs::read_dir(f.path()).ok());
        let whole = |f: &std::fs::DirEntry| f.path().extension().is_none_or(|e| e != "tmp");
        inside.any(|files| files.flatten().filter(whole).count() == 3)
    });
    let rt = launch(&phone.home, None, true);
    let shown = texts(&rt);
    assert!(
        shown.contains("Both are done. All 48 tests pass."),
        "{shown}"
    );
    assert!(element(&rt, "chat-switch").is_none());
    let mut rt = rt;
    rt.state.sidebar.hidden = false;
    frames(&mut rt, 2);
    assert!(element(&rt, "agents-empty").is_none());
    let saved = rt.elements().into_iter().filter_map(|e| e.key);
    assert_eq!(saved.filter(|k| k.starts_with("chat-saved-")).count(), 1);

    let fake = fixtures::chat_core();
    let again = launch(&phone.home, Some(fake.clone()), true);
    assert!(texts(&again).contains("Both are done. All 48 tests pass."));
    let asked = fake.core().feed_asked.clone();
    assert_eq!(asked, ["new?h=21&wait=25"], "only what's missing");
}

#[test]
fn nothing_typed_or_pasted_over_a_chat_goes_to_its_terminal() {
    let mut phone = Phone::reading("typed");
    for c in ["l", "s"] {
        phone.rt.key(rune::KeyEvent {
            key: rune::Key::Text(c.into()),
            mods: Default::default(),
        });
        phone.frames(1);
    }
    phone.tap("keybar-paste");
    phone.tap("keybar-keyboard");
    assert!(phone.rt.state.take_mobile_requests().is_empty());
    let focused = phone.rt.presented_focus_key().map(str::to_owned);
    assert!(!phone.rt.state.wants_soft_keyboard(focused.as_deref()));
    phone.frames(2);
    assert_eq!(phone.attaches(), 0);
    phone.tap("chat-switch-terminal");
    let typed = phone.fake.sent_to("t1").into_iter();
    assert_eq!(typed.filter(|o| matches!(o, Out::Input(_))).count(), 0);
}

#[test]
fn turned_on_while_connected_the_session_on_screen_becomes_its_chat() {
    let mut phone = Phone::with("turned-on", false);
    let mut config = phone.rt.state.config.clone();
    config.settings.chat_view = true;
    phone.rt.state.configure(config);
    assert!(phone.rt.state.model.chats());
    phone.frames(1);
    phone.says(
        "new?n=5",
        json!({"a": null, "h": "21", "i": fixtures::chat_items()}),
    );
    assert!(texts(&phone.rt).contains("Both are done. All 48 tests pass."));
    assert_eq!(phone.fake.core().detached, ["t1"]);
}

#[test]
fn the_message_box_is_as_low_as_the_clock_leaves_it_connected_or_not() {
    let mut phone = Phone::reading("low");
    beside_the_clock(&mut phone.rt);
    let connected = message_box(&phone.rt);
    let end = CLOSED.0 - 68.3;
    assert!(connected[0] + connected[2] <= end, "{connected:?}");
    let under = CLOSED.1 - (connected[1] + connected[3]);
    assert!((8.0..=16.0).contains(&under), "{connected:?}");
    phone.rt.update(|s, tx| s.mobile_sidebar(true, tx));
    phone.frames(3);
    let [_, y, _, h] = element(&phone.rt, "mobile-drawer").unwrap().rect;
    assert!(y + h >= CLOSED.1 - 0.5, "the drawer covers the message box");
    phone.rt.update(|s, tx| s.mobile_sidebar(false, tx));
    phone.kept(1);

    let mut rt = launch(&phone.home, None, true);
    beside_the_clock(&mut rt);
    assert_eq!(message_box(&rt), connected);
    rt.state.window_sized(CLOSED.1, CLOSED.0);
    frames(&mut rt, 3);
    let wide = message_box(&rt);
    assert!(wide[0] + wide[2] <= CLOSED.1 - 68.3, "{wide:?}");
}

#[test]
fn a_selection_in_the_terminal_goes_when_its_chat_shows() {
    let mut phone = Phone::reading("selected");
    phone.tap("chat-switch-terminal");
    phone.hold((20.0, 60.0));
    assert!(phone.rt.state.mobile().unwrap().selection.is_some());
    phone.tap("chat-switch-chat");
    assert_eq!(phone.rt.state.mobile().unwrap().selection, None);
    phone.drag((60.0, 300.0), (260.0, 305.0));
    assert!(phone.rt.state.sidebar.shown().is_some());
}

#[test]
fn pi_on_an_added_machine_stops_working_on_screen_while_that_machine_is_away() {
    let fake = fixtures::chat_core();
    {
        let mut core = fake.core();
        core.machines = vec![fixtures::machine(
            "devbox",
            "devbox",
            MachineState::Connected,
        )];
        let doc = core.docs.remove(&None).unwrap();
        core.docs.insert(Some("devbox".into()), doc);
        let own = std::mem::take(&mut core.terminals);
        core.terminals = own
            .into_values()
            .map(|t| {
                let address = format!("devbox/{}", t.address);
                (address.clone(), herdr_proto::Terminal { address, ..t })
            })
            .collect();
    }
    let mut phone = Phone::on("added", fake);
    phone.says(
        "new?n=5",
        json!({"a": null, "h": "21", "i": fixtures::chat_items(),
            "t": {"v": "1", "now": 5_000, "w": 0}}),
    );
    assert!(element(&phone.rt, "chat-working").is_some());
    let mut machines = phone.fake.core().machines.clone();
    machines[0].state = MachineState::Unreachable;
    phone.fake.set_machines(machines);
    phone.frames(3);
    assert!(texts(&phone.rt).contains("Both are done."));
    assert!(element(&phone.rt, "chat-working").is_none());
}

#[test]
fn a_session_read_long_ago_asks_again_for_the_pictures_that_never_came() {
    let mut phone = Phone::new("again");
    phone.fake.core().feed.clear();
    phone.says(
        "new?n=5",
        json!({"a": null, "h": "21", "i": fixtures::chat_items()}),
    );
    let asked = |phone: &Phone| {
        let core = phone.fake.core();
        let all = core.feed_asked.iter();
        all.filter(|a| a.starts_with("pic?d=20.0")).count()
    };
    assert_eq!(asked(&phone), 1);
    phone.kept(1);
    for i in 0..9 {
        phone.session(&format!("other-{i}"));
    }
    phone.session(fixtures::CHAT_SESSION);
    assert!(texts(&phone.rt).contains("Both are done."));
    assert_eq!(asked(&phone), 2);
}

#[test]
fn every_session_read_is_listed_offline_the_last_one_read_first() {
    let mut phone = Phone::reading("listed");
    let one = |x: &str| json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "a", "x": x}]});
    for name in ["second", "third"] {
        phone.session(name);
        phone.says("new?n=5", one(name));
    }
    assert_eq!(phone.saved(), ["third", "second", fixtures::CHAT_SESSION]);
    phone.session("second");
    assert_eq!(phone.saved(), ["second", "third", fixtures::CHAT_SESSION]);
    phone.kept(3);

    let mut rt = launch(&phone.home, None, true);
    assert!(texts(&rt).contains("second"));
    rt.state.sidebar.hidden = false;
    frames(&mut rt, 2);
    let rows: Vec<String> = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key.filter(|k| k.starts_with("chat-saved-")))
        .collect();
    assert_eq!(rows.len(), 3);
    let (x, y) = rt.find(&rows[1]).unwrap();
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.05);
    frames(&mut rt, 3);
    assert!(texts(&rt).contains("third"));
    assert_eq!(phone.saved(), ["third", "second", fixtures::CHAT_SESSION]);
}

#[test]
fn however_many_saved_sessions_he_opens_offline_the_last_ones_show() {
    let mut phone = Phone::reading("nine");
    for i in 0..10 {
        phone.session(&format!("s{i}"));
        let said = json!([{"d": "1.0", "k": "a", "x": format!("Said in {i}")}]);
        phone.says("new?n=5", json!({"a": null, "h": "1", "i": said}));
    }
    phone.kept(11);

    let mut rt = launch(&phone.home, None, true);
    assert!(texts(&rt).contains("Said in 9"));
    let mut open = |i: usize| {
        rt.state.sidebar.hidden = false;
        frames(&mut rt, 2);
        let row = rt.elements().into_iter().filter_map(|e| e.key);
        let row = row.filter(|k| k.starts_with("chat-saved-")).nth(9 - i);
        let (x, y) = rt.find(&row.unwrap()).unwrap();
        rt.touch(9, TouchPhase::Started, x, y, 0.0);
        rt.touch(9, TouchPhase::Ended, x, y, 0.05);
        frames(&mut rt, 3);
        assert!(texts(&rt).contains(&format!("Said in {i}")), "{i}");
        let held = |i: &usize| {
            let key = model::chat::Key {
                core: "core-tides".into(),
                session: format!("s{i}"),
            };
            rt.state.model.chat(&key).is_some()
        };
        (0..10).filter(held).collect::<Vec<_>>()
    };
    for i in (2..9).rev() {
        open(i);
    }
    assert_eq!(open(1), [1, 2, 3, 4, 5, 6, 7, 8], "the ninth");
    assert_eq!(open(8), [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(open(0), [0, 1, 2, 3, 4, 5, 6, 8], "8 was read since 7");
}

#[test]
fn a_toast_over_the_chat_is_swiped_away_and_the_chat_stays_put() {
    let mut phone = Phone::reading("toast");
    for (dx, dy) in [(-120.0, 0.0), (120.0, 0.0), (0.0, 90.0)] {
        let toast = model::Toast::new(model::Level::Error, "t", "b");
        phone.rt.update(|s, _| s.toast(toast));
        phone.frames(2);
        let id = phone.rt.state.toasts.shown[0].id;
        let [x, y, w, h] = phone.rt.presented(&format!("toast-{id}")).unwrap().0;
        let last = |phone: &Phone| phone.rt.find("chat-16/chat-bubble");
        let (at, before) = ((x + w / 2.0, y + h / 2.0), last(&phone));
        phone.rt.update(|s, _| s.mobile_on_toast(true));
        phone.drag(at, (at.0 + dx, at.1 + dy));
        assert!(phone.rt.state.toasts.shown.is_empty(), "{dx}, {dy}");
        assert_eq!(last(&phone), before, "{dx}, {dy}");
        assert!(phone.rt.state.sidebar.shown().is_none(), "{dx}, {dy}");
    }
}
