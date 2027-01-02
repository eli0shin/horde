use std::path::{Path, PathBuf};
use std::time::Duration;

use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::home::Home;
use herdr_frontend::link::packed;
use herdr_frontend::link::{Fake, Offline, Out, Upload};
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

fn launch(home: &Path, link: Option<Fake>) -> Runtime<State> {
    let mut rt = app().headless_runtime(CLOSED, Env::new(true, 2.0));
    rt.state = State::new(Box::new(Offline), Some(Home::at(home)), Keeper::default());
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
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
    /// Where he left the session on its chat before.
    fn new(name: &str) -> Phone {
        let home = Phone::home(name);
        let key = json!({"core": "core-tides", "session": fixtures::CHAT_SESSION});
        let view = json!({"as_chat": [key]}).to_string();
        std::fs::write(home.join("view.json"), view).unwrap();
        Phone::at(home, fixtures::chat_core())
    }

    fn installed(name: &str, fake: Fake) -> Phone {
        Phone::at(Phone::home(name), fake)
    }

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("horde-chat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    fn at(home: PathBuf, fake: Fake) -> Phone {
        Phone {
            rt: launch(&home, Some(fake.clone())),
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

    /// Another session in the terminal, on its chat.
    fn reads(&mut self, session: &str) {
        self.session(session);
        if element(&self.rt, "chat-talk").is_none() {
            self.tap("chat-switch-chat");
        }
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
        self.rt.state.mobile_tapped();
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
fn a_session_is_its_terminal_and_nothing_is_fetched_until_its_switched() {
    let mut phone = Phone::installed("installed", fixtures::chat_core());
    phone.status(StatusState::Working, "");
    phone.status(StatusState::Idle, "");
    assert!(element(&phone.rt, "chat-talk").is_none());
    assert_eq!(phone.attaches(), 1);
    assert!(phone.fake.core().feed_asked.is_empty());
    phone.tap("chat-switch-chat");
    phone.says(
        "new?n=5",
        json!({"a": null, "h": "21", "i": fixtures::chat_items()}),
    );
    assert!(texts(&phone.rt).contains("Both are done. All 48 tests pass."));
    assert_eq!(phone.fake.core().detached, ["t1"]);
    phone.view_kept();
    let again = launch(&phone.home, Some(fixtures::chat_core()));
    assert!(element(&again, "chat-talk").is_some(), "it's remembered");
}

#[test]
fn a_new_session_in_the_terminal_of_one_read_as_a_chat_is_its_terminal() {
    let mut phone = Phone::reading("taken-over");
    phone.kept(1);
    let before = phone.fake.core().feed_asked.len();
    phone.session("another");
    assert!(element(&phone.rt, "chat-talk").is_none());
    assert_eq!(phone.attaches(), 1);
    assert_eq!(phone.fake.core().feed_asked.len(), before);
    phone.view_kept();
    let away = launch(&phone.home, None);
    assert!(element(&away, "chat-talk").is_none(), "nor its old chat");
    assert_eq!(phone.saved(), [fixtures::CHAT_SESSION]);
}

#[test]
fn a_session_shows_as_its_chat_and_its_terminal_is_left_alone() {
    let phone = Phone::reading("shows");
    let shown = texts(&phone.rt);
    for words in [
        "Convert them. Also make the chart readable in the dark, and show me both.",
        "2 commands, 2 reads, 2 edits",
        "Both are done. All 48 tests pass.",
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
    let again = launch(&phone.home, Some(fake.clone()));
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
    let rt = launch(&phone.home, None);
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
    let again = launch(&phone.home, Some(fake.clone()));
    assert!(texts(&again).contains("Both are done. All 48 tests pass."));
    let asked = fake.core().feed_asked.clone();
    assert_eq!(asked, ["new?h=21&wait=25"], "only what's missing");
}

fn key(rt: &mut Runtime<State>, key: rune::Key, mods: rune::Mods) {
    rt.key(rune::KeyEvent { key, mods });
    frames(rt, 2);
}

fn types(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        key(rt, rune::Key::Text(c.into()), Default::default());
    }
}

fn wants_keyboard(rt: &Runtime<State>) -> bool {
    rt.state.wants_soft_keyboard(rt.presented_focus_key())
}

fn chat_key() -> model::chat::Key {
    model::chat::Key {
        core: "core-tides".into(),
        session: fixtures::CHAT_SESSION.into(),
    }
}

fn box_key() -> String {
    format!("chat-message-{}", fixtures::CHAT_SESSION)
}

fn written(rt: &Runtime<State>) -> String {
    rt.state.model.draft(&chat_key()).text
}

fn picked(name: &str, data: &[u8]) -> Vec<Upload> {
    vec![Upload::Bytes {
        name: name.into(),
        data: data.to_vec().into(),
    }]
}

impl Phone {
    /// What was sent to Pi.
    fn sent(&self) -> Vec<String> {
        let core = self.fake.core();
        let sent = core.feed_sent.iter().filter_map(|m| m["x"].as_str());
        sent.map(str::to_owned).collect()
    }

    fn attaches_file(&mut self, name: &str, data: &[u8]) {
        let target = herdr_frontend::chats::target(&chat_key());
        let files = picked(name, data);
        self.rt.update(|s, tx| s.mobile_send(&target, files, tx));
        self.frames(3);
    }
}

#[test]
fn what_he_types_goes_in_the_message_box_and_never_to_the_terminal() {
    let mut phone = Phone::reading("typed");
    assert!(!wants_keyboard(&phone.rt), "the keyboard is down");
    types(&mut phone.rt, "ls");
    assert_eq!(phone.rt.presented_focus_key(), Some(&*box_key()));
    assert!(wants_keyboard(&phone.rt));
    assert_eq!(written(&phone.rt), "ls");
    key(&mut phone.rt, rune::Key::Left, Default::default());
    types(&mut phone.rt, "-");
    assert_eq!(written(&phone.rt), "l-s", "the arrows move in it");

    let target = herdr_frontend::chats::target(&chat_key());
    let [x, y, w, h] = phone.rt.presented("keybar-keys").unwrap().0;
    phone.drag((x + w - 20.0, y + h / 2.0), (x + 20.0, y + h / 2.0));
    phone.tap("keybar-paste");
    phone.tap("keybar-share");
    let asked = phone.rt.state.take_mobile_requests();
    let want = [
        Request::Paste(target.clone()),
        Request::Share(target.clone()),
    ];
    assert_eq!(asked, want);
    phone
        .rt
        .update(|s, tx| s.mobile_pasted(&target, "x\ny", tx));
    phone.frames(2);
    assert_eq!(written(&phone.rt), "l-x\nys");

    phone.view_kept();
    phone.tap("chat-switch-terminal");
    let typed = phone.fake.sent_to("t1").into_iter();
    assert_eq!(typed.filter(|o| matches!(o, Out::Input(_))).count(), 0);
}

#[test]
fn the_strips_keyboard_button_brings_the_keyboard_for_the_box_and_puts_it_away() {
    let mut phone = Phone::reading("button");
    phone.tap("keybar-keyboard");
    assert!(wants_keyboard(&phone.rt));
    assert_eq!(phone.rt.presented_focus_key(), Some(&*box_key()));
    phone.rt.set_keyboard_inset(265.0);
    phone.frames(2);
    let low = message_box(&phone.rt);
    assert!(
        low[1] + low[3] <= CLOSED.1 - 265.0,
        "it stands on the keyboard"
    );
    phone.tap("keybar-keyboard");
    assert!(!wants_keyboard(&phone.rt));
    phone.rt.set_keyboard_inset(0.0);
    phone.frames(2);
    phone.tap("chat-message");
    assert!(wants_keyboard(&phone.rt), "a tap on the box brings it too");
    let focused = phone.rt.presented_focus_key().map(str::to_owned);
    phone.rt.state.mobile_keyboard_dismissed(focused.as_deref());
    phone.frames(2);
    phone.tap("chat-attach");
    assert!(!wants_keyboard(&phone.rt), "but one on a button doesn't");
}

#[test]
fn return_on_the_screen_starts_a_line_and_a_hardware_keyboards_sends() {
    let mut phone = Phone::reading("return");
    let shift = rune::Mods {
        shift: true,
        ..Default::default()
    };
    types(&mut phone.rt, "a");
    key(&mut phone.rt, rune::Key::Enter, Default::default());
    types(&mut phone.rt, "b");
    assert_eq!(written(&phone.rt), "a\nb");
    assert!(phone.sent().is_empty());
    phone.rt.update(|s, _| s.mobile_hardware_keyboard(true));
    phone.frames(2);
    key(&mut phone.rt, rune::Key::Enter, shift);
    types(&mut phone.rt, "c");
    assert_eq!(written(&phone.rt), "a\nb\nc");
    key(&mut phone.rt, rune::Key::Enter, Default::default());
    assert_eq!(phone.sent(), ["a\nb\nc"]);
    assert_eq!(written(&phone.rt), "");
    types(&mut phone.rt, "d");
    assert_eq!(written(&phone.rt), "d", "the box keeps the keyboard");
}

#[test]
fn the_box_grows_with_its_text_and_then_scrolls_with_the_cursor_in_view() {
    let mut phone = Phone::reading("grows");
    let heights: Vec<f32> = (0..9)
        .map(|n| {
            if n > 0 {
                key(&mut phone.rt, rune::Key::Enter, Default::default());
            }
            types(&mut phone.rt, "x");
            message_box(&phone.rt)[3]
        })
        .collect();
    assert!((heights[0] - 46.0).abs() < 1.1, "{heights:?}");
    assert!((heights[1] - heights[0] - 21.0).abs() < 0.5, "{heights:?}");
    assert_eq!(heights[5], heights[8], "six lines at most: {heights:?}");
    let [_, y, _, h] = message_box(&phone.rt);
    let caret = element(&phone.rt, &box_key())
        .unwrap()
        .caret
        .expect("a cursor");
    assert!(
        caret[1] >= y && caret[1] + caret[3] <= y + h,
        "{caret:?}, {y}, {h}"
    );
    let shown = texts(&phone.rt);
    assert!(
        shown.contains("Both are done."),
        "the chat stays at its end"
    );
}

#[test]
fn a_sent_message_shows_at_the_end_until_pi_has_it() {
    let mut phone = Phone::reading("sent");
    types(&mut phone.rt, "Fix it");
    phone.tap("chat-send");
    assert_eq!(phone.sent(), ["Fix it"]);
    let shown = texts(&phone.rt);
    assert!(
        shown.contains("Fix it") && !shown.contains("waiting"),
        "{shown}"
    );
    phone.says("send", json!({"st": "held"}));
    let n = phone.fake.core().feed_sent[0]["n"].clone();
    let bubbles = |phone: &Phone| texts(&phone.rt).matches("Fix it").count();
    let once = bubbles(&phone);
    phone.says(
        "new?h=21",
        json!({"a": "21", "h": "22", "i": [{"d": "22", "k": "u", "x": "Fix it", "n": n}]}),
    );
    assert_eq!(bubbles(&phone), once);
    assert!(element(&phone.rt, "chat-22").is_some());
    assert!(phone.rt.state.model.written().is_empty());
}

#[test]
fn the_first_message_of_a_session_shows_as_soon_as_its_sent() {
    let mut phone = Phone::new("first");
    phone.says(
        "new?n=5",
        json!({"a": null, "h": "0", "i": [], "t": {"v": "1", "now": 0}}),
    );
    assert!(texts(&phone.rt).contains("Nothing said yet"));
    types(&mut phone.rt, "Hello");
    phone.tap("chat-send");
    let shown = texts(&phone.rt);
    assert!(
        shown.contains("Hello") && !shown.contains("Nothing said yet"),
        "{shown}"
    );
}

#[test]
fn messages_written_offline_wait_there_and_go_at_the_next_launch_too() {
    let phone = Phone::reading("waits");
    phone.kept(1);
    let home = phone.home.clone();
    let mut rt = launch(&home, None);
    for text in ["Make the labels bigger.", "Then put it on my phone."] {
        types(&mut rt, text);
        let (x, y) = rt.find("chat-send").unwrap();
        rt.touch(9, TouchPhase::Started, x, y, 0.0);
        rt.touch(9, TouchPhase::Ended, x, y, 0.05);
        frames(&mut rt, 3);
    }
    let shown = texts(&rt);
    assert_eq!(shown.matches("waiting to send").count(), 2, "{shown}");
    types(&mut rt, "And a draft");
    let saved = |home: &Path| std::fs::read_to_string(home.join("chats/written.json"));
    phone.until(|home| saved(home).is_ok_and(|t| t.contains("And a draft")));
    drop(rt);

    let fake = fixtures::chat_core();
    let again = launch(&home, Some(fake.clone()));
    assert_eq!(written(&again), "And a draft");
    let sent = fake.core().feed_sent.clone();
    assert_eq!(sent.len(), 1, "one at a time");
    assert_eq!(sent[0]["x"], "Make the labels bigger.");
    assert_eq!(sent[0]["s"], fixtures::CHAT_SESSION);
}

#[test]
fn a_connection_dropped_in_the_middle_of_a_send_sends_it_once() {
    let mut phone = Phone::reading("dropped");
    types(&mut phone.rt, "Fix it");
    phone.tap("chat-send");
    phone.fake.lose_connection();
    phone.frames(3);
    assert!(texts(&phone.rt).contains("waiting to send"));
    phone.fake.come_back();
    phone.frames(4);
    let sent = phone.fake.core().feed_sent.clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1], "the same message, by its ID");
    phone.says("send", json!({"st": "held"}));
    let too_late = "an answer from before the drop";
    assert!(texts(&phone.rt).contains("waiting to send"), "{too_late}");
    phone.says("send", json!({"st": "in", "d": "22"}));
    phone.frames(3);
    assert_eq!(phone.fake.core().feed_sent.len(), 2);
    assert!(!texts(&phone.rt).contains("waiting to send"));
}

#[test]
fn a_chat_whose_terminal_was_shown_says_reconnecting_only_until_its_back() {
    let mut phone = Phone::reading("back");
    phone.tap("chat-switch-terminal");
    phone.tap("chat-switch-chat");
    phone.fake.lose_connection();
    phone.frames(3);
    assert!(texts(&phone.rt).contains("reconnecting"));
    phone.fake.come_back();
    phone.frames(4);
    assert!(!texts(&phone.rt).contains("reconnecting"));
}

#[test]
fn send_is_stop_while_pi_works_and_nothing_is_written() {
    let mut phone = Phone::reading("stop");
    assert!(element(&phone.rt, "chat-stop").is_none());
    phone.says(
        "new?h=21",
        json!({"t": {"v": "2", "now": 5_000, "w": 1_000}}),
    );
    assert!(element(&phone.rt, "chat-send").is_none());
    phone.tap("chat-stop");
    assert_eq!(phone.fake.core().feed_sent, [json!({"w": 1_000})]);
    phone.says("stop", json!({"st": "stopped"}));
    types(&mut phone.rt, "Then this");
    assert!(element(&phone.rt, "chat-stop").is_none());
    phone.tap("chat-send");
    assert_eq!(phone.sent(), ["Then this"]);
    key(&mut phone.rt, rune::Key::Escape, Default::default());
    let last = phone.fake.core().feed_sent.last().cloned();
    assert_eq!(
        last,
        Some(json!({"w": 1_000})),
        "esc stops Pi as in its terminal"
    );
    phone.says("new?h=21", json!({"t": {"v": "3", "now": 9_000}}));
    let count = phone.fake.core().feed_sent.len();
    key(&mut phone.rt, rune::Key::Escape, Default::default());
    assert_eq!(
        phone.fake.core().feed_sent.len(),
        count,
        "and only while it works"
    );
}

#[test]
fn files_show_in_the_box_go_beside_the_terminal_and_their_paths_in_the_message() {
    let mut phone = Phone::reading("files");
    phone.tap("chat-attach");
    let target = herdr_frontend::chats::target(&chat_key());
    assert_eq!(
        phone.rt.state.take_mobile_requests(),
        [Request::Share(target)]
    );
    let chart = fixtures::chart(160, 100, [122, 162, 247]);
    for (name, data) in [("IMG 42.png", &*chart), ("a.csv", b"a"), ("b.csv", b"b")] {
        phone.attaches_file(name, data);
    }
    assert!(
        phone.fake.core().puts.is_empty(),
        "nothing goes before he sends"
    );
    let out = |phone: &Phone| {
        let all = phone.rt.elements().into_iter();
        let all = all.filter(|e| e.key.as_deref() == Some("chat-file-out"));
        all.map(|e| (e.path, e.label.unwrap())).collect::<Vec<_>>()
    };
    let chips = out(&phone);
    assert_eq!(chips.len(), 3);
    assert_eq!(chips[2].1, "Remove b.csv");
    phone.tap(&chips[2].0);
    assert_eq!(out(&phone).len(), 2);
    types(&mut phone.rt, "See these");
    phone.tap("chat-send");
    assert!(out(&phone).is_empty());
    let puts = phone.fake.core().puts.clone();
    let went: Vec<_> = puts
        .iter()
        .map(|(a, u)| (&**a, u[0].name().unwrap()))
        .collect();
    assert_eq!(went, [("t1", "IMG 42.png".into()), ("t1", "a.csv".into())]);
    assert_eq!(phone.sent(), ["'/there/IMG 42.png' /there/a.csv See these"]);
    assert!(phone.rt.state.toasts.shown.is_empty());
}

#[test]
fn a_file_on_its_way_says_how_far_and_stop_puts_the_message_back() {
    let mut phone = Phone::reading("way");
    phone.attaches_file("clip.mov", &vec![0; 3 << 20]);
    types(&mut phone.rt, "Look");
    phone.fake.core().hold_puts = true;
    phone.tap("chat-send");
    let shown = texts(&phone.rt);
    assert!(shown.contains("sending clip.mov, 1.5 of 3.0 MB"), "{shown}");
    let mut all = phone.rt.elements().into_iter();
    let says = |e: &ElementInfo| e.text.as_ref().is_some_and(|t| t.contains("dark chart"));
    let [x, y, _, h] = all.find(says).expect("Pi's words").rect;
    phone.hold((x + 20.0, y + h / 2.0));
    assert!(element(&phone.rt, "mobile-edit-menu").is_some());
    phone.tap("chat-sent-stop");
    assert!(phone.fake.core().stopped_puts.is_empty(), "lets go of it");
    phone.tap("chat-sent-stop");
    assert_eq!(phone.fake.core().stopped_puts.len(), 1);
    assert_eq!(written(&phone.rt), "Look");
    assert!(!texts(&phone.rt).contains("sending clip.mov"));
    assert!(phone.sent().is_empty());
}

#[test]
fn a_file_kept_from_before_the_launch_still_goes() {
    let mut phone = Phone::reading("kept-file");
    phone.attaches_file("notes.txt", b"tides");
    phone.kept(1);
    let file = |home: &Path| {
        let folders = std::fs::read_dir(home.join("chats/files")).into_iter();
        let mut folders = folders.flatten().flatten();
        folders.find_map(|f| std::fs::read(f.path().join("notes.txt")).ok())
    };
    phone.until(|home| file(home).as_deref() == Some(b"tides"));
    let fake = fixtures::chat_core();
    let mut rt = launch(&phone.home, Some(fake.clone()));
    let (x, y) = rt.find("chat-send").unwrap();
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.05);
    frames(&mut rt, 3);
    let core = fake.core();
    assert!(matches!(&core.puts[0].1[..], [Upload::File(path)] if path.ends_with("notes.txt")));
    assert_eq!(core.feed_sent[0]["x"], "/there/notes.txt");
}

#[test]
fn a_message_for_the_session_before_asks_where_it_goes() {
    let mut phone = Phone::reading("before");
    phone.fake.lose_connection();
    phone.frames(2);
    for text in ["One", "Two", "Three"] {
        types(&mut phone.rt, text);
        phone.tap("chat-send");
    }
    phone.session("another");
    phone.fake.come_back();
    phone.frames(4);
    assert!(element(&phone.rt, "chat-talk").is_none());
    assert!(texts(&phone.rt).contains("A message waits for a closed session"));
    phone.tap("chat-switch-chat");
    phone.says("new?n=5", json!({"a": null, "h": "0", "i": []}));
    let asks = |phone: &Phone| texts(&phone.rt).matches("another session was here").count();
    assert_eq!(asks(&phone), 3);
    assert!(phone.sent().is_empty());
    let row = |phone: &Phone, button: &str| {
        let all = phone.rt.elements().into_iter();
        let mut all = all.filter(|e| e.key.as_deref() == Some(button));
        all.next().expect("a button").path
    };
    phone.tap(&row(&phone, "chat-sent-here"));
    assert_eq!(phone.sent(), ["One"]);
    assert_eq!(phone.fake.core().feed_sent[0]["s"], "another");
    phone.tap(&row(&phone, "chat-sent-edit"));
    phone.tap(&row(&phone, "chat-sent-drop"));
    assert_eq!(asks(&phone), 0);
    let here = model::chat::Key {
        session: "another".into(),
        ..chat_key()
    };
    assert_eq!(phone.rt.state.model.draft(&here).text, "Two");
}

#[test]
fn a_popup_over_the_chat_gives_the_keyboard_back_to_the_box() {
    let mut phone = Phone::reading("popup");
    types(&mut phone.rt, "Fix");
    let act = |phone: &mut Phone, action: model::Action| {
        phone.rt.update(|s, tx| s.act(action, tx));
        phone.frames(3);
    };
    act(&mut phone, model::Action::Open(model::Popup::Palette));
    types(&mut phone.rt, "zz");
    assert_eq!(written(&phone.rt), "Fix");
    act(&mut phone, model::Action::Popup(model::PopupAction::Close));
    assert_eq!(phone.rt.presented_focus_key(), Some(&*box_key()));
    types(&mut phone.rt, " it");
    assert_eq!(written(&phone.rt), "Fix it");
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

    let mut rt = launch(&phone.home, None);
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
    let mut phone = Phone::installed("added", fake);
    assert!(element(&phone.rt, "chat-talk").is_none());
    phone.tap("chat-switch-chat");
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
        phone.reads(&format!("other-{i}"));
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
        phone.reads(name);
        phone.says("new?n=5", one(name));
    }
    assert_eq!(phone.saved(), ["third", "second", fixtures::CHAT_SESSION]);
    phone.session("second");
    assert_eq!(phone.saved(), ["second", "third", fixtures::CHAT_SESSION]);
    phone.kept(3);

    let mut rt = launch(&phone.home, None);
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
        phone.reads(&format!("s{i}"));
        let said = json!([{"d": "1.0", "k": "a", "x": format!("Said in {i}")}]);
        phone.says("new?n=5", json!({"a": null, "h": "1", "i": said}));
    }
    phone.kept(11);

    let mut rt = launch(&phone.home, None);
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
