use std::path::PathBuf;

use base64::Engine;
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::home::Home;
use herdr_frontend::ios::view::KEYBAR;
use herdr_frontend::ios::{AppKey, Device, Ios, Machines, Press, Request};
use herdr_frontend::link::{Fake, Offline};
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
        .set_ios(Ios::new(device, machines, AppKey::default()));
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
    rt.state.take_ios_requests();
    tap(rt, key);
    let presses = rt
        .state
        .take_ios_requests()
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
        let presses = rt.state.ios_typed(KeyEvent {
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
        rt.update(|s, tx| s.ios_sidebar(true, tx));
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
        let popup = element(&rt, "questions-popup").unwrap().rect;
        for hint in rt
            .elements()
            .into_iter()
            .filter(|e| e.path.contains("/reader/hints/") && e.text.is_some())
        {
            let r = hint.rect;
            assert!(
                r[0] + r[2] <= popup[0] + popup[2] && r[1] + r[3] <= popup[1] + popup[3],
                "{name}: the hints wrap inside the popup: {:?} at {r:?} in {popup:?}",
                hint.text
            );
        }
    }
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
    rt.state.ios_hardware_keyboard(true);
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
    rt.state.take_ios_requests();
    tap(&mut rt, "keybar-paste");
    assert_eq!(
        rt.state.take_ios_requests(),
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
    assert_ne!(
        rt.presented_focus_key(),
        Some("popup-filter"),
        "the row took the tap"
    );
    rt.state.take_ios_requests();
    tap(&mut rt, "keybar-paste");
    assert_eq!(
        rt.state.take_ios_requests(),
        [],
        "no paste reaches the terminal behind the popup"
    );
    rt.paste("into the terminal?");
    frames(&mut rt, 2);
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
    rt.state.take_ios_requests();
    tap(&mut rt, "keybar-paste");
    assert_eq!(rt.state.take_ios_requests(), [Request::PasteField]);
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
