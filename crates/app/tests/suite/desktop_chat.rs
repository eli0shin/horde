use std::path::PathBuf;

use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::home::Home;
use herdr_frontend::link::{Fake, Offline, packed};
use herdr_frontend::state::Attach;
use herdr_frontend::window::Keeper;
use herdr_frontend::{State, app};
use rune::clipboard::{MemoryClipboard, memory};
use rune::{ClipboardContent, ClipboardImage, ElementInfo, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};

const WINDOW: (f32, f32) = (1440.0, 900.0);

struct Desk {
    rt: Runtime<State>,
    fake: Fake,
    board: MemoryClipboard,
    home: PathBuf,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// With the sessions he left on their chats.
fn with(name: &str, chats: &[&str], fake: Fake) -> Desk {
    let home = std::env::temp_dir().join(format!("horde-desk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let key = |session: &&str| json!({"core": "core-tides", "session": session});
    let chats: Vec<Value> = chats.iter().map(key).collect();
    let view = json!({"as_chat": chats}).to_string();
    std::fs::write(home.join("view.json"), view).unwrap();
    let mut rt = app().headless_runtime(WINDOW, Env::new(true, 2.0));
    let board = memory();
    rt.use_clipboard(&board);
    rt.state = State::new(Box::new(Offline), Some(Home::at(&home)), Keeper::default());
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings {
        zoom: 1.0,
        ..Settings::fixture()
    });
    rt.state.window_sized(WINDOW.0, WINDOW.1);
    rt.state.connect(Box::new(fake.clone()));
    let mut desk = Desk {
        rt,
        fake,
        board,
        home,
    };
    desk.frames(4);
    desk
}

/// On the session, with its whole conversation here.
fn reading(name: &str) -> Desk {
    let mut desk = with(name, &[fixtures::CHAT_SESSION], fixtures::chat_core());
    let first =
        json!({"a": null, "h": "21", "i": fixtures::chat_items(), "t": {"v": "1", "now": 0}});
    desk.says("new?n=5", first);
    desk
}

impl Desk {
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.rt.state.settle();
            self.rt.invalidate();
            self.rt.frame(1.0 / 60.0);
        }
        self.rt.state.settle();
    }

    fn says(&mut self, call: &str, answer: Value) {
        self.fake.feed_says(call, packed(&answer));
        self.frames(4);
    }

    fn element(&self, key: &str) -> Option<ElementInfo> {
        let mut all = self.rt.elements().into_iter();
        all.find(|e| e.key.as_deref() == Some(key) && !e.exiting)
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        self.element(key).unwrap_or_else(|| panic!("no {key}")).rect
    }

    /// Where a text is drawn.
    fn text(&self, words: &str) -> [f32; 4] {
        let all = self.rt.elements().into_iter();
        let mut found = all.filter(|e| e.text.as_ref().is_some_and(|t| t.contains(words)));
        found.next().unwrap_or_else(|| panic!("no {words:?}")).rect
    }

    fn click(&mut self, (x, y): (f32, f32)) {
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frames(3);
    }

    fn press(&mut self, key: &str) {
        let at = self.rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        self.click(at);
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.rt.pointer_down(from.0, from.1);
        for i in 1..=6 {
            let k = i as f32 / 6.0;
            let at = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
            self.rt.pointer_move(at.0, at.1);
            self.frames(1);
        }
        self.rt.pointer_up(to.0, to.1);
        self.frames(3);
    }

    fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.frames(3);
    }

    fn write(&mut self, words: &str) {
        for c in words.chars() {
            self.rt.key(KeyEvent {
                key: Key::Text(c.to_string()),
                mods: Mods::default(),
            });
        }
        self.frames(3);
    }

    fn focused(&self) -> Option<String> {
        let all = self.rt.elements().into_iter();
        all.filter(|e| e.focused).find_map(|e| e.key)
    }

    fn draft(&self) -> model::chat::Draft {
        self.rt.state.model.draft(&self.session())
    }

    fn session(&self) -> model::chat::Key {
        self.rt.state.model.chat_offered("t1").expect("a chat")
    }

    fn sent(&self) -> Vec<String> {
        let chat = self.rt.state.model.chat(&self.session()).expect("a chat");
        chat.outgoing().iter().map(|m| m.text.clone()).collect()
    }
}

fn message_box() -> String {
    format!("chat-message-{}", fixtures::CHAT_SESSION)
}

fn shift() -> Mods {
    Mods {
        shift: true,
        ..Mods::default()
    }
}

#[test]
fn a_pi_session_is_its_terminal_with_the_switch_above_it() {
    let mut desk = with("terminal", &[], fixtures::chat_core());
    assert!(desk.element("chat-talk").is_none() && desk.element("chat-switch").is_some());
    assert_eq!(desk.rt.state.viewers["t1"].attach, Attach::Attached);
    assert!(desk.fake.core().feed_asked.is_empty());
    desk.rt
        .update(|s, tx| s.act(model::Action::ShowTab("tb-sh".into()), tx));
    desk.frames(3);
    assert!(desk.element("chat-switch").is_none(), "no Pi there");
}

#[test]
fn the_chat_is_a_column_in_the_middle_and_nothing_attaches_to_its_terminal() {
    let desk = reading("column");
    assert!(desk.fake.core().attaches.iter().all(|a| a.terminal != "t1"));
    let pane = desk.rect("chat-talk");
    let card = desk.rect("chat-box-card");
    assert_eq!(card[2], 764.0);
    let middle = |[x, _, w, _]: [f32; 4]| x + w / 2.0;
    assert!(
        (middle(card) - middle(pane)).abs() < 1.0,
        "{card:?} {pane:?}"
    );
    let reply = desk.text("All 48 tests pass");
    let left = middle(pane) - 370.0;
    assert!((reply[0] - left).abs() < 1.0, "{reply:?} from {left}");
    for bubble in desk.rt.elements() {
        if bubble.key.as_deref() == Some("chat-bubble") {
            let [x, _, w, _] = bubble.rect;
            assert!(w <= 590.0);
            assert!((x + w - (left + 740.0)).abs() < 1.0, "{:?}", bubble.rect);
        }
    }
}

#[test]
fn in_a_narrow_pane_the_chat_takes_its_width() {
    let mut desk = reading("narrow");
    desk.rt.set_viewport((760.0, 700.0), 2.0);
    desk.rt.state.window_sized(760.0, 700.0);
    desk.frames(4);
    let pane = desk.rect("chat-talk");
    let card = desk.rect("chat-box-card");
    assert!(pane[2] < 740.0);
    assert!(
        (card[2] - (pane[2] - 20.0)).abs() < 1.0,
        "{card:?} {pane:?}"
    );
}

#[test]
fn the_switch_goes_to_the_chat_and_back() {
    let mut desk = with("switch", &[], fixtures::chat_core());
    desk.press("chat-switch-chat");
    assert!(desk.element("chat-talk").is_some());
    assert_eq!(desk.fake.core().detached, ["t1"]);
    assert_eq!(desk.focused(), Some(message_box()));
    desk.press("chat-switch-terminal");
    assert!(desk.element("chat-talk").is_none());
    assert_eq!(desk.rt.state.viewers["t1"].attach, Attach::Attached);
    assert_eq!(desk.focused().as_deref(), Some("pane-pn-1"));
    desk.press("chat-switch-chat");
    assert_eq!(desk.focused(), Some(message_box()));
}

#[test]
fn the_message_box_has_the_keyboard_and_return_sends() {
    let mut desk = reading("return");
    assert_eq!(desk.focused(), Some(message_box()));
    desk.write("Fix it");
    desk.key(Key::Enter, shift());
    desk.write("now");
    assert_eq!(desk.draft().text, "Fix it\nnow");
    desk.key(Key::Enter, Mods::default());
    assert_eq!(desk.sent(), ["Fix it\nnow"]);
    assert!(desk.draft().is_empty());
    assert_eq!(desk.focused(), Some(message_box()));
    let typed = desk.fake.sent_to("t1");
    assert!(typed.is_empty(), "{typed:?}");
}

#[test]
fn a_click_in_the_messages_leaves_the_keyboard_in_the_box() {
    let mut desk = reading("click");
    let [x, y, _, h] = desk.text("All 48 tests pass");
    desk.click((x + 30.0, y + h / 2.0));
    assert_eq!(desk.focused(), Some(message_box()));
    let [x, y, ..] = desk.rect("chat-talk");
    desk.click((x + 8.0, y + 40.0));
    assert_eq!(desk.focused(), Some(message_box()));
    desk.write("Hi");
    assert_eq!(desk.draft().text, "Hi");
}

#[test]
fn the_mouse_selects_across_messages_and_the_copy_key_takes_it() {
    let mut desk = reading("select");
    let from = desk.text("Also make the chart readable");
    let to = desk.text("All 48 tests pass");
    desk.drag(
        (from[0] + 1.0, from[1] + from[3] / 2.0),
        (to[0] + to[2] - 1.0, to[1] + to[3] / 2.0),
    );
    let chosen = desk.board.text().map(|text| text.to_string());
    desk.board.set_text("older");
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    desk.key(Key::Text("c".into()), cmd);
    let copied = desk.board.text().expect("copied").to_string();
    assert_eq!(chosen.as_ref(), Some(&copied), "on selecting it too");
    for words in [
        "Convert them.",
        "2 commands",
        "Both are done. All 48 tests pass.",
    ] {
        let has = copied.contains(words);
        assert_eq!(has, words != "2 commands", "{words:?} in {copied:?}");
    }
    assert_eq!(desk.focused(), Some(message_box()));
}

#[test]
fn files_dropped_or_pasted_go_with_the_message_from_where_they_are() {
    let mut desk = reading("files");
    let data = desk.home.join("tide times.csv");
    std::fs::write(&data, "a,b").unwrap();
    let key = desk.session();
    let paths = vec![data.clone()];
    desk.rt
        .update(|s, tx| s.chat_dropped(Some("pn-1"), &key, &paths, tx));
    desk.frames(3);
    assert_eq!(desk.draft().files.len(), 1);
    desk.write("See this");
    desk.key(Key::Enter, Mods::default());
    let sent = desk.fake.core().feed_sent.clone();
    let text = sent[0]["x"].as_str().unwrap();
    assert_eq!(text, format!("'{}' See this", data.display()));
    assert!(desk.fake.core().puts.is_empty(), "nothing is copied");
    assert!(data.exists());
}

#[test]
fn paste_puts_text_in_the_box_and_files_and_pictures_beside_it() {
    let mut desk = reading("paste");
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    desk.board.set_text("two\nlines");
    desk.key(Key::Text("v".into()), ctrl);
    assert_eq!(desk.draft().text, "two\nlines");
    let chart = fixtures::chart(40, 30, [122, 162, 247]);
    let image = ClipboardImage::from_png(chart).unwrap();
    desk.board
        .set_content(ClipboardContent::default().with_image(image));
    desk.key(Key::Text("v".into()), ctrl);
    let files = ClipboardContent::default().with_files([PathBuf::from("/tmp/a.csv")]);
    desk.board.set_content(files);
    desk.key(Key::Text("v".into()), ctrl);
    let draft = desk.draft();
    assert_eq!(draft.text, "two\nlines", "no path is typed");
    assert_eq!(draft.files.len(), 2);
    assert!(draft.files[0].landed.is_none(), "a picture has to be sent");
    assert_eq!(draft.files[1].name, "a.csv");
    assert_eq!(desk.focused(), Some(message_box()));
}

#[test]
fn the_plus_opens_the_file_dialog() {
    let mut desk = reading("plus");
    desk.press("chat-attach");
    assert!(desk.rt.file_dialog_multiple());
    let picked = vec!["/tmp/a.csv".into(), "/tmp/b.csv".into()];
    desk.rt.resolve_file_dialog_files(Some(picked)).unwrap();
    desk.frames(3);
    let names = desk.draft().files.into_iter().map(|f| f.name);
    assert_eq!(names.collect::<Vec<_>>(), ["a.csv", "b.csv"]);
    assert_eq!(desk.focused(), Some(message_box()));
    desk.press("chat-attach");
    desk.rt.resolve_file_dialog_files(None).unwrap();
    desk.frames(3);
    assert_eq!(desk.draft().files.len(), 2);
}

#[test]
fn a_notch_of_the_wheel_scrolls_at_once_and_the_button_goes_back_down() {
    let mut desk = reading("wheel");
    desk.rt.set_viewport((1440.0, 500.0), 2.0);
    desk.rt.state.window_sized(1440.0, 500.0);
    desk.frames(4);
    assert!(desk.element("chat-newest").is_none());
    let before = desk.text("All 48 tests pass")[1];
    let [x, y, w, h] = desk.rect("chat-talk");
    desk.rt.pointer_move(x + w / 2.0, y + h / 2.0);
    desk.rt.wheel(x + w / 2.0, y + h / 2.0, 60.0);
    desk.frames(1);
    let after = desk.text("All 48 tests pass")[1];
    desk.frames(6);
    assert_eq!(desk.text("All 48 tests pass")[1], after, "no gliding");
    assert!(after > before + 30.0, "{before} {after}");
    desk.press("chat-newest");
    assert!((desk.text("All 48 tests pass")[1] - before).abs() < 1.0);
}

#[test]
fn a_right_click_opens_the_panes_menu() {
    let mut desk = reading("menu");
    let [x, y, ..] = desk.rect("chat-talk");
    desk.rt.secondary_down(x + 20.0, y + 60.0);
    desk.rt.secondary_up(x + 20.0, y + 60.0);
    desk.frames(3);
    let popup = desk.rt.state.model.mode().popup().is_some();
    assert!(popup);
    desk.key(Key::Escape, Mods::default());
    assert_eq!(desk.focused(), Some(message_box()));
}

#[test]
fn another_session_is_caught_up_on_the_disk_while_this_one_shows() {
    let chats = [fixtures::CHAT_SESSION, "other"];
    let mut desk = with("quiet", &chats, fixtures::chat_core());
    desk.says("new?n=5", json!({"a": null, "h": "21", "i": []}));
    let mut t = desk.fake.core().terminals["t2"].clone();
    let label = "1 other /tmp/pi-chat/other.sock".to_owned();
    t.labels.insert(model::chat::LABEL.into(), label);
    desk.fake.update(t.clone());
    desk.rt
        .update(|s, tx| s.act(model::Action::ShowTab("tb-sh".into()), tx));
    desk.frames(3);
    let old = json!({"d": "5.0", "k": "a", "x": "Old"});
    desk.says("new?n=5", json!({"a": null, "h": "5", "i": [old]}));
    desk.rt
        .update(|s, tx| s.act(model::Action::ShowTab("tb-pi".into()), tx));
    desk.frames(3);
    desk.says("new?h=5&wait=25", json!({}));
    t.turn += 1;
    t.status = Some(herdr_proto::Status {
        state: herdr_proto::StatusState::Idle,
        app: "pi".into(),
        ..Default::default()
    });
    desk.fake.update(t);
    desk.frames(3);
    let new = json!({"d": "7.0", "k": "a", "x": "New"});
    desk.says("new?h=5", json!({"a": "5.0", "h": "7", "i": [new]}));
    assert!(desk.element("chat-talk").is_some());
    desk.fake.lose_connection();
    desk.rt
        .update(|s, tx| s.act(model::Action::ShowTab("tb-sh".into()), tx));
    desk.frames(3);
    desk.text("New");
}

/// Two Pis side by side, each read as its chat.
fn side_by_side(name: &str) -> Desk {
    let split = fixtures::split(
        "tb-1",
        "row",
        vec![fixtures::pane("pn-1", "t1"), fixtures::pane("pn-2", "t2")],
    );
    let doc = json!({"spaces": [{"id": "sp-1", "name": "tides", "folder": "/tmp",
        "tabs": [fixtures::tab("tb-1", "", split)]}]});
    let pis = fixtures::chat_core();
    let first = pis.core().terminals["t1"].clone();
    let mut second = first.clone();
    second.address = "t2".into();
    let label = "1 other /tmp/pi-chat/other.sock".to_owned();
    second.labels.insert(model::chat::LABEL.into(), label);
    let fake = Fake::new(doc, vec![first, second]);
    fake.core().id = Some("core-tides".into());
    let mut desk = with(name, &[fixtures::CHAT_SESSION, "other"], fake);
    for have in ["21", "5"] {
        let words = format!("Words of {have}");
        let item = json!({"d": format!("{have}.0"), "k": "a", "x": words});
        desk.says("new?n=5", json!({"a": null, "h": have, "i": [item]}));
    }
    desk
}

#[test]
fn a_click_or_a_selection_in_another_pane_moves_the_keyboard_to_its_box() {
    let mut desk = side_by_side("panes");
    let other = || Some("chat-message-other".to_owned());
    assert_eq!(desk.focused(), Some(message_box()));
    let at = |[x, y, w, h]: [f32; 4], k: f32| (x + w * k, y + h / 2.0);
    let (one, two) = (desk.text("Words of 21"), desk.text("Words of 5"));
    desk.click(at(two, 0.01));
    assert_eq!(desk.focused(), other());
    desk.drag(at(one, 0.001), at(one, 0.05));
    assert_eq!(desk.focused(), Some(message_box()));
    desk.drag(at(two, 0.001), at(two, 0.05));
    assert_eq!(desk.focused(), other());
    desk.write("Hi");
    assert!(desk.draft().is_empty());
    let other = model::chat::Key {
        session: "other".into(),
        ..desk.session()
    };
    assert_eq!(desk.rt.state.model.draft(&other).text, "Hi");
}

#[test]
fn a_core_that_doesnt_answer_says_why_under_the_saved_messages() {
    let desk = reading("down");
    let folder = desk.home.join("chats");
    let saved = || {
        let all = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        all.filter(|f| f.path().join("conversation.json").exists())
            .count()
    };
    for _ in 0..500 {
        let view = std::fs::read_to_string(desk.home.join("view.json"));
        if saved() == 1 && view.is_ok_and(|v| v.contains("\"chat\"")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let mut rt = app().headless_runtime(WINDOW, Env::new(true, 2.0));
    let home = Some(Home::at(&desk.home));
    rt.state = State::new(Box::new(Offline), home, Keeper::default());
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
    let fake = fixtures::chat_core();
    rt.state.connect(Box::new(fake.clone()));
    fake.lose_connection();
    for _ in 0..4 {
        rt.state.settle();
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    let shown = texts.join("\n");
    assert!(shown.contains("All 48 tests pass"), "{shown}");
    assert!(shown.contains("herdr-core unavailable: "), "{shown}");
}

/// The session `t1` has open is open in `t2` too.
fn resumed(desk: &mut Desk) {
    let mut t = desk.fake.core().terminals["t2"].clone();
    let label = format!("1 {} /tmp/pi-chat/again.sock", fixtures::CHAT_SESSION);
    t.labels.insert(model::chat::LABEL.into(), label);
    desk.fake.update(t);
    desk.frames(4);
}

fn right_click(desk: &mut Desk, [x, y, ..]: [f32; 4]) {
    desk.rt.secondary_down(x + 20.0, y + 20.0);
    desk.rt.secondary_up(x + 20.0, y + 20.0);
    desk.frames(3);
}

#[test]
fn a_session_open_in_two_tabs_stays_in_the_one_he_opens() {
    let mut desk = reading("two-tabs");
    resumed(&mut desk);
    desk.rt
        .update(|s, tx| s.act(model::Action::ShowTab("tb-sh".into()), tx));
    desk.frames(6);
    let pane = |desk: &Desk| desk.rt.state.model.focused_pane();
    assert_eq!(pane(&desk).as_deref(), Some("pn-2"));
    assert_eq!(desk.focused(), Some(message_box()));
    let [x, y, ..] = desk.rect("chat-talk");
    desk.click((x + 20.0, y + 60.0));
    assert_eq!(pane(&desk).as_deref(), Some("pn-2"));
    let at = desk.rect("chat-talk");
    right_click(&mut desk, at);
    assert!(desk.rt.state.model.mode().popup().is_some());
    assert_eq!(pane(&desk).as_deref(), Some("pn-2"));
}

#[test]
fn a_session_open_in_two_panes_has_its_message_box_in_the_one_in_use() {
    let mut desk = side_by_side("two-panes");
    resumed(&mut desk);
    let pane = |desk: &Desk| desk.rt.state.model.focused_pane();
    let middle = desk.rect("slot-pn-2")[0];
    assert_eq!(desk.focused(), Some(message_box()));
    assert!(desk.rect(&message_box())[0] < middle);

    desk.press("chat-message-elsewhere");
    assert_eq!(pane(&desk).as_deref(), Some("pn-2"));
    assert_eq!(desk.focused(), Some(message_box()));
    assert!(desk.rect(&message_box())[0] > middle);
    desk.write("Hi");
    assert_eq!(desk.draft().text, "Hi");
    assert!(desk.text("Hi")[0] < middle, "the other shows it too");

    let [x, y, ..] = desk.rect("slot-pn-1");
    desk.click((x + 20.0, y + 60.0));
    assert_eq!(pane(&desk).as_deref(), Some("pn-1"));
    assert!(desk.rect(&message_box())[0] < middle);
    let other = desk.rect("slot-pn-2");
    right_click(&mut desk, other);
    assert!(desk.rt.state.model.mode().popup().is_some());
    desk.key(Key::Escape, Mods::default());
    assert_eq!(desk.focused(), Some(message_box()));
    desk.key(Key::Enter, Mods::default());
    assert_eq!(desk.sent(), ["Hi"]);
}
