use std::path::PathBuf;

use base64::Engine;
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::home::Home;
use herdr_frontend::link::{Fake, Offline};
use herdr_frontend::mobile::view::KEYBAR;
use herdr_frontend::mobile::{
    AppKey, Device, Machines, Mobile, Press, Request, Round, Side, Strip,
};
use herdr_frontend::window::Keeper;
use herdr_frontend::{State, app};
use model::{Mode, Popup, PopupState};
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, PhysicalKeyCode, Runtime, TouchPhase};

const PHONE: (f32, f32) = (402.0, 874.0);
const PHONE_SAFE: [f32; 4] = [62.0, 0.0, 34.0, 0.0];
const PAD: (f32, f32) = (1133.0, 744.0);
const PAD_SAFE: [f32; 4] = [24.0, 0.0, 20.0, 0.0];
const PAD_PORTRAIT: (f32, f32) = (744.0, 1133.0);

const CONTEXT: &str = "Worker 047 found that **#21** needs a rebase.\n\n- CI is green";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("horde-iosq-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn runtime(name: &str, size: (f32, f32), safe: [f32; 4]) -> (Runtime<State>, Fake) {
    let device = if size.0.min(size.1) < 700.0 {
        Device::Phone
    } else {
        Device::Pad
    };
    let fake = fixtures::agents_core();
    let long: Vec<String> = (1..=60)
        .map(|i| format!("Paragraph {i} of the context."))
        .collect();
    fixtures::question_contexts(
        &fake,
        &[("o1", "q1", CONTEXT), ("o1", "q2", &long.join("\n\n"))],
    );
    let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
    rt.state = State::new(
        Box::new(Offline),
        Some(Home::at(scratch(name).join("home"))),
        Keeper::default(),
    );
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
    let mut machines = Machines::default();
    machines.add("MacBook", "eli@macbook.local").unwrap();
    machines.last = Some("MacBook".into());
    rt.state
        .set_mobile(Mobile::new(device, machines, AppKey::default()));
    rt.state.window_sized(size.0, size.1);
    rt.set_safe_area(safe);
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 3);
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    (rt, fake)
}

fn ask(rt: &mut Runtime<State>, fake: &Fake, questions: &[(&str, &str)]) {
    let t12 = fake.core().terminals["t12"].clone();
    fake.update(fixtures::asking(&t12, questions));
    rt.state.settle();
    frames(rt, 2);
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.state.settle();
}

fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.05);
    frames(rt, 2);
}

fn send(rt: &mut Runtime<State>, presses: Vec<Press>) {
    for press in presses {
        match (&press.event.key, press.base) {
            (Key::Enter, _) => rt.key_with(press.event, PhysicalKeyCode::Enter, press.base),
            _ => rt.key(press.event),
        }
        frames(rt, 1);
    }
}

fn tap_bar_key(rt: &mut Runtime<State>, key: &str) {
    rt.state.take_mobile_requests();
    tap(rt, key);
    let presses = rt
        .state
        .take_mobile_requests()
        .into_iter()
        .flat_map(|r| match r {
            Request::Keys(presses) => presses,
            _ => Vec::new(),
        })
        .collect();
    send(rt, presses);
}

fn soft_type(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        let key = match c {
            '\n' => Key::Enter,
            c => Key::Text(c.to_string()),
        };
        let presses = rt.state.mobile_typed(KeyEvent {
            key,
            mods: Mods::default(),
        });
        send(rt, presses);
    }
}

fn label(rt: &Runtime<State>, key: &str) -> String {
    element(rt, key)
        .and_then(|e| e.label)
        .unwrap_or_else(|| panic!("no {key}"))
}

fn showing(rt: &Runtime<State>) -> bool {
    matches!(rt.state.model.mode(), Mode::Popup(PopupState::List(l)) if l.popup == Popup::Questions)
}

fn shown(rt: &Runtime<State>) -> Option<String> {
    rt.state.model.questions().shown().map(|a| a.key.id.clone())
}

fn answers(fake: &Fake) -> Vec<(String, String)> {
    fake.core()
        .calls
        .iter()
        .filter_map(|c| match c {
            model::Request::Exec(e) if e.argv[..2] == ["pi-questions", "answer"] => {
                let input = e.input.as_ref().map(|b| {
                    let bytes = base64::engine::general_purpose::STANDARD.decode(b).unwrap();
                    String::from_utf8(bytes).unwrap()
                });
                Some((e.argv[3].clone(), input.unwrap_or_default()))
            }
            _ => None,
        })
        .collect()
}

fn spans(rt: &Runtime<State>, size: (f32, f32), [top, right, _, left]: [f32; 4], below: f32) {
    let r = element(rt, "questions-popup")
        .expect("the questions popup")
        .rect;
    let want = [left, top, size.0 - left - right, size.1 - top - below];
    for (got, want) in r.iter().zip(want) {
        assert!(
            (got - want).abs() < 0.5,
            "spans the screen inside the safe area, above {below}: {r:?}, want {want:?}"
        );
    }
}

#[test]
fn on_iphone_and_ipad_the_chip_opens_the_popup_across_the_screen_above_the_keyboard_and_key_bar() {
    for (name, size, safe) in [
        ("chip-phone", PHONE, PHONE_SAFE),
        ("chip-pad", PAD, PAD_SAFE),
        ("chip-pad-portrait", PAD_PORTRAIT, PAD_SAFE),
    ] {
        let (mut rt, _) = runtime(name, size, safe);
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        frames(&mut rt, 3);
        let focused = rt.state.model.focused_pane();
        tap(&mut rt, "ag-t12/body/line2/questions");
        assert!(showing(&rt), "{name}");
        assert_eq!(shown(&rt).as_deref(), Some("q1"), "{name}: the oldest");
        assert_eq!(rt.state.model.focused_pane(), focused, "{name}");
        assert_eq!(rt.state.model.peeked(), None, "{name}: no peek");
        assert!(
            rt.state.wants_soft_keyboard(rt.presented_focus_key()),
            "{name}: the answer field brings up the keyboard"
        );
        rt.set_keyboard_inset(320.0);
        frames(&mut rt, 2);
        spans(&rt, size, safe, 320.0 + KEYBAR);
        assert!(
            rt.find("keybar-esc").is_some(),
            "{name}: the key bar stays under it"
        );
        rt.set_keyboard_inset(0.0);
        frames(&mut rt, 2);
        spans(&rt, size, safe, safe[2] + KEYBAR);
    }
}

#[test]
fn in_the_drawer_the_questions_row_opens_the_popup_on_the_oldest_and_goes_with_the_last_answer() {
    let (mut rt, fake) = runtime("row-phone", PHONE, PHONE_SAFE);
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 3);
    rt.state.toasts.shown.clear();
    frames(&mut rt, 1);
    let focused = rt.state.model.focused_pane();
    tap(&mut rt, "waiting-questions");
    assert!(showing(&rt));
    assert_eq!(shown(&rt).as_deref(), Some("q1"), "the oldest");
    assert_eq!(rt.state.model.focused_pane(), focused);
    for answer in ["yes\n", "no\n"] {
        assert!(element(&rt, "waiting-questions").is_some());
        soft_type(&mut rt, answer);
    }
    assert_eq!(
        answers(&fake),
        [("q1".into(), "yes".into()), ("q2".into(), "no".into())]
    );
    assert!(!showing(&rt));
    assert!(element(&rt, "waiting-questions").is_none());
}

#[test]
fn on_iphone_the_on_screen_keyboard_and_key_bar_answer_as_the_desktops_keys_do() {
    let (mut rt, fake) = runtime("answer-phone", PHONE, PHONE_SAFE);
    let id = rt
        .state
        .toasts
        .shown
        .iter()
        .find(|t| t.toast.body == "Drop the job?")
        .expect("a toast for q2")
        .id;
    let focused = rt.state.model.focused_pane();
    tap(&mut rt, &format!("toast-{id}"));
    assert!(showing(&rt));
    assert_eq!(shown(&rt).as_deref(), Some("q2"), "the toast's question");
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    tap_bar_key(&mut rt, "keybar-ctrl");
    soft_type(&mut rt, "k");
    assert_eq!(shown(&rt).as_deref(), Some("q1"), "ctrl-k from the key bar");
    soft_type(&mut rt, "yes");
    tap_bar_key(&mut rt, "keybar-shift");
    soft_type(&mut rt, "\n");
    soft_type(&mut rt, "rebase first");
    assert!(showing(&rt), "shift-return is a new line");
    assert_eq!(rt.state.answer.text, "yes\nrebase first");
    soft_type(&mut rt, "\n");
    assert_eq!(
        answers(&fake),
        [("q1".into(), "yes\nrebase first".into())],
        "return sends"
    );
    assert_eq!(shown(&rt).as_deref(), Some("q2"), "the next oldest");

    soft_type(&mut rt, "not yet");
    tap_bar_key(&mut rt, "keybar-esc");
    assert!(!showing(&rt), "the key bar's esc closes it");
    tap(&mut rt, "ag-t12/body/line2/questions");
    assert_eq!(rt.state.answer.text, "not yet", "the draft is kept");
    assert_eq!(rt.state.model.focused_pane(), focused);
    assert_eq!(rt.state.model.peeked(), None);
}

#[test]
fn on_ipad_a_hardware_keyboards_ctrl_g_a_opens_it_on_the_oldest_across_the_screen() {
    let (mut rt, fake) = runtime("hardware-pad", PAD, PAD_SAFE);
    rt.state.mobile_hardware_keyboard(true);
    frames(&mut rt, 2);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let key = |rt: &mut Runtime<State>, key: Key, mods: Mods| {
        rt.key(KeyEvent { key, mods });
        frames(rt, 2);
    };
    key(&mut rt, Key::Text("g".into()), ctrl);
    key(&mut rt, Key::Text("a".into()), Mods::default());
    assert!(showing(&rt));
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert!(rt.find("keybar-esc").is_none(), "no key bar");
    spans(&rt, PAD, PAD_SAFE, PAD_SAFE[2]);
    let focused = rt.state.model.focused_pane();
    let strip = (PAD.0 / 2.0, PAD.1 - PAD_SAFE[2] / 2.0);
    rt.touch(4, TouchPhase::Started, strip.0, strip.1, 0.0);
    rt.touch(4, TouchPhase::Ended, strip.0, strip.1, 0.05);
    frames(&mut rt, 2);
    assert_eq!(
        rt.state.model.focused_pane(),
        focused,
        "a tap under the popup, in the bottom inset, never reaches a pane"
    );
    assert!(
        !showing(&rt),
        "it lands on the scrim, a tap outside the popup, which closes it"
    );
    key(&mut rt, Key::Text("g".into()), ctrl);
    key(&mut rt, Key::Text("a".into()), Mods::default());
    assert!(showing(&rt));
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    key(&mut rt, Key::Text("j".into()), ctrl);
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    for c in "no".chars() {
        key(&mut rt, Key::Text(c.to_string()), Mods::default());
    }
    rt.key_with(
        KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        },
        PhysicalKeyCode::Enter,
        None,
    );
    frames(&mut rt, 2);
    assert_eq!(answers(&fake), [("q2".into(), "no".into())]);
}

#[test]
fn on_iphone_a_finger_scrolls_the_context() {
    let (mut rt, _) = runtime("scroll-phone", PHONE, PHONE_SAFE);
    rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
    frames(&mut rt, 2);
    rt.update(|s, tx| s.act(model::Action::Popup(model::PopupAction::Down), tx));
    frames(&mut rt, 10);
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    let top = |rt: &Runtime<State>| element(rt, "context").expect("the context").rect[1];
    let start = top(&rt);
    let (x, y) = rt.find("question-context").expect("the context's box");
    rt.touch(3, TouchPhase::Started, x, y + 40.0, 0.0);
    for i in 1..=8 {
        rt.touch(
            3,
            TouchPhase::Moved,
            x,
            y + 40.0 - 15.0 * i as f32,
            0.02 * f64::from(i),
        );
        frames(&mut rt, 1);
    }
    rt.touch(3, TouchPhase::Ended, x, y - 80.0, 0.3);
    frames(&mut rt, 30);
    assert!(top(&rt) < start - 60.0, "{} from {start}", top(&rt));
    assert!(showing(&rt), "a drag isn't a tap on the scrim");
}

#[test]
fn on_ipad_the_key_bars_paste_fills_the_answer_and_its_share_leaves_while_the_popup_is_up() {
    let (mut rt, fake) = runtime("paste-pad", PAD, PAD_SAFE);
    assert!(
        rt.find("keybar-share").is_some(),
        "share sends to the terminal"
    );
    tap(&mut rt, "ag-t12/body/line2/questions");
    assert!(showing(&rt));
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    assert!(
        rt.find("keybar-share").is_none(),
        "no terminal to send a file to behind the popup"
    );
    soft_type(&mut rt, "yes, ");
    rt.state.take_mobile_requests();
    tap(&mut rt, "keybar-paste");
    assert_eq!(
        rt.state.take_mobile_requests(),
        [Request::PasteField],
        "the paste goes to the answer, never the terminal behind"
    );
    rt.paste("rebase first");
    frames(&mut rt, 2);
    assert_eq!(rt.state.answer.text, "yes, rebase first");
    assert_eq!(rt.presented_focus_key(), Some("popup-filter"));

    let pane = rt.state.model.focused_pane().expect("a focused pane");
    let address = rt
        .state
        .model
        .world()
        .address_of(&pane)
        .expect("its terminal")
        .to_owned();
    let sent = fake.sent_to(&address).len();
    tap(&mut rt, "qr--o1-q2");
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    assert_eq!(
        rt.presented_focus_key(),
        Some("popup-filter"),
        "the answer keeps the focus through a tap on a row"
    );
    rt.state.take_mobile_requests();
    tap(&mut rt, "keybar-paste");
    assert_eq!(
        rt.state.take_mobile_requests(),
        [Request::PasteField],
        "the paste goes to the next question's answer"
    );
    rt.paste("drop it");
    frames(&mut rt, 2);
    assert_eq!(rt.state.answer.text, "drop it");
    assert_eq!(
        fake.sent_to(&address).len(),
        sent,
        "the terminal behind the popup hears no paste"
    );
    tap(&mut rt, "popup-filter");

    assert_eq!(label(&rt, "keybar-keyboard"), "hide keyboard");
    tap(&mut rt, "keybar-keyboard");
    assert!(
        !rt.state.wants_soft_keyboard(rt.presented_focus_key()),
        "the key bar's keyboard button puts the keyboard away"
    );
    assert_eq!(
        rt.presented_focus_key(),
        Some("popup-filter"),
        "the answer keeps its focus"
    );
    rt.set_keyboard_inset(0.0);
    frames(&mut rt, 2);
    assert_eq!(label(&rt, "keybar-keyboard"), "show keyboard");
    tap(&mut rt, "keybar-keyboard");
    assert!(
        rt.state.wants_soft_keyboard(rt.presented_focus_key()),
        "and brings it back"
    );
}

#[test]
fn on_ipad_the_key_bars_keyboard_button_puts_the_keyboard_away_from_a_find_field() {
    let (mut rt, _) = runtime("find-pad", PAD, PAD_SAFE);
    let pane = rt.state.model.focused_pane().expect("a focused pane");
    let key = format!("pane-{}", pane.replace('/', ":"));
    tap(&mut rt, &key);
    rt.key(KeyEvent {
        key: Key::Command('f'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let field = rt.presented_focus_key().map(str::to_owned);
    assert!(
        field.as_deref().is_some_and(|f| f.starts_with("find-")),
        "{field:?}"
    );
    rt.state.take_mobile_requests();
    tap(&mut rt, "keybar-paste");
    assert_eq!(rt.state.take_mobile_requests(), [Request::PasteField]);
    tap(&mut rt, "keybar-keyboard");
    assert!(!rt.state.wants_soft_keyboard(rt.presented_focus_key()));
}

#[test]
fn a_paste_into_a_withdrawn_questions_answer_never_reaches_the_terminal_behind() {
    let (mut rt, fake) = runtime("withdrawn-paste-pad", PAD, PAD_SAFE);
    fixtures::exec_answers(
        &fake,
        &["pi-questions", "get", "o1", "q1"],
        0,
        r#"{"id":"q1","state":"withdrawn","reason":"Settled."}"#,
    );
    tap(&mut rt, "ag-t12/body/line2/questions");
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    ask(&mut rt, &fake, &[("q2", "Drop the job?")]);
    assert!(element(&rt, "withdrawn").is_some(), "withdrawn on screen");
    assert_eq!(rt.presented_focus_key(), Some("popup-filter"));
    let pane = rt.state.model.focused_pane().expect("a focused pane");
    let address = rt
        .state
        .model
        .world()
        .address_of(&pane)
        .expect("its terminal")
        .to_owned();
    let sent = fake.sent_to(&address).len();
    rt.paste("late answer");
    frames(&mut rt, 2);
    assert_eq!(rt.state.answer.text, "", "the answer is read-only");
    assert_eq!(
        fake.sent_to(&address).len(),
        sent,
        "the terminal behind the popup hears no paste"
    );
}

#[test]
fn on_ipad_a_withdrawn_questions_line_selects_with_a_long_press_and_copy_mode() {
    let (mut rt, fake) = runtime("withdrawn-select-pad", PAD, PAD_SAFE);
    rt.state.mobile_hardware_keyboard(true);
    fixtures::exec_answers(
        &fake,
        &["pi-questions", "get", "o1", "q1"],
        0,
        r#"{"id":"q1","state":"withdrawn","reason":"Settled."}"#,
    );
    tap(&mut rt, "ag-t12/body/line2/questions");
    ask(&mut rt, &fake, &[("q2", "Drop the job?")]);
    assert!(element(&rt, "withdrawn").is_some(), "withdrawn on screen");
    frames(&mut rt, 10);

    let (cell, line) = rt.state.face(2.0).cell_pt();
    let q = element(&rt, "withdrawn-question")
        .expect("the question")
        .rect;
    long_press(&mut rt, (q[0] + 18.0 + 2.5 * cell, q[1] + 8.0 + line / 2.0));
    assert!(rt.find("mobile-edit-menu").is_some(), "the edit menu");
    rt.state.take_mobile_requests();
    tap(&mut rt, "mobile-edit-copy");
    assert_eq!(copied(&mut rt), ["Merge"], "the word under the finger");

    long_press(&mut rt, (q[0] + 18.0 + 2.5 * cell, q[1] + 8.0 + line / 2.0));
    tap(&mut rt, "mobile-edit-all");
    rt.state.take_mobile_requests();
    tap(&mut rt, "mobile-edit-copy");
    assert_eq!(
        copied(&mut rt),
        ["Worker 047 found that #21 needs a rebase.\n\nCI is green\n\nMerge #21?"],
        "Select All takes the context and the question"
    );

    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for (key, mods) in [
        ("g", ctrl),
        ("[", Mods::default()),
        (
            "V",
            Mods {
                shift: true,
                ..Mods::default()
            },
        ),
        ("y", Mods::default()),
    ] {
        rt.key(KeyEvent {
            key: Key::Text(key.into()),
            mods,
        });
        frames(&mut rt, 2);
    }
    assert_eq!(copied(&mut rt), ["Merge #21?"], "copy mode yanks it");
    assert!(answers(&fake).is_empty());
}

const FIVE: [(&str, &str); 5] = [
    ("q1", "Merge #21?"),
    ("q2", "Drop the job?"),
    ("q3", "Rebase #22?"),
    ("q4", "Close #23?"),
    ("q5", "Ship it?"),
];

fn host_tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.state.mobile_finger(true);
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.state.mobile_tapped();
    rt.touch(9, TouchPhase::Ended, x, y, 0.05);
    frames(rt, 2);
}

fn keyboard_put_away(rt: &mut Runtime<State>) {
    let focused = rt.presented_focus_key().map(str::to_owned);
    rt.state.mobile_keyboard_dismissed(focused.as_deref());
    rt.set_keyboard_inset(0.0);
    frames(rt, 2);
}

fn away_and_back(rt: &mut Runtime<State>) {
    rt.update(|s, tx| State::on_focus(s, false, tx));
    rt.window_focus(false);
    keyboard_put_away(rt);
    rt.state.pause();
    frames(rt, 2);
    rt.state.resume();
    rt.update(|s, tx| State::on_focus(s, true, tx));
    rt.window_focus(true);
    frames(rt, 2);
}

fn hard_type(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent {
            key: Key::Text(c.to_string()),
            mods: Mods::default(),
        });
        frames(rt, 1);
    }
}

fn lands(rt: &mut Runtime<State>, soft: bool, what: &str) {
    if soft {
        assert!(
            rt.state.wants_soft_keyboard(rt.presented_focus_key()),
            "{what}: the on-screen keyboard is up"
        );
    }
    let before = rt.state.answer.text.clone();
    let typed = format!("{}", before.len() % 10);
    match soft {
        true => soft_type(rt, &typed),
        false => hard_type(rt, &typed),
    }
    assert_eq!(
        rt.state.answer.text,
        format!("{before}{typed}"),
        "{what}: typing lands in the answer"
    );
    assert_eq!(
        rt.presented_focus_key(),
        Some("popup-filter"),
        "{what}: the answer keeps the focus"
    );
}

#[test]
fn on_iphone_and_ipad_five_questions_list_two_rows_that_scroll_above_the_context_and_answer() {
    for (name, size, safe, keyboard) in [
        ("two-phone", PHONE, PHONE_SAFE, 336.0),
        ("two-pad", PAD, PAD_SAFE, 0.0),
        ("two-pad-portrait", PAD_PORTRAIT, PAD_SAFE, 320.0),
    ] {
        let (mut rt, fake) = runtime(name, size, safe);
        ask(&mut rt, &fake, &FIVE);
        rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
        rt.set_keyboard_inset(keyboard);
        frames(&mut rt, 3);
        let list = element(&rt, "question-rows").expect("the list").rect;
        let row = element(&rt, "qr--o1-q1").expect("a row").rect;
        let group = element(&rt, "qg-t12").expect("the group's header").rect;
        assert!(
            list[3] <= group[3] + 2.0 * row[3] + 0.5,
            "{name}: no taller than its header and two rows: {list:?}, a row {row:?}"
        );
        let inside = |key: &str, rt: &Runtime<State>| {
            let r = element(rt, key).unwrap().rect;
            r[1] >= list[1] - 0.5 && r[1] + r[3] <= list[1] + list[3] + 0.5
        };
        assert!(
            inside("qr--o1-q1", &rt) && inside("qr--o1-q2", &rt),
            "{name}: two show"
        );
        assert!(
            !inside("qr--o1-q3", &rt),
            "{name}: the third is below the fold"
        );
        let popup = element(&rt, "questions-popup").unwrap().rect;
        for key in ["question-context", "answer"] {
            let r = element(&rt, key).unwrap().rect;
            assert!(
                r[1] >= list[1] + list[3] - 0.5 && r[1] + r[3] <= popup[1] + popup[3] + 0.5,
                "{name}: {key} shows below the list: {r:?} in {popup:?}"
            );
        }
        let context = element(&rt, "question-context").unwrap().rect;
        assert!(context[3] > 0.0, "{name}: the context has room");

        let (x, y) = rt.find("qr--o1-q2").unwrap();
        rt.touch(5, TouchPhase::Started, x, y, 0.0);
        let past_the_end = 6.0 * row[3];
        for i in 1..=12 {
            rt.touch(
                5,
                TouchPhase::Moved,
                x,
                y - past_the_end * i as f32 / 12.0,
                0.02 * f64::from(i),
            );
            frames(&mut rt, 1);
        }
        rt.touch(5, TouchPhase::Ended, x, y - past_the_end, 0.3);
        frames(&mut rt, 60);
        assert!(
            element(&rt, "qr--o1-q1").unwrap().rect[1] < row[1] - row[3],
            "{name}: a finger scrolls the list"
        );
        assert!(inside("qr--o1-q5", &rt), "{name}: to the last question");
        assert_eq!(
            shown(&rt).as_deref(),
            Some("q1"),
            "{name}: a drag isn't a tap"
        );
    }
}

#[test]
fn on_iphone_typing_always_lands_in_the_answer() {
    let (mut rt, fake) = runtime("focus-phone", PHONE, PHONE_SAFE);
    ask(&mut rt, &fake, &FIVE);
    let toasts = std::mem::take(&mut rt.state.toasts.shown);
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 3);
    host_tap(&mut rt, "ag-t12/body/line2/questions");
    rt.state.toasts.shown = toasts;
    rt.set_keyboard_inset(336.0);
    frames(&mut rt, 2);
    lands(&mut rt, true, "on open");

    host_tap(&mut rt, "qr--o1-q2");
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    lands(&mut rt, true, "after a tap on another question");

    tap_bar_key(&mut rt, "keybar-ctrl");
    soft_type(&mut rt, "j");
    assert_eq!(shown(&rt).as_deref(), Some("q3"));
    lands(&mut rt, true, "after ctrl-j");
    tap_bar_key(&mut rt, "keybar-ctrl");
    soft_type(&mut rt, "k");
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    lands(&mut rt, true, "after ctrl-k");

    for key in ["question-context", "questions-title"] {
        host_tap(&mut rt, key);
        assert!(showing(&rt), "{key}");
        lands(&mut rt, true, &format!("after a tap on {key}"));
    }

    let id = rt
        .state
        .toasts
        .shown
        .iter()
        .find(|t| t.toast.body == "Ship it?")
        .expect("a toast for q5 over the popup")
        .id;
    host_tap(&mut rt, &format!("toast-{id}"));
    assert_eq!(shown(&rt).as_deref(), Some("q5"));
    lands(&mut rt, true, "after a tap on a question's toast");

    soft_type(&mut rt, "\n");
    assert_eq!(answers(&fake).len(), 1, "sent");
    assert_eq!(shown(&rt).as_deref(), Some("q1"), "the next one");
    lands(&mut rt, true, "after an answer is sent");

    away_and_back(&mut rt);
    lands(&mut rt, true, "back in the foreground");

    keyboard_put_away(&mut rt);
    assert!(!rt.state.wants_soft_keyboard(rt.presented_focus_key()));
    tap(&mut rt, "keybar-keyboard");
    lands(&mut rt, true, "the key bar brings the keyboard back");

    keyboard_put_away(&mut rt);
    host_tap(&mut rt, "question-context");
    lands(&mut rt, true, "a tap in the popup brings the keyboard back");
}

#[test]
fn on_ipad_typing_always_lands_in_the_answer_from_a_hardware_keyboard() {
    let (mut rt, fake) = runtime("focus-pad", PAD, PAD_SAFE);
    ask(&mut rt, &fake, &FIVE);
    rt.state.mobile_hardware_keyboard(true);
    frames(&mut rt, 2);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let chord = |rt: &mut Runtime<State>, c: &str, mods: Mods| {
        rt.key(KeyEvent {
            key: Key::Text(c.into()),
            mods,
        });
        frames(rt, 2);
    };
    chord(&mut rt, "g", ctrl);
    chord(&mut rt, "a", Mods::default());
    assert!(showing(&rt));
    lands(&mut rt, false, "on open");

    host_tap(&mut rt, "qr--o1-q2");
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    lands(&mut rt, false, "after a tap on another question");
    chord(&mut rt, "j", ctrl);
    assert_eq!(shown(&rt).as_deref(), Some("q3"));
    lands(&mut rt, false, "after ctrl-j");
    chord(&mut rt, "k", ctrl);
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    lands(&mut rt, false, "after ctrl-k");
    host_tap(&mut rt, "question-context");
    lands(&mut rt, false, "after a tap on the context");

    rt.key_with(
        KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        },
        PhysicalKeyCode::Enter,
        None,
    );
    frames(&mut rt, 2);
    assert_eq!(answers(&fake).len(), 1, "sent");
    lands(&mut rt, false, "after an answer is sent");

    rt.update(|s, tx| State::on_focus(s, false, tx));
    rt.window_focus(false);
    rt.state.pause();
    frames(&mut rt, 2);
    rt.state.resume();
    rt.update(|s, tx| State::on_focus(s, true, tx));
    rt.window_focus(true);
    frames(&mut rt, 2);
    lands(&mut rt, false, "back in the foreground");

    rt.state.mobile_hardware_keyboard(false);
    frames(&mut rt, 2);
    lands(
        &mut rt,
        true,
        "the on-screen keyboard once the hardware one goes",
    );
    keyboard_put_away(&mut rt);
    rt.state.mobile_hardware_keyboard(true);
    frames(&mut rt, 2);
    lands(&mut rt, false, "the hardware keyboard back");
}

#[test]
fn on_iphone_a_key_that_arrives_while_the_answer_lost_focus_lands_in_it() {
    let (mut rt, _) = runtime("lost-phone", PHONE, PHONE_SAFE);
    rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
    rt.set_keyboard_inset(336.0);
    frames(&mut rt, 3);
    rt.update(|_, tx| tx.blur());
    frames(&mut rt, 1);
    assert_eq!(rt.presented_focus_key(), None);
    soft_type(&mut rt, "ok");
    assert_eq!(rt.state.answer.text, "ok", "no key is dropped");
    assert_eq!(rt.presented_focus_key(), Some("popup-filter"));
    rt.update(|_, tx| tx.focus("qr--o1-q2", false));
    frames(&mut rt, 1);
    soft_type(&mut rt, "!");
    assert_eq!(rt.state.answer.text, "ok!", "nor one that a row had");
    assert_eq!(rt.presented_focus_key(), Some("popup-filter"));
}

#[test]
fn on_iphone_and_ipad_two_questions_from_two_sessions_show_whole_under_both_headers() {
    for (name, size, safe) in [
        ("two-sessions-phone", PHONE, PHONE_SAFE),
        ("two-sessions-pad", PAD, PAD_SAFE),
    ] {
        let (mut rt, fake) = runtime(name, size, safe);
        ask(&mut rt, &fake, &FIVE);
        let asked_ms = herdr_frontend::state::wall_ms() - 30 * 60_000;
        fake.update(fixtures::pi(
            "t14",
            herdr_proto::StatusState::Idle,
            "π - font weights - dotfiles",
            serde_json::json!({"questions": [
                {"id": "q1", "question": "Ship 500 or 600?", "asked_ms": asked_ms, "store": "session-s14"},
            ]}),
        ));
        rt.state.settle();
        rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
        frames(&mut rt, 3);
        let list = element(&rt, "question-rows").expect("the list").rect;
        let rect = |rt: &Runtime<State>, key: &str| element(rt, key).expect(key).rect;
        let inside = |r: [f32; 4]| r[1] >= list[1] - 0.5 && r[1] + r[3] <= list[1] + list[3] + 0.5;
        for key in ["qg-t14", "qr--session-s14-q1", "qg-t12", "qr--o1-q1"] {
            assert!(
                inside(rect(&rt, key)),
                "{name}: {key} shows whole in {list:?}"
            );
        }
        let second = rect(&rt, "qr--o1-q1");
        assert!(
            (list[1] + list[3] - (second[1] + second[3])).abs() < 0.5,
            "{name}: the list ends with the second question: {list:?}, {second:?}"
        );
        assert!(
            rect(&rt, "qr--o1-q2")[1] >= list[1] + list[3] - 0.5,
            "{name}: the third is below the fold"
        );
    }
}

fn long_press(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for _ in 0..50 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.touch(1, TouchPhase::Ended, x, y, 0.9);
    frames(rt, 3);
}

fn copied(rt: &mut Runtime<State>) -> Vec<String> {
    rt.state
        .take_mobile_requests()
        .into_iter()
        .filter_map(|r| match r {
            Request::Copy(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn first_paragraph(rt: &Runtime<State>) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| {
            e.path.contains("/context/")
                && e.text.as_deref().is_some_and(|t| t.starts_with("Worker"))
        })
        .expect("the context's first paragraph")
        .rect
}

#[test]
fn on_iphone_and_ipad_a_long_press_selects_with_handles_and_copy_takes_the_context() {
    for (name, size, safe) in [
        ("select-phone", PHONE, PHONE_SAFE),
        ("select-pad", PAD, PAD_SAFE),
    ] {
        let (mut rt, fake) = runtime(name, size, safe);
        rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
        frames(&mut rt, 2);
        soft_type(&mut rt, "draft");
        frames(&mut rt, 10);
        let (cell, line) = rt.state.face(2.0).cell_pt();
        let first = first_paragraph(&rt);
        let at = (first[0] + 2.5 * cell, first[1] + line / 2.0);
        long_press(&mut rt, at);
        assert!(
            rt.find("mobile-edit-menu").is_some(),
            "{name}: the edit menu"
        );
        assert!(
            rt.find("mobile-handle-start").is_some() && rt.find("mobile-handle-end").is_some(),
            "{name}: the handles"
        );
        rt.state.take_mobile_requests();
        tap(&mut rt, "mobile-edit-copy");
        assert_eq!(
            copied(&mut rt),
            ["Worker"],
            "{name}: the word under the finger"
        );
        assert!(
            rt.find("mobile-edit-menu").is_none(),
            "{name}: copying puts it away"
        );

        long_press(&mut rt, at);
        let end = rt.find("mobile-handle-end").expect("the end handle");
        let (x0, y0) = end;
        rt.touch(2, TouchPhase::Started, x0, y0, 1.0);
        for i in 1..=10 {
            rt.touch(
                2,
                TouchPhase::Moved,
                x0 + i as f32 * 0.4 * cell,
                y0,
                1.0 + f64::from(i) * 0.02,
            );
            frames(&mut rt, 1);
        }
        rt.touch(2, TouchPhase::Ended, x0 + 4.0 * cell, y0, 1.3);
        frames(&mut rt, 2);
        rt.state.take_mobile_requests();
        tap(&mut rt, "mobile-edit-copy");
        assert_eq!(
            copied(&mut rt),
            ["Worker 047"],
            "{name}: dragged on to the next word"
        );

        long_press(&mut rt, at);
        tap(&mut rt, "mobile-edit-all");
        rt.state.take_mobile_requests();
        tap(&mut rt, "mobile-edit-copy");
        assert_eq!(
            copied(&mut rt),
            ["Worker 047 found that #21 needs a rebase.\n\nCI is green"],
            "{name}: Select All takes the context"
        );
        assert!(showing(&rt), "{name}");
        assert!(answers(&fake).is_empty(), "{name}: nothing sent");
        assert_eq!(rt.state.answer.text, "draft", "{name}: the draft stays");
    }
}

#[test]
fn on_iphone_and_ipad_the_edit_menu_has_a_spaces_room_at_its_ends_and_a_dragged_end_is_held() {
    use crate::mobile_input::{edit_menu_has_room, held_end};
    for (name, size, safe) in [
        ("room-phone", PHONE, PHONE_SAFE),
        ("room-pad", PAD, PAD_SAFE),
    ] {
        for steps in [-3, 0, 3] {
            let (mut rt, _fake) = runtime(&format!("{name}{steps}"), size, safe);
            rt.update(|s, _| s.zoom_by(steps));
            rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
            frames(&mut rt, 10);
            let what = format!("{name} at {}", rt.state.zoom());
            let (cell, line) = rt.state.face(2.0).cell_pt();
            let first = first_paragraph(&rt);
            for cells in [2.5, 20.5] {
                long_press(&mut rt, (first[0] + cells * cell, first[1] + line / 2.0));
                edit_menu_has_room(&rt, "mobile-selection", &["Copy", "Select All"], &what);
            }
            assert_eq!(held_end(&rt), None, "{what}: a long press");
            for (key, outer) in [("mobile-handle-start", -12.0), ("mobile-handle-end", 12.0)] {
                let (x, y) = rt.find(key).expect(key);
                let x = x + outer;
                rt.touch(2, TouchPhase::Started, x, y, 2.0);
                frames(&mut rt, 1);
                let bar = rt.presented(&format!("{key}-bar")).map(|(rect, _)| rect);
                assert!(bar.is_some() && held_end(&rt) == bar, "{what}: {key}");
                rt.touch(2, TouchPhase::Ended, x, y, 2.5);
                frames(&mut rt, 2);
                assert_eq!(held_end(&rt), None, "{what}: {key} let go");
            }
        }
    }
}

#[test]
fn an_end_let_go_over_another_question_is_no_longer_held_on_its_own() {
    use crate::mobile_input::held_end;
    let (mut rt, _fake) = runtime("held-switch", PAD, PAD_SAFE);
    rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
    frames(&mut rt, 10);
    let (cell, line) = rt.state.face(2.0).cell_pt();
    let first = first_paragraph(&rt);
    long_press(&mut rt, (first[0] + 2.5 * cell, first[1] + line / 2.0));
    let chord = |rt: &mut Runtime<State>, c: &str| {
        rt.key(KeyEvent {
            key: Key::Text(c.into()),
            mods: Mods {
                ctrl: true,
                ..Mods::default()
            },
        });
        frames(rt, 2);
    };
    let (x, y) = rt.find("mobile-handle-end").expect("the end handle");
    rt.touch(2, TouchPhase::Started, x, y, 2.0);
    frames(&mut rt, 2);
    assert!(held_end(&rt).is_some());
    chord(&mut rt, "j");
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    rt.touch(2, TouchPhase::Ended, x, y, 2.5);
    frames(&mut rt, 2);
    chord(&mut rt, "k");
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert!(rt.find("mobile-handle-end").is_some(), "still selected");
    assert_eq!(held_end(&rt), None);
}

#[test]
fn on_ipad_copy_mode_a_long_press_and_ctrl_x_leave_the_answer_its_keys() {
    let (mut rt, fake) = runtime("copy-pad", PAD, PAD_SAFE);
    rt.state.mobile_hardware_keyboard(true);
    frames(&mut rt, 2);
    let press = |rt: &mut Runtime<State>, key: Key, mods: Mods| {
        rt.key(KeyEvent { key, mods });
        frames(rt, 2);
    };
    let typed = |rt: &mut Runtime<State>, text: &str| {
        for c in text.chars() {
            let shift = c.is_ascii_uppercase();
            press(
                rt,
                Key::Text(c.to_string()),
                Mods {
                    shift,
                    ..Mods::default()
                },
            );
        }
    };
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    press(&mut rt, Key::Text("g".into()), ctrl);
    press(&mut rt, Key::Text("a".into()), Mods::default());
    assert!(showing(&rt));
    typed(&mut rt, "draft");

    press(&mut rt, Key::Text("g".into()), ctrl);
    typed(&mut rt, "[");
    let copying = |rt: &Runtime<State>| matches!(rt.state.model.mode(), Mode::Popup(PopupState::List(l)) if l.copy.is_some());
    assert!(copying(&rt));
    rt.state.take_mobile_requests();
    typed(&mut rt, "Vy");
    assert_eq!(
        copied(&mut rt),
        ["CI is green"],
        "a yank copies the context's last line"
    );
    assert!(!copying(&rt));
    assert_eq!(
        rt.state.answer.text, "draft",
        "no copy-mode key reached the answer"
    );
    typed(&mut rt, "!");
    assert_eq!(rt.state.answer.text, "draft!", "back on the answer");

    let (cell, line) = rt.state.face(2.0).cell_pt();
    let first = first_paragraph(&rt);
    long_press(&mut rt, (first[0] + 2.5 * cell, first[1] + line / 2.0));
    rt.state.take_mobile_requests();
    tap(&mut rt, "mobile-edit-copy");
    assert_eq!(copied(&mut rt), ["Worker"]);
    typed(&mut rt, "?");
    assert_eq!(rt.state.answer.text, "draft!?", "the answer kept the keys");

    press(&mut rt, Key::Text("x".into()), ctrl);
    assert_eq!(rt.state.answer.text, "", "ctrl-x clears the answer");
    typed(&mut rt, "ok");
    assert_eq!(rt.state.answer.text, "ok", "and it keeps the keys");
    assert!(answers(&fake).is_empty());
}

#[test]
fn on_a_duo_the_key_column_answers_beside_the_popup() {
    for (name, side) in [("duo-right", Side::Right), ("duo-left", Side::Left)] {
        let size = (466.0, 678.0);
        let (safe, room) = match side {
            Side::Right => ([0.0, 84.0, 34.0, 0.0], [0.0, 68.333, 34.0, 0.0]),
            Side::Left => ([0.0, 0.0, 34.0, 84.0], [0.0, 0.0, 34.0, 68.333]),
        };
        let (mut rt, _) = runtime(name, size, safe);
        let strip = Strip::Side {
            side,
            edge: 27.667,
            top: 148.333,
            clear: 15.0,
            bottom: 20.0,
            round: Round::default(),
        };
        rt.update(|s, _| s.mobile_strip(Some(strip)));
        rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
        frames(&mut rt, 3);
        assert!(showing(&rt), "{name}");
        spans(&rt, size, room, 34.0);
        rt.set_keyboard_inset(300.0);
        frames(&mut rt, 2);
        spans(&rt, size, room, 300.0);
        assert_eq!(shown(&rt).as_deref(), Some("q1"), "{name}");
        tap_bar_key(&mut rt, "keybar-ctrl");
        soft_type(&mut rt, "j");
        assert_eq!(shown(&rt).as_deref(), Some("q2"), "{name}: ctrl-j");
        tap_bar_key(&mut rt, "keybar-esc");
        assert!(!showing(&rt), "{name}: esc closes it");
    }
}

const DUO_CLOSED: (f32, f32) = (466.0, 678.0);
const DUO_TURNED: (f32, f32) = (678.0, 466.0);
const DUO_OPEN: (f32, f32) = (951.0, 669.0);
const DUO_TALL: (f32, f32) = (669.0, 951.0);

fn duo_side(top: f32, clear: f32) -> Option<Strip> {
    Some(Strip::Side {
        side: Side::Right,
        edge: 27.667,
        top,
        clear,
        bottom: 20.0,
        round: Round::default(),
    })
}

fn open_questions(rt: &mut Runtime<State>) {
    rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
    frames(rt, 10);
}

/// The answer box's bottom, at the bottom of the popup, and its top under the questions.
fn at_the_bottom(rt: &Runtime<State>, what: &str) -> f32 {
    let rect = |key: &str| {
        element(rt, key)
            .unwrap_or_else(|| panic!("{what}: no {key}"))
            .rect
    };
    let (popup, answer, list) = (
        rect("questions-popup"),
        rect("answer"),
        rect("question-rows"),
    );
    let bottom = answer[1] + answer[3];
    let under = popup[1] + popup[3] - bottom;
    assert!(
        (under - (answer[0] - popup[0])).abs() < 2.0,
        "{what}: nothing under the answer but its margin: {answer:?} in {popup:?}"
    );
    assert!(
        answer[1] >= list[1] + list[3] && answer[3] > 30.0,
        "{what}: clear of the questions: {answer:?} under {list:?}"
    );
    let context = rect("question-context");
    assert!(
        context[1] - (list[1] + list[3]) < 8.0,
        "{what}: the text stays under the questions: {context:?} under {list:?}"
    );
    bottom
}

#[test]
fn on_every_phone_and_tablet_the_answer_stays_at_the_bottom_of_the_popup() {
    let duo = [0.0, 84.0, 34.0, 0.0];
    let side = duo_side(148.333, 15.0);
    let turned = duo_side(82.0, 0.0);
    let open = duo_side(95.667, 15.0);
    let top = Some(Strip::Top {
        clock: 48.0,
        right: 84.0,
        round: Round::default(),
    });
    let tall = [82.0, 0.0, 34.0, 0.0];
    for (name, size, safe, strip, keyboard, bar_at) in [
        ("phone", PHONE, PHONE_SAFE, None, 336.0, None),
        (
            "android",
            (412.0, 915.0),
            [24.0, 0.0, 24.0, 0.0],
            None,
            300.0,
            None,
        ),
        ("pad", PAD, PAD_SAFE, None, 320.0, None),
        ("pad-portrait", PAD_PORTRAIT, PAD_SAFE, None, 320.0, None),
        ("closed", DUO_CLOSED, duo, side, 300.0, None),
        ("closed-turned", DUO_TURNED, duo, turned, 230.0, None),
        ("open", DUO_OPEN, duo, open, 330.0, None),
        ("open-tall", DUO_TALL, tall, top, 396.0, None),
        ("half-folded", DUO_TALL, tall, top, 495.5, Some(396.0)),
    ] {
        let (mut rt, fake) = runtime(&format!("bottom-{name}"), size, safe);
        rt.update(|s, _| s.mobile_strip(strip));
        ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
        open_questions(&mut rt);
        for inset in [0.0, keyboard] {
            let what = format!("{name}, keyboard {inset}");
            let bar = bar_at.filter(|_| inset > 0.0);
            rt.update(|s, _| s.mobile_bar_at(bar));
            rt.set_keyboard_inset(inset);
            ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
            frames(&mut rt, 10);
            assert_eq!(shown(&rt).as_deref(), Some("q1"), "{what}");
            let bottom = at_the_bottom(&rt, &what);
            let same = |rt: &Runtime<State>, when: &str| {
                let now = at_the_bottom(rt, &format!("{what}, {when}"));
                assert!(
                    (now - bottom).abs() < 0.5,
                    "{what}, {when}: {now}, not {bottom}"
                );
            };
            ask(&mut rt, &fake, &FIVE);
            frames(&mut rt, 10);
            same(&rt, "five questions");
            for (action, id) in [
                (model::PopupAction::Down, "q2"),
                (model::PopupAction::Down, "q3"),
                (model::PopupAction::Up, "q2"),
                (model::PopupAction::Up, "q1"),
            ] {
                rt.update(|s, tx| s.act(model::Action::Popup(action), tx));
                frames(&mut rt, 10);
                assert_eq!(shown(&rt).as_deref(), Some(id), "{what}");
                same(&rt, id);
            }
            let one = element(&rt, "answer").unwrap().rect[3];
            rt.paste(&["line"; 12].join("\n"));
            frames(&mut rt, 60);
            let grown = element(&rt, "answer").unwrap().rect[3];
            assert!(grown > one, "{what}: the box grew, {one} to {grown}");
            same(&rt, "a long answer");
            rt.update(|s, tx| s.act(model::Action::Popup(model::PopupAction::Clear), tx));
            frames(&mut rt, 60);
            same(&rt, "the answer cleared");
        }
    }
}

#[test]
fn a_withdrawn_question_and_a_zoomed_in_phone_keep_the_answer_at_the_bottom_too() {
    for (name, size, safe, strip, keyboard) in [
        ("phone", PHONE, PHONE_SAFE, None, 336.0),
        (
            "closed-turned",
            DUO_TURNED,
            [0.0, 84.0, 34.0, 0.0],
            duo_side(82.0, 0.0),
            230.0,
        ),
    ] {
        let (mut rt, fake) = runtime(&format!("bottom-withdrawn-{name}"), size, safe);
        fixtures::exec_answers(
            &fake,
            &["pi-questions", "get", "o1", "q1"],
            0,
            r#"{"id":"q1","state":"withdrawn","reason":"Settled."}"#,
        );
        rt.update(|s, _| s.mobile_strip(strip));
        open_questions(&mut rt);
        for inset in [0.0, keyboard] {
            rt.set_keyboard_inset(inset);
            frames(&mut rt, 10);
            at_the_bottom(&rt, &format!("{name}, keyboard {inset}"));
        }
        rt.update(|s, _| s.zoom_by(4));
        frames(&mut rt, 10);
        at_the_bottom(&rt, &format!("{name}, zoomed in"));
        rt.update(|s, _| s.zoom_by(-4));
        ask(&mut rt, &fake, &[("q2", "Drop the job?")]);
        frames(&mut rt, 10);
        assert!(element(&rt, "withdrawn").is_some(), "{name}: withdrawn");
        at_the_bottom(&rt, &format!("{name}, withdrawn with the keyboard up"));
        rt.set_keyboard_inset(0.0);
        frames(&mut rt, 10);
        at_the_bottom(&rt, &format!("{name}, withdrawn"));
        let rect = |key: &str| element(&rt, key).unwrap().rect;
        let (why, answer) = (rect("withdrawn"), rect("answer"));
        assert!(
            why[1] + why[3] <= answer[1],
            "{name}: the reason is over the box: {why:?}, {answer:?}"
        );
    }
}
