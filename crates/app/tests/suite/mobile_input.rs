use std::path::PathBuf;

use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::home::Home;
use herdr_frontend::link::Offline;
use herdr_frontend::mobile::{
    AppKey, Device, FONT_MAX, Hold, Machines, Mobile, Modifier, Request, Round, Side, Strip,
};
use herdr_frontend::window::Keeper;
use herdr_frontend::{State, app};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TouchPhase};

pub(crate) const PAD: (f32, f32) = (1133.0, 744.0);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "herdr-frontend-ios-input-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn runtime(name: &str) -> (Runtime<State>, PathBuf) {
    let (rt, _, dir) = runtime_with_core(name);
    (rt, dir)
}

fn runtime_with_core(name: &str) -> (Runtime<State>, herdr_frontend::link::Fake, PathBuf) {
    runtime_at(name, PAD)
}

fn runtime_at(
    name: &str,
    size: (f32, f32),
) -> (Runtime<State>, herdr_frontend::link::Fake, PathBuf) {
    runtime_on(name, size, fixtures::demo_core())
}

pub(crate) fn runtime_on(
    name: &str,
    size: (f32, f32),
    fake: herdr_frontend::link::Fake,
) -> (Runtime<State>, herdr_frontend::link::Fake, PathBuf) {
    let (mut rt, dir) = unsettled(name, size, &fake);
    rt.state.settle();
    frames(&mut rt, 3);
    (rt, fake, dir)
}

/// What the terminals say comes in as it does in the app, some time later.
pub(crate) fn unsettled(
    name: &str,
    size: (f32, f32),
    fake: &herdr_frontend::link::Fake,
) -> (Runtime<State>, PathBuf) {
    let device = if size.0.min(size.1) < 700.0 {
        Device::Phone
    } else {
        Device::Pad
    };
    let dir = scratch(name);
    let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
    rt.state = State::new(
        Box::new(Offline),
        Some(Home::at(dir.join("home"))),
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
    rt.state.connect(Box::new(fake.clone()));
    (rt, dir)
}

pub(crate) fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
}

fn pane_of(key: &str) -> String {
    key.trim_start_matches("pane-").replace(':', "/")
}

fn focused_pane_key(rt: &Runtime<State>) -> String {
    let pane = rt.state.model.focused_pane().expect("a focused pane");
    format!("pane-{}", pane.replace('/', ":"))
}

#[test]
fn the_core_goes_by_its_machines_name_never_this_computer() {
    let (rt, _) = runtime("name");
    assert_eq!(rt.state.model.local_name(), "MacBook");
    let elements = rt.elements();
    let label = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("tab-machine-name"))
        .and_then(|e| e.text.clone());
    assert_eq!(label.as_deref(), Some("MacBook"));
}

#[test]
fn a_finger_tap_on_a_terminal_brings_up_the_keyboard() {
    let (mut rt, _) = runtime("tap");
    let key = focused_pane_key(&rt);
    let (x, y) = rt.find(&key).unwrap();
    assert!(!rt.state.mobile().unwrap().keyboard);
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.touch(1, TouchPhase::Ended, x, y, 0.05);
    frames(&mut rt, 2);
    assert!(
        rt.state.mobile().unwrap().keyboard,
        "the tap asks for the keyboard"
    );
    assert!(rt.state.wants_soft_keyboard(rt.presented_focus_key()));
}

#[test]
fn a_finger_drag_on_a_terminal_scrolls_rather_than_asking_for_the_keyboard() {
    let (mut rt, _) = runtime("drag");
    let key = focused_pane_key(&rt);
    let (x, y) = rt.find(&key).unwrap();
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for i in 1..=10 {
        rt.touch(
            1,
            TouchPhase::Moved,
            x,
            y + 10.0 * i as f32,
            0.01 * i as f64,
        );
        frames(&mut rt, 1);
    }
    rt.touch(1, TouchPhase::Ended, x, y + 100.0, 0.2);
    frames(&mut rt, 1);
    let mobile = rt.state.mobile().unwrap();
    assert!(mobile.moved, "the finger moved past a tap");
    assert!(!mobile.keyboard);
    assert!(mobile.coast.is_some(), "the flick coasts on");
    for _ in 0..600 {
        frames(&mut rt, 1);
        if rt.state.mobile().unwrap().coast.is_none() {
            break;
        }
    }
    assert!(rt.state.mobile().unwrap().coast.is_none());
}

#[test]
fn the_keyboard_takes_the_bottom_of_the_screen_from_the_panes() {
    let (mut rt, _) = runtime("keyboard");
    let key = focused_pane_key(&rt);
    let before = rt.presented(&key).unwrap().0;
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 3);
    let after = rt.presented(&key).unwrap().0;
    let bottom = |r: [f32; 4]| r[1] + r[3];
    assert!(bottom(after) <= PAD.1 - 300.0 + 0.5, "{after:?}");
    assert!(bottom(after) < bottom(before));
}

#[test]
fn the_font_size_is_written_to_settings_and_a_pinch_stays_in_range() {
    let (mut rt, dir) = runtime("font-size");
    let before = rt.state.config.settings.font_size;
    rt.state.mobile_font_size(before + 0.5);
    assert_eq!(rt.state.config.settings.font_size, before + 0.5);
    let written = std::fs::read_to_string(dir.join("home/settings.json")).unwrap();
    assert!(written.contains("\"font_size\""), "{written}");
    rt.state.mobile_pinch(100.0);
    assert_eq!(rt.state.config.settings.font_size, FONT_MAX);
    rt.state.mobile_font(Some("JetBrains Mono".into()));
    assert_eq!(rt.state.config.settings.font, "JetBrains Mono");
    rt.state.mobile_font(None);
    assert_eq!(rt.state.config.settings.font, "SF Mono");
}

pub(crate) fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.05);
    frames(rt, 2);
}

#[test]
fn an_armed_key_bar_modifier_shows_the_which_key_popup_after_500_ms_and_closes_after_5_s() {
    let (mut rt, _) = runtime("keybar-which-key");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let title = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("which-key-title") && !e.exiting)
            .and_then(|e| e.text)
    };
    let esc = |rt: &mut Runtime<State>| {
        tap(rt, "keybar-esc");
        for request in rt.state.take_mobile_requests() {
            if let Request::Keys(presses) = request {
                for press in presses {
                    rt.key(press.event);
                }
            }
        }
        rt.state.settle();
        frames(rt, 1);
    };
    let later = |rt: &mut Runtime<State>, secs: f64| {
        rt.invalidate();
        rt.frame(secs);
        frames(rt, 1);
    };
    assert_eq!(title(&rt), None);
    tap(&mut rt, "keybar-prefix");
    assert_eq!(title(&rt), None, "not at once");
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g"), "at 500 ms");
    tap(&mut rt, "keybar-ctrl");
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g ctrl"), "kept open");
    let row_s = rt.elements().into_iter().any(|e| {
        e.key
            .as_deref()
            .is_some_and(|k| k.starts_with("which-key-label-"))
            && e.text.as_deref() == Some("New space in a picked folder")
    });
    assert!(row_s, "s: ctrl-g ctrl-s");
    later(&mut rt, 4.9);
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g ctrl"));
    later(&mut rt, 0.2);
    assert_eq!(title(&rt), None, "closed at 5 s");
    esc(&mut rt);
    assert_eq!(title(&rt), None);
    tap(&mut rt, "keybar-ctrl");
    frames(&mut rt, 2);
    esc(&mut rt);
    frames(&mut rt, 35);
    assert_eq!(title(&rt), None, "a shortcut finished within 500 ms");
    tap(&mut rt, "keybar-ctrl");
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl"));
    rt.state.mobile_hardware_keyboard(true);
    frames(&mut rt, 2);
    assert_eq!(title(&rt), None);
    rt.state.mobile_hardware_keyboard(false);
    frames(&mut rt, 31);
    assert_eq!(
        title(&rt).as_deref(),
        Some("ctrl"),
        "back with the bar, as it was, 500 ms later"
    );
    esc(&mut rt);
    tap(&mut rt, "keybar-shift");
    frames(&mut rt, 35);
    assert_eq!(title(&rt), None);
}

#[test]
fn a_key_typed_after_the_key_bar_s_prefix_keeps_its_popup_open() {
    let (mut rt, _) = runtime("keybar-which-key-typed");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let title = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("which-key-title") && !e.exiting)
            .and_then(|e| e.text)
    };
    rt.state.model.set_keymap(
        model::Keymap::from_json(r#"{"global": {"ctrl-g w h": "pane.go:left"}}"#).unwrap(),
    );
    tap(&mut rt, "keybar-prefix");
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g"));
    for press in rt.state.mobile_typed(KeyEvent {
        key: Key::Text("w".into()),
        mods: Mods::default(),
    }) {
        rt.key(press.event);
    }
    rt.state.settle();
    frames(&mut rt, 1);
    assert!(!rt.state.mobile().unwrap().keybar.active(), "spent");
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g w"), "kept open");
}

#[test]
fn text_typed_after_an_armed_modifier_spends_its_popup_timing() {
    let (mut rt, _) = runtime("keybar-which-key-text");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let title = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("which-key-title") && !e.exiting)
            .and_then(|e| e.text)
    };
    tap(&mut rt, "keybar-ctrl");
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl"));
    for press in rt.state.mobile_typed(KeyEvent {
        key: Key::Text("hello".into()),
        mods: Mods::default(),
    }) {
        rt.key(press.event);
    }
    frames(&mut rt, 1);
    assert_eq!(
        rt.state.model.key_bar(),
        (model::Mods::NONE, false),
        "spent"
    );
    assert_eq!(title(&rt), None);
    tap(&mut rt, "keybar-ctrl");
    assert_eq!(title(&rt), None, "a new chord: not at once");
    frames(&mut rt, 31);
    assert_eq!(
        title(&rt).as_deref(),
        Some("ctrl"),
        "500 ms after the new tap"
    );
}

#[test]
fn a_latched_ctrl_s_popup_stays_open_into_the_prefix_its_key_starts() {
    let (mut rt, _) = runtime("keybar-which-key-latched");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let title = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("which-key-title") && !e.exiting)
            .and_then(|e| e.text)
    };
    let (x, y) = rt.find("keybar-ctrl").unwrap();
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.01);
    rt.touch(9, TouchPhase::Started, x, y, 0.02);
    rt.touch(9, TouchPhase::Ended, x, y, 0.03);
    frames(&mut rt, 1);
    assert_eq!(
        rt.state
            .mobile()
            .unwrap()
            .keybar
            .hold(herdr_frontend::mobile::Modifier::Ctrl),
        herdr_frontend::mobile::Hold::Latched
    );
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl"));
    for press in rt.state.mobile_typed(KeyEvent {
        key: Key::Text("g".into()),
        mods: Mods::default(),
    }) {
        rt.key(press.event);
    }
    rt.state.settle();
    frames(&mut rt, 1);
    assert!(rt.state.mobile().unwrap().keybar.active(), "still latched");
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g ctrl"), "kept open");
}

#[test]
fn a_hardware_keyboard_prefix_waits_500_ms_though_the_hidden_key_bar_was_open() {
    let (mut rt, _) = runtime("keybar-which-key-hardware");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let title = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("which-key-title") && !e.exiting)
            .and_then(|e| e.text)
    };
    tap(&mut rt, "keybar-ctrl");
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl"));
    rt.state.mobile_hardware_keyboard(true);
    frames(&mut rt, 1);
    rt.key(KeyEvent {
        key: Key::Text("g".into()),
        mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    });
    rt.state.settle();
    frames(&mut rt, 1);
    assert!(matches!(rt.state.model.mode(), model::Mode::Prefix { .. }));
    assert_eq!(title(&rt), None, "not at once");
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl-g"), "at 500 ms");
}

#[test]
fn the_ipad_key_bar_lights_its_modifiers_and_its_keyboard_button_puts_the_keyboard_away() {
    use herdr_frontend::mobile::{Hold, Modifier, Request};
    let (mut rt, _) = runtime("keybar");
    let key = focused_pane_key(&rt);
    assert!(rt.find("keybar").is_some());
    assert_eq!(label(&rt, "keybar-keyboard"), "show keyboard");
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    assert_eq!(label(&rt, "keybar-keyboard"), "hide keyboard");

    tap(&mut rt, "keybar-ctrl");
    assert!(matches!(
        rt.state.mobile().unwrap().keybar.hold(Modifier::Ctrl),
        Hold::Once(_)
    ));
    tap(&mut rt, "keybar-opt");
    tap(&mut rt, "keybar-opt");
    assert_eq!(
        rt.state.mobile().unwrap().keybar.hold(Modifier::Option),
        Hold::Latched
    );
    rt.state.take_mobile_requests();
    tap(&mut rt, "keybar-esc");
    let requests = rt.state.take_mobile_requests();
    let [Request::Keys(presses)] = &requests[..] else {
        panic!("{requests:?}")
    };
    assert!(presses[0].event.mods.ctrl && presses[0].event.mods.alt);
    assert_eq!(
        rt.state.mobile().unwrap().keybar.hold(Modifier::Ctrl),
        Hold::Off
    );
    assert_eq!(
        rt.state.mobile().unwrap().keybar.hold(Modifier::Option),
        Hold::Latched
    );

    tap(&mut rt, "keybar-paste");
    assert!(matches!(
        &rt.state.take_mobile_requests()[..],
        [Request::Paste(_)]
    ));
    tap(&mut rt, "keybar-share");
    let pane = rt.state.model.focused_pane().unwrap();
    let address = rt.state.model.world().address_of(&pane).map(str::to_owned);
    assert_eq!(
        rt.state.take_mobile_requests(),
        [Request::Share(address.expect("its terminal"))]
    );

    let before = rt.presented(&key).unwrap().0;
    assert!(rt.find("keybar-hide").is_none(), "no Hide key of its own");
    tap(&mut rt, "keybar-keyboard");
    assert!(!rt.state.mobile().unwrap().keyboard);
    rt.set_keyboard_inset(0.0);
    frames(&mut rt, 3);
    assert!(rt.presented(&key).unwrap().0[3] > before[3]);
    assert!(rt.find("keybar").is_some(), "the bar stays");
    assert_eq!(label(&rt, "keybar-keyboard"), "show keyboard");
    tap(&mut rt, "keybar-keyboard");
    assert!(rt.state.mobile().unwrap().keyboard);
    assert!(rt.state.wants_soft_keyboard(rt.presented_focus_key()));
}

#[test]
fn the_keyboard_put_away_by_the_system_stays_away() {
    let (mut rt, _) = runtime("dismiss");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    assert!(rt.state.wants_soft_keyboard(rt.presented_focus_key()));
    rt.state
        .mobile_keyboard_dismissed(rt.presented_focus_key().map(str::to_owned).as_deref());
    assert!(!rt.state.wants_soft_keyboard(rt.presented_focus_key()));
}

#[test]
fn a_long_press_selects_with_handles_and_the_edit_menu_copies() {
    use herdr_frontend::mobile::Request;
    let (mut rt, fake, _) = runtime_with_core("select");
    let key = focused_pane_key(&rt);
    let pane = rt.state.model.focused_pane().unwrap();
    let address = rt.state.model.world().address_of(&pane).unwrap().to_owned();
    let mut screen = b"\x1bc\x1b[?7l".to_vec();
    for row in 1..=100 {
        screen.extend_from_slice(format!("\x1b[{row};1H{}", "w".repeat(300)).as_bytes());
    }
    fake.output(&address, &screen);
    frames(&mut rt, 3);
    let (x, y) = rt.find(&key).unwrap();
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for _ in 0..50 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.touch(1, TouchPhase::Ended, x, y, 0.9);
    rt.state.settle();
    frames(&mut rt, 3);
    let mobile = rt.state.mobile().unwrap();
    assert!(mobile.selection.is_some(), "the long press selected");
    assert!(!mobile.keyboard, "a long press isn't a tap");
    assert!(rt.find("mobile-edit-menu").is_some());
    assert!(rt.find("mobile-handle-start").is_some() && rt.find("mobile-handle-end").is_some());
    assert!(rt.find("menu").is_none(), "no desktop right-click menu");

    let ends = rt
        .state
        .mobile_selection_ends(&pane_of(&key))
        .expect("a selection");
    let pane_x = rt.presented(&key).unwrap().0[0];
    let bar_x = |k: &str| {
        let r = rt.presented(k).unwrap_or_else(|| panic!("no {k}")).0;
        r[0] + r[2] / 2.0
    };
    let start = bar_x("mobile-handle-start-bar");
    let end = bar_x("mobile-handle-end-bar");
    assert!(
        (start - (pane_x + ends.start.0)).abs() < 1.5,
        "start bar {start}, highlight {}",
        pane_x + ends.start.0
    );
    assert!(
        (end - (pane_x + ends.end.0)).abs() < 1.5,
        "end bar {end}, highlight {}",
        pane_x + ends.end.0
    );

    rt.state.take_mobile_requests();
    tap(&mut rt, "mobile-edit-copy");
    rt.state.settle();
    frames(&mut rt, 2);
    let requests = rt.state.take_mobile_requests();
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, Request::Copy(t) if !t.is_empty() && t.chars().all(|c| c == 'w'))),
        "{requests:?}"
    );
    assert!(rt.state.mobile().unwrap().selection.is_none());
    assert!(rt.find("mobile-edit-menu").is_none());
}

/// The edit menu's buttons keep 14 points at each side of their words, less only where the menu
/// takes all of `within`, a line between two, and the menu's ends a space's width more.
pub(crate) fn edit_menu_has_room(rt: &Runtime<State>, within: &str, words: &[&str], what: &str) {
    let menu = rt.presented("mobile-edit-menu").expect(what).0;
    let within = rt.presented(within).expect(what).0;
    let shown: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.path.contains("mobile-edit-menu/") && e.text.is_some())
        .collect();
    let texts: Vec<_> = shown.iter().filter_map(|e| e.text.as_deref()).collect();
    assert_eq!(texts, words, "{what}");
    let space = rune::text::advance(" ", rt.state.ui_font(15.0, 400.0));
    assert!(space > 3.0, "{what}: {space}");
    let near = |a: f32, b: f32| (a - b).abs() < 1.0;
    let left = shown[0].rect[0] - menu[0];
    let last = shown[shown.len() - 1].rect;
    let right = menu[0] + menu[2] - last[0] - last[2];
    let side = (shown[1].rect[0] - shown[0].rect[0] - shown[0].rect[2] - 1.0) / 2.0;
    let full = near(menu[2], within[2] - 8.0);
    assert!(near(side, 14.0) || full && side < 14.0, "{what}: {side}");
    assert!(side > 5.0, "{what}: {side}");
    assert!(near(left, side + space), "{what}: {left} at the left");
    assert!(near(right, side + space), "{what}: {right} at the right");
    for pair in shown.windows(2) {
        let between = pair[1].rect[0] - pair[0].rect[0] - pair[0].rect[2];
        assert!(
            near(between, 2.0 * side + 1.0),
            "{what}: {between} between two"
        );
    }
    assert!(
        menu[0] >= within[0] && menu[0] + menu[2] <= within[0] + within[2],
        "{what}: {menu:?} in {within:?}"
    );
}

#[test]
fn the_edit_menu_has_a_spaces_room_at_its_ends_at_every_zoom_and_edge() {
    for (name, size) in [
        ("menu-room", PAD),
        ("menu-room-duo", DUO_LANDSCAPE),
        ("menu-room-closed", DUO_CLOSED),
        ("menu-room-phone", (402.0, 874.0)),
    ] {
        for steps in [-5, 0, 2, 3] {
            let core = fixtures::many_tabs_core();
            let (mut rt, fake, _) = runtime_on(&format!("{name}{steps}"), size, core);
            if size == DUO_CLOSED {
                close_duo(&mut rt);
            }
            rt.update(|s, _| s.zoom_by(steps));
            hide_sidebar(&mut rt);
            let key = focused_pane_key(&rt);
            let address = rt.state.model.world().address_of(&pane_of(&key));
            let address = address.unwrap().to_owned();
            fake.output(&address, "hello world ".repeat(4000).as_bytes());
            rt.state.settle();
            frames(&mut rt, 3);
            let pane = placed(&rt, &key);
            for x in [10.0, pane[2] / 2.0, pane[2] - 20.0] {
                let at = (pane[0] + x, pane[1] + pane[3] / 2.0);
                touch_now(&mut rt, 1, TouchPhase::Started, at.0, at.1);
                hold(&mut rt, 0.8);
                touch_now(&mut rt, 1, TouchPhase::Ended, at.0, at.1);
                rt.state.settle();
                frames(&mut rt, 3);
                let what = format!("{name} at {}, {x}", rt.state.zoom());
                let words = ["Copy", "Paste", "Select All", "More…"];
                edit_menu_has_room(&rt, "mobile-selection", &words, &what);
                rt.update(|s, tx| s.mobile_back(tx));
                frames(&mut rt, 3);
            }
        }
    }
}

pub(crate) fn held_end(rt: &Runtime<State>) -> Option<[f32; 4]> {
    rt.presented(herdr_frontend::mobile::view::HELD_END)
        .map(|(rect, _)| rect)
}

#[test]
fn a_selections_end_is_held_only_while_a_finger_drags_it() {
    let words = || {
        let fake = fixtures::demo_core();
        let text = "hello world ".repeat(400).into_bytes();
        fake.core().screens.insert("t1".into(), text);
        fake
    };
    let (mut rt, fake, _) = runtime_on("held", PAD, words());
    let pane = rt.presented("pane-pn-1").unwrap().0;
    let at = (pane[0] + pane[2] / 2.0, pane[1] + pane[3] / 3.0);
    let select = |rt: &mut Runtime<State>| {
        touch_now(rt, 1, TouchPhase::Started, at.0, at.1);
        hold(rt, 0.8);
        touch_now(rt, 1, TouchPhase::Ended, at.0, at.1);
        rt.state.settle();
        frames(rt, 3);
    };
    select(&mut rt);
    assert_eq!(held_end(&rt), None, "a long press");
    // Each on its outer side: a short selection's handles overlap.
    for (key, outer) in [("mobile-handle-start", -12.0), ("mobile-handle-end", 12.0)] {
        let bar = format!("{key}-bar");
        for last in [TouchPhase::Ended, TouchPhase::Cancelled] {
            let (x, y) = rt.find(key).unwrap();
            let (x, to) = (x + outer, x + 3.0 * outer);
            touch_now(&mut rt, 2, TouchPhase::Started, x, y);
            frames(&mut rt, 2);
            assert_eq!(held_end(&rt), Some(placed(&rt, &bar)), "{key}: held");
            touch_now(&mut rt, 2, TouchPhase::Moved, to, y);
            rt.state.settle();
            frames(&mut rt, 2);
            assert_eq!(held_end(&rt), Some(placed(&rt, &bar)), "{key}: dragged");
            touch_now(&mut rt, 2, last, to, y);
            frames(&mut rt, 2);
            assert_eq!(held_end(&rt), None, "{key}: {last:?}");
        }
    }

    let (x, y) = rt.find("mobile-handle-end").unwrap();
    rt.state.mobile_finger(false);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    frames(&mut rt, 2);
    assert!(rt.state.mobile().unwrap().handle.is_some());
    assert_eq!(held_end(&rt), None, "the iPad's pointer");
    rt.pointer_up(x, y);
    rt.state.mobile_finger(true);

    let (x, y) = rt.find("mobile-handle-end").unwrap();
    touch_now(&mut rt, 2, TouchPhase::Started, x, y);
    frames(&mut rt, 2);
    assert!(held_end(&rt).is_some());
    fake.output("t1", b"\x1bcgone");
    rt.state.settle();
    frames(&mut rt, 3);
    assert_eq!(rt.state.mobile_selection_ends("pn-1"), None);
    touch_now(&mut rt, 2, TouchPhase::Ended, x, y);
    frames(&mut rt, 2);
    assert_eq!(held_end(&rt), None);
    assert_eq!(
        rt.state.mobile().unwrap().handle,
        None,
        "let go once the program cleared the selection"
    );
}

/// Drags the end at `key` past the other, `rows` down and `cols` across, in a finger's small steps.
/// The last character stays selected until the finger is 0.6 of a cell past it.
fn drag_past(key: &str, outer: f32, rows: f32, cols: f32) {
    let fake = fixtures::demo_core();
    let text = "hello world ".repeat(400).into_bytes();
    fake.core().screens.insert("t1".into(), text);
    let what = format!("{key} by {rows}, {cols}");
    let (mut rt, _, _) = runtime_on(&format!("past{outer}{rows}"), PAD, fake);
    let pane = placed(&rt, "pane-pn-1");
    let at = (pane[0] + pane[2] / 2.0, pane[1] + pane[3] / 2.0);
    touch_now(&mut rt, 1, TouchPhase::Started, at.0, at.1);
    hold(&mut rt, 0.8);
    touch_now(&mut rt, 1, TouchPhase::Ended, at.0, at.1);
    rt.state.settle();
    frames(&mut rt, 3);
    let (cell, row) = rt.state.face(2.0).cell_pt();
    let bars = |rt: &Runtime<State>| {
        ["start", "end"].map(|end| placed(rt, &format!("mobile-handle-{end}-bar")))
    };
    let [start, end] = bars(&rt);
    let (moving, still) = if key == "mobile-handle-start" {
        (start, end)
    } else {
        (end, start)
    };
    let (x, y) = rt.find(key).unwrap();
    let x = x + outer;
    touch_now(&mut rt, 2, TouchPhase::Started, x, y);
    frames(&mut rt, 2);
    assert_eq!(held_end(&rt), Some(moving), "{what}: held");
    for i in 1..=40 {
        let by = (cols * cell * i as f32 / 40.0, rows * row * i as f32 / 40.0);
        touch_now(&mut rt, 2, TouchPhase::Moved, x + by.0, y + by.1);
        rt.state.settle();
        frames(&mut rt, 2);
        let held = held_end(&rt).unwrap_or_else(|| panic!("{what}: held at step {i}"));
        let finger = (moving[0] + by.0, moving[1] + by.1);
        assert!(
            (held[0] - finger.0).abs() <= 1.6 * cell + 1.0
                && (held[1] - finger.1).abs() <= row + 1.0,
            "{what}: {held:?} under the finger at {finger:?}, step {i}"
        );
    }
    let [start, end] = bars(&rt);
    let (moved, stayed) = if key == "mobile-handle-start" {
        (end, start)
    } else {
        (start, end)
    };
    assert_eq!(held_end(&rt), Some(moved), "{what}: past the other");
    assert!(
        (stayed[0] - still[0]).abs() < 1.0,
        "{what}: {still:?} -> {stayed:?}"
    );
    assert!(
        (stayed[1] - still[1]).abs() < 1.0,
        "{what}: {still:?} -> {stayed:?}"
    );
    touch_now(&mut rt, 2, TouchPhase::Ended, x, y);
    frames(&mut rt, 2);
    assert_eq!(held_end(&rt), None, "{what}: let go");
}

#[test]
fn the_start_dragged_past_the_end_stays_held() {
    drag_past("mobile-handle-start", -12.0, 0.0, 12.0);
    drag_past("mobile-handle-start", -12.0, 3.0, 2.0);
}

#[test]
fn the_end_dragged_past_the_start_stays_held() {
    drag_past("mobile-handle-end", 12.0, 0.0, -12.0);
    drag_past("mobile-handle-end", 12.0, -3.0, -2.0);
}

/// Holds each end still, 8 rows from the other, while `t1`, which starts with `first`, prints `lines`,
/// `at_once` at a time.
fn hold_while_it_prints(name: &str, first: &str, full: bool, lines: usize, at_once: usize) {
    let print = |from: usize, n: usize| -> Vec<u8> {
        (from..from + n)
            .flat_map(|i| format!("\r\n{i} hello world hello world hello").into_bytes())
            .collect()
    };
    let before = if full { 12_000 } else { 200 };
    for (key, outer, rows) in [
        ("mobile-handle-start", -12.0, -8.0),
        ("mobile-handle-end", 12.0, 8.0),
    ] {
        let fake = fixtures::demo_core();
        let screen = [first.as_bytes(), &print(0, before)].concat();
        fake.core().screens.insert("t1".into(), screen);
        let (mut rt, fake, _) = runtime_on(&format!("{name}{outer}"), PAD, fake);
        let pane = placed(&rt, "pane-pn-1");
        let (_, row) = rt.state.face(2.0).cell_pt();
        let at = (pane[0] + 80.0, pane[1] + pane[3] * 0.5);
        if full {
            finger(&mut rt, at, &[(0.0, 20.0), (0.0, 60.0), (0.0, 100.0)]);
            frames(&mut rt, 120);
        }
        touch_now(&mut rt, 1, TouchPhase::Started, at.0, at.1);
        hold(&mut rt, 0.8);
        touch_now(&mut rt, 1, TouchPhase::Ended, at.0, at.1);
        rt.state.settle();
        frames(&mut rt, 3);
        let (x, y) = rt.find(key).unwrap();
        let x = x + outer;
        touch_now(&mut rt, 2, TouchPhase::Started, x, y);
        touch_now(&mut rt, 2, TouchPhase::Moved, x, y + rows * row);
        rt.state.settle();
        frames(&mut rt, 2);
        let bar = format!("{key}-bar");
        for printed in (0..lines).step_by(at_once) {
            fake.output("t1", &print(before + printed, at_once));
            rt.state.settle();
            frames(&mut rt, 2);
            assert_eq!(
                held_end(&rt),
                Some(placed(&rt, &bar)),
                "{name}: {key} after {} more lines",
                printed + at_once
            );
        }
    }
}

#[test]
fn an_end_held_still_stays_held_while_the_program_prints() {
    hold_while_it_prints("prints", "", false, 8, 1);
}

#[test]
fn an_end_held_still_stays_held_while_the_alternate_screen_scrolls() {
    hold_while_it_prints("alternate", "\x1b[?1049h", false, 8, 1);
}

#[test]
fn an_end_stays_held_when_full_scrollback_drops_its_oldest_lines() {
    hold_while_it_prints("drops", "", true, 600, 5);
}

#[cfg(unix)]
#[test]
fn letting_the_core_go_never_waits_for_a_connect_under_way() {
    use herdr_client::{HcCommand, Transport};
    use herdr_frontend::link::{Link, Live};
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("close");
    let hc = dir.join("hc");
    std::fs::write(&hc, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&hc, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut live = Live::new(Transport::Hc(HcCommand::new(&hc)));
    live.start(std::sync::Arc::new(|| {}));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let started = std::time::Instant::now();
    let mut s = State::default();
    s.connect(Box::new(live));
    s.disconnect("in the background");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "waited {:?}",
        started.elapsed()
    );
}

#[test]
fn a_short_tap_on_a_terminal_tracking_the_mouse_is_a_click_at_that_cell() {
    use herdr_frontend::link::Out;
    let (mut rt, fake, _) = runtime_with_core("tap-click");
    fake.output("t1", b"\x1bc$ \x1b[?1000h\x1b[?1006h");
    frames(&mut rt, 3);
    let grid = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains("pane-pn-1/"))
        .expect("t1's grid");
    let (w, h) = rt.state.face(2.0).cell_pt();
    let (x, y) = (grid.rect[0] + 4.5 * w, grid.rect[1] + 2.5 * h);
    let from = fake.sent_to("t1").len();
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    rt.touch(1, TouchPhase::Ended, x, y, 0.08);
    frames(&mut rt, 3);
    rt.state.settle();
    let sent: Vec<u8> = fake.sent_to("t1")[from..]
        .iter()
        .filter_map(|o| match o {
            Out::Input(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(String::from_utf8(sent).unwrap(), "\x1b[<0;5;3M\x1b[<0;5;3m");
    assert!(
        rt.state.mobile().unwrap().keyboard,
        "the tap still brings up the keyboard"
    );

    fake.output("t1", b"\x1b[?1000l");
    frames(&mut rt, 3);
    let from = fake.sent_to("t1").len();
    rt.touch(2, TouchPhase::Started, x, y, 1.0);
    rt.touch(2, TouchPhase::Ended, x, y, 1.08);
    frames(&mut rt, 3);
    assert!(
        fake.sent_to("t1")[from..]
            .iter()
            .all(|o| !matches!(o, Out::Input(_))),
        "{:?}",
        &fake.sent_to("t1")[from..]
    );
}

const PAD_PORTRAIT: (f32, f32) = (744.0, 1133.0);

fn width(rt: &Runtime<State>, key: &str) -> f32 {
    rt.presented(key).unwrap_or_else(|| panic!("no {key}")).0[2]
}

#[test]
fn in_ipad_landscape_the_sidebar_button_pushes_the_terminal_aside_as_ctrl_b_does() {
    let (mut rt, _, _) = runtime_at("push", PAD);
    let key = focused_pane_key(&rt);
    assert!(rt.find("sidebar").is_some());
    assert!(
        rt.find("mobile-sidebar-button").is_some(),
        "the three-line button"
    );
    let beside = width(&rt, &key);
    tap(&mut rt, "mobile-sidebar-button");
    assert!(rt.find("sidebar").is_none());
    assert!(
        width(&rt, &key) > beside,
        "the terminal takes the sidebar's room back"
    );
    tap(&mut rt, "mobile-sidebar-button");
    assert!(rt.find("sidebar").is_some());
    assert!(
        rt.find("mobile-drawer").is_none(),
        "pushed aside, not a drawer"
    );
    rt.update(|s, tx| s.mobile_swiped_left(900.0, tx));
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_some());
    rt.update(|s, tx| s.mobile_swiped_left(100.0, tx));
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_none());
}

#[test]
fn a_selection_handle_at_the_left_edge_drags_rather_than_opening_the_sidebar() {
    let (mut rt, fake, _) = runtime_at("edge-handle", PAD_PORTRAIT);
    rt.update(|s, tx| s.mobile_sidebar(false, tx));
    fake.output("t1", b"\x1bchello world");
    frames(&mut rt, 3);
    let key = focused_pane_key(&rt);
    let grid = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains("pane-pn-1/"))
        .expect("t1's grid");
    let (w, h) = rt.state.face(2.0).cell_pt();
    let (x, y) = (grid.rect[0] + 1.5 * w, grid.rect[1] + 0.5 * h);
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for _ in 0..50 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.touch(1, TouchPhase::Ended, x, y, 0.9);
    rt.state.settle();
    frames(&mut rt, 3);
    let pane = pane_of(&key);
    let before = rt.state.mobile_selection_ends(&pane).expect("a selection");
    let (hx, hy) = rt.find("mobile-handle-start").unwrap();
    swipe(&mut rt, 7, (hx, hy), (3.0 * w, 0.0));
    rt.state.settle();
    frames(&mut rt, 3);
    assert!(
        rt.find("sidebar").is_none(),
        "no edge swipe while a selection is up"
    );
    let after = rt
        .state
        .mobile_selection_ends(&pane)
        .expect("still a selection");
    assert!(after.start.0 > before.start.0, "{before:?} -> {after:?}");
}

#[test]
fn in_ipad_portrait_the_sidebar_is_a_drawer_over_the_terminal_which_keeps_its_size() {
    let (mut rt, _, _) = runtime_at("drawer", PAD_PORTRAIT);
    let key = focused_pane_key(&rt);
    rt.update(|s, tx| s.mobile_sidebar(false, tx));
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_none());
    let alone = width(&rt, &key);

    tap(&mut rt, "mobile-sidebar-button");
    assert!(rt.find("mobile-drawer").is_some() && rt.find("sidebar").is_some());
    assert_eq!(
        width(&rt, &key),
        alone,
        "the terminal's size doesn't change"
    );

    tap(&mut rt, "mobile-drawer-beside");
    assert!(rt.find("sidebar").is_none());
    assert_eq!(width(&rt, &key), alone);

    let (_, y) = rt.find(&key).unwrap();
    rt.touch(3, TouchPhase::Started, 4.0, y, 0.0);
    for i in 1..=6 {
        rt.touch(
            3,
            TouchPhase::Moved,
            4.0 + 15.0 * i as f32,
            y,
            0.02 * i as f64,
        );
        frames(&mut rt, 1);
    }
    rt.touch(3, TouchPhase::Ended, 94.0, y, 0.2);
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_some(), "the edge swipe opened it");
    let (bx, by) = rt.find("mobile-drawer-beside").unwrap();
    rt.touch(4, TouchPhase::Started, bx, by, 1.0);
    for i in 1..=6 {
        rt.touch(
            4,
            TouchPhase::Moved,
            bx - 15.0 * i as f32,
            by,
            1.0 + 0.02 * i as f64,
        );
        frames(&mut rt, 1);
    }
    rt.touch(4, TouchPhase::Ended, bx - 90.0, by, 1.2);
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_none(), "the swipe away closed it");
}

fn swipe(rt: &mut Runtime<State>, id: u64, from: (f32, f32), by: (f32, f32)) {
    rt.touch(id, TouchPhase::Started, from.0, from.1, 0.0);
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        rt.touch(
            id,
            TouchPhase::Moved,
            from.0 + by.0 * t,
            from.1 + by.1 * t,
            0.02 * f64::from(i),
        );
        frames(rt, 1);
    }
    rt.touch(id, TouchPhase::Ended, from.0 + by.0, from.1 + by.1, 0.2);
    frames(rt, 2);
}

#[test]
fn on_iphone_the_drawer_scrolls_and_opens_agents_and_a_swipe_across_it_closes_it() {
    let (mut rt, _, _) = runtime_on("drawer-list", (402.0, 520.0), fixtures::agents_core());
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 3);
    assert!(rt.find("mobile-drawer").is_some(), "a drawer on the iPhone");
    let (x, y) = rt.find("ag-list").unwrap();
    swipe(&mut rt, 5, (x, y + 100.0), (0.0, -120.0));
    assert!(
        rt.find("sidebar").is_some(),
        "a vertical drag doesn't close it"
    );
    rt.update(|s, tx| s.mobile_swiped_left(120.0, tx));
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_none(), "the swipe across closed it");
    rt.update(|s, tx| s.mobile_swiped_left(120.0, tx));
    assert!(rt.find("sidebar").is_none());

    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 2);
    let row = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .find(|k| k.starts_with("ag-t"))
        .expect("an agent row");
    tap(&mut rt, &row);
    assert!(
        rt.find("sidebar").is_none(),
        "opening an agent closes the drawer"
    );
}

fn close_drawer(rt: &mut Runtime<State>) {
    rt.update(|s, tx| {
        if s.mobile_drawer() {
            s.mobile_sidebar(false, tx);
        }
    });
    frames(rt, 2);
}

fn back(rt: &mut Runtime<State>) {
    rt.update(|s, tx| s.mobile_back(tx));
    frames(rt, 2);
}

#[test]
fn back_opens_the_agents_drawer_over_the_terminal_and_closes_it() {
    let (mut rt, _, _) = runtime_on("back-drawer", (402.0, 520.0), fixtures::agents_core());
    close_drawer(&mut rt);
    assert!(rt.find("mobile-drawer").is_none());
    back(&mut rt);
    assert!(rt.find("mobile-drawer").is_some());
    back(&mut rt);
    assert!(rt.find("mobile-drawer").is_none());
}

#[test]
fn back_leaves_the_terminals_keyboard_as_it_was() {
    use model::{Action, Mode, Popup};
    let wanted = |rt: &Runtime<State>| rt.state.wants_soft_keyboard(rt.presented_focus_key());
    let (mut rt, _, _) = runtime_on("back-keyboard", (402.0, 520.0), fixtures::agents_core());
    close_drawer(&mut rt);
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    assert!(wanted(&rt));
    back(&mut rt);
    assert!(rt.find("mobile-drawer").is_some());
    assert!(wanted(&rt), "it stays up with the drawer open");
    back(&mut rt);
    assert!(rt.find("mobile-drawer").is_none());
    assert!(wanted(&rt), "and with it closed");

    for terminals in [true, false] {
        rt.state.mobile_keyboard(terminals);
        rt.update(|s, tx| s.act(Action::Open(Popup::SpacePicker), tx));
        frames(&mut rt, 2);
        assert!(wanted(&rt), "the popup's field wants it");
        back(&mut rt);
        assert_eq!(*rt.state.model.mode(), Mode::Normal, "one Back closed it");
        assert!(rt.find("mobile-drawer").is_none());
        assert_eq!(wanted(&rt), terminals);
    }
}

#[test]
fn back_closes_what_is_open_one_at_a_time_before_the_drawer() {
    use herdr_frontend::mobile::Modifier;
    use model::{Action, Mode, Popup};
    let (mut rt, _, _) = runtime_on("back-open", (402.0, 874.0), fixtures::agents_core());
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    rt.update(|s, tx| s.act(Action::Open(Popup::SpacePicker), tx));
    frames(&mut rt, 2);
    back(&mut rt);
    assert_eq!(*rt.state.model.mode(), Mode::Normal, "the popup closed");
    assert!(rt.find("mobile-drawer").is_some(), "the drawer stayed");
    back(&mut rt);
    assert!(rt.find("mobile-drawer").is_none());

    let pane = rt.state.model.focused_pane().unwrap();
    rt.update(|s, tx| s.act(Action::TerminalMenu(pane), tx));
    frames(&mut rt, 2);
    assert!(rt.find("menu").is_some());
    back(&mut rt);
    assert!(rt.find("menu").is_none());
    assert!(rt.find("mobile-drawer").is_none());

    rt.update(|s, tx| s.act(Action::CopyMode, tx));
    assert!(matches!(rt.state.model.mode(), Mode::Copy(_)));
    back(&mut rt);
    assert_eq!(*rt.state.model.mode(), Mode::Normal, "copy mode ended");

    rt.update(|s, tx| s.act(Action::Peek("t11".into()), tx));
    frames(&mut rt, 2);
    assert!(rt.state.model.peeked().is_some());
    back(&mut rt);
    assert!(rt.state.model.peeked().is_none());

    let search = Action::Terminal(model::TerminalAction::Search);
    rt.update(|s, tx| s.act(search, tx));
    frames(&mut rt, 2);
    assert!(rt.find("find-close").is_some());
    back(&mut rt);
    assert!(rt.find("find-close").is_none());

    let now = clock(&mut rt);
    rt.state.mobile_tap_modifier(Modifier::Prefix, now);
    hold(&mut rt, 0.7);
    assert!(rt.find("which-key").is_some());
    back(&mut rt);
    assert!(rt.find("which-key").is_none());
    assert!(!rt.state.mobile().unwrap().keybar.active());
    assert!(rt.find("mobile-drawer").is_none());

    back(&mut rt);
    assert!(
        rt.find("mobile-drawer").is_some(),
        "only the terminal shows"
    );
}

#[test]
fn an_android_flick_coasts_at_its_measured_speed_however_the_frames_fall() {
    use herdr_frontend::mobile::Momentum;
    for every in [1, 2, 4, 100] {
        let (mut rt, _, _) = runtime_at("flick-frames", (402.0, 874.0));
        rt.state.mobile.as_mut().unwrap().momentum = Momentum::Android;
        close_drawer(&mut rt);
        let (x, y) = rt.find(&focused_pane_key(&rt)).unwrap();
        rt.state.mobile_finger(true);
        rt.touch(1, TouchPhase::Started, x, y, 0.0);
        for i in 1..=8 {
            rt.touch(
                1,
                TouchPhase::Moved,
                x,
                y + 30.0 * i as f32,
                0.012 * f64::from(i),
            );
            if i % every == 0 {
                rt.frame(1.0 / 60.0);
            }
        }
        rt.state.mobile_flung(2500.0);
        rt.touch(1, TouchPhase::Ended, x, y + 240.0, 0.1);
        rt.frame(1.0 / 60.0);
        let mobile = rt.state.mobile().unwrap();
        assert!(!mobile.keyboard, "a frame every {every} moves: not a tap");
        let speed = mobile.coast.as_ref().map_or(0.0, |c| c.velocity);
        assert!(
            (speed - 2500.0).abs() < 25.0,
            "a frame every {every} moves: {speed}"
        );

        rt.state.mobile_finger(true);
        assert_eq!(rt.state.mobile().unwrap().flung, None, "the next finger");
    }
}

#[test]
fn a_double_tap_latches_a_key_bar_modifier_however_the_frames_fall() {
    use TouchPhase::{Ended, Started};
    use herdr_frontend::mobile::{Hold, Modifier};
    for frames_after in [&[][..], &[0], &[1], &[2], &[0, 1, 2]] {
        let (mut rt, _, _) = runtime_at("latch-frames", (402.0, 874.0));
        close_drawer(&mut rt);
        let (x, y) = rt.find("keybar-ctrl").unwrap();
        for (i, phase) in [Started, Ended, Started, Ended].into_iter().enumerate() {
            rt.touch(9, phase, x, y, 0.03 * i as f64);
            if frames_after.contains(&i) {
                rt.frame(1.0 / 60.0);
            }
        }
        frames(&mut rt, 2);
        let hold = rt.state.mobile().unwrap().keybar.hold(Modifier::Ctrl);
        assert_eq!(hold, Hold::Latched, "frames after {frames_after:?}");
    }
}

#[test]
fn back_puts_a_touch_selection_away() {
    let (mut rt, _, _) = runtime_at("back-selection", (402.0, 874.0));
    close_drawer(&mut rt);
    let key = focused_pane_key(&rt);
    let (x, y) = rt.find(&key).unwrap();
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    hold(&mut rt, 0.8);
    rt.touch(1, TouchPhase::Ended, x, y, 0.9);
    frames(&mut rt, 2);
    assert!(rt.state.mobile().unwrap().selection.is_some());
    back(&mut rt);
    assert!(rt.state.mobile().unwrap().selection.is_none());
    assert!(rt.find("mobile-drawer").is_none());
}

#[test]
fn a_finger_on_the_drawers_empty_part_never_reaches_the_terminal_under_it() {
    for (name, size) in [
        ("drawer-empty-phone", (402.0, 874.0)),
        ("drawer-empty-pad", PAD_PORTRAIT),
    ] {
        let (mut rt, _, _) = runtime_at(name, size);
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        frames(&mut rt, 3);
        let pane = focused_pane_key(&rt);
        rt.update(|_: &mut State, tx| tx.focus(pane.clone(), false));
        frames(&mut rt, 2);
        assert_eq!(rt.presented_focus_key(), Some(pane.as_str()), "{name}");
        let at = (150.0, size.1 - 170.0);

        rt.touch(1, TouchPhase::Started, at.0, at.1, 0.0);
        rt.touch(1, TouchPhase::Ended, at.0, at.1, 0.05);
        frames(&mut rt, 2);
        assert!(!rt.state.mobile().unwrap().keyboard, "{name}: a tap");
        assert_eq!(
            rt.presented_focus_key(),
            Some(pane.as_str()),
            "{name}: a tap leaves the keys where they go"
        );

        swipe(&mut rt, 2, at, (0.0, -200.0));
        let mobile = rt.state.mobile().unwrap();
        assert!(!mobile.moved && mobile.coast.is_none(), "{name}: a swipe");

        rt.touch(3, TouchPhase::Started, at.0, at.1, 1.0);
        hold(&mut rt, 0.8);
        rt.touch(3, TouchPhase::Ended, at.0, at.1, 1.9);
        frames(&mut rt, 2);
        assert!(
            rt.state.mobile().unwrap().selection.is_none(),
            "{name}: a long press"
        );
        assert!(rt.find("mobile-drawer").is_some(), "{name}: still open");
    }
}

#[test]
fn the_drawer_closes_on_any_jump_pick_and_on_a_peek() {
    let (mut rt, _, _) = runtime_on("drawer-jump", (402.0, 520.0), fixtures::agents_core());
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 2);
    assert!(rt.find("mobile-drawer").is_some());
    rt.update(|s, tx| s.act(model::Action::Peek("t11".into()), tx));
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_none(), "a peek closed it");
    rt.update(|s, tx| s.act(model::Action::ClosePeek, tx));

    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 2);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    rt.key_with(
        KeyEvent {
            key: Key::Text(";".into()),
            mods: ctrl,
        },
        rune::PhysicalKeyCode::Semicolon,
        Some(';'),
    );
    frames(&mut rt, 2);
    assert!(matches!(
        rt.state.model.mode(),
        model::Mode::Popup(model::mode::PopupState::Jump(_))
    ));
    rt.key_with(
        KeyEvent {
            key: Key::Text("1".into()),
            mods: Mods::default(),
        },
        rune::PhysicalKeyCode::Digit1,
        Some('1'),
    );
    frames(&mut rt, 2);
    assert!(rt.find("sidebar").is_none(), "the jump pick closed it");

    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 2);
    for _ in 0..2 {
        rt.key_with(
            KeyEvent {
                key: Key::Text(";".into()),
                mods: ctrl,
            },
            rune::PhysicalKeyCode::Semicolon,
            Some(';'),
        );
        frames(&mut rt, 2);
    }
    assert!(!matches!(
        rt.state.model.mode(),
        model::Mode::Popup(model::mode::PopupState::Jump(_))
    ));
    assert!(
        rt.find("sidebar").is_some(),
        "leaving the jump bar isn't a pick"
    );
}

#[test]
fn the_sidebar_header_has_no_title_and_opens_spaces_and_the_native_settings() {
    use herdr_frontend::mobile::Request;
    let (mut rt, _, _) = runtime_at("header", PAD);
    assert!(rt.find("sidebar").is_some());
    assert!(
        rt.find("brand-title").is_none(),
        "no \"Agents\" title on iOS"
    );
    for key in [
        "ag-machines",
        "ag-sort",
        "mobile-spaces-button",
        "mobile-settings-button",
    ] {
        let (rect, _) = rt.presented(key).unwrap_or_else(|| panic!("no {key}"));
        assert!(rect[2] >= 44.0, "{key} is a finger's target: {rect:?}");
    }
    rt.state.take_mobile_requests();
    tap(&mut rt, "mobile-settings-button");
    assert!(matches!(
        &rt.state.take_mobile_requests()[..],
        [Request::OpenSettings]
    ));
    tap(&mut rt, "mobile-spaces-button");
    assert!(
        matches!(rt.state.model.mode(), model::Mode::Popup(_)),
        "the spaces open"
    );
}

#[test]
fn the_desktops_settings_and_machines_popups_open_the_native_settings_on_ios() {
    use herdr_frontend::mobile::Request;
    let (mut rt, _, _) = runtime_at("native-popups", PAD);
    rt.state.take_mobile_requests();
    rt.update(|s, tx| s.act(model::Action::Open(model::Popup::Settings), tx));
    frames(&mut rt, 2);
    assert!(!matches!(rt.state.model.mode(), model::Mode::Popup(_)));
    assert!(matches!(
        &rt.state.take_mobile_requests()[..],
        [Request::OpenSettings]
    ));
    rt.update(|s, tx| s.act(model::Action::Open(model::Popup::Machines), tx));
    frames(&mut rt, 2);
    assert!(!matches!(rt.state.model.mode(), model::Mode::Popup(_)));
    assert!(matches!(
        &rt.state.take_mobile_requests()[..],
        [Request::OpenMachines]
    ));
}

#[test]
fn spaces_float_in_the_middle_on_ipad_and_fill_the_iphone() {
    let (mut rt, _, _) = runtime_at("spaces-pad", PAD);
    rt.update(|s, tx| s.act(model::Action::Open(model::Popup::SpacePicker), tx));
    frames(&mut rt, 3);
    let boxed = |rt: &Runtime<State>| rt.presented("space-picker").expect("the spaces' box").0;
    let r = boxed(&rt);
    let centre = r[0] + r[2] / 2.0;
    assert!((centre - PAD.0 / 2.0).abs() < 2.0, "{r:?}");
    assert!(
        r[1] > 40.0,
        "in the middle, not hanging from the top: {r:?}"
    );
    let rows = rt.presented("space-rows").expect("the spaces' list").0;
    assert!(rows[3] > 0.0, "the list shows its rows: {rows:?}");

    let (mut rt, _, _) = runtime_at("spaces-phone", (402.0, 874.0));
    rt.set_safe_area([62.0, 0.0, 34.0, 0.0]);
    rt.update(|s, tx| s.act(model::Action::Open(model::Popup::SpacePicker), tx));
    frames(&mut rt, 3);
    let r = boxed(&rt);
    assert!(r[2] >= 400.0, "the iPhone's width: {r:?}");
    assert!(
        r[1] >= 62.0 && (r[1] + r[3] - (874.0 - 34.0)).abs() < 0.5,
        "inside the safe area, down to its bottom: {r:?}"
    );
    let list = rt.presented("space-rows").expect("the spaces' list").0;
    assert!(
        list[1] + list[3] > r[1] + r[3] - 30.0,
        "the list fills the box: {list:?} in {r:?}"
    );
    tap(&mut rt, "popup-done");
    assert!(!matches!(rt.state.model.mode(), model::Mode::Popup(_)));

    let (mut rt, _, _) = runtime_at("spaces-landscape", (874.0, 402.0));
    rt.set_safe_area([0.0, 62.0, 21.0, 62.0]);
    rt.set_keyboard_inset(250.0);
    rt.update(|s, tx| s.act(model::Action::Open(model::Popup::SpacePicker), tx));
    frames(&mut rt, 3);
    let r = boxed(&rt);
    assert!(
        (r[1] + r[3] - (402.0 - 250.0)).abs() < 0.5,
        "down to the keyboard, not behind it: {r:?}"
    );
}

#[test]
fn a_narrow_drawer_row_keeps_its_ticket_off_the_workers_chip() {
    let (mut rt, _, _) = runtime_on("drawer-chips", (300.0, 874.0), fixtures::agents_core());
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 3);
    let at = |rt: &Runtime<State>, end: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.path.ends_with(end) && !e.exiting)
            .unwrap_or_else(|| panic!("{end}"))
            .rect
    };
    let place = at(&rt, "ag-t12/body/line2/where");
    let ticket = at(&rt, "ag-t12/body/line2/where/ticket");
    let workers = at(&rt, "ag-t12/body/line2/workers");
    assert!(
        ticket[0] + ticket[2] <= workers[0] && ticket[0] + ticket[2] <= place[0] + place[2] + 0.5,
        "the ticket {ticket:?} stays in its place {place:?}, off the workers {workers:?}"
    );
}

#[test]
fn on_iphone_and_ipad_an_orchestrator_asking_shows_its_chip_and_toasts() {
    for (name, size) in [("asking-phone", (402.0, 874.0)), ("asking-pad", PAD)] {
        let (mut rt, fake, _) = runtime_on(name, size, fixtures::agents_core());
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        frames(&mut rt, 3);
        let t12 = fake.core().terminals["t12"].clone();
        fake.update(fixtures::asking(&t12, &[("q1", "Merge #21 now?")]));
        rt.state.settle();
        frames(&mut rt, 3);
        let chip: Vec<String> = rt
            .elements()
            .into_iter()
            .filter(|e| e.path.contains("ag-t12/body/line2/questions/") && !e.exiting)
            .filter_map(|e| e.text)
            .collect();
        assert_eq!(chip, ["? 1"], "{name}");
        let toast = &rt.state.toasts.shown.last().expect("a toast").toast;
        assert_eq!(
            (toast.title.as_str(), toast.body.as_str()),
            ("orchestrate asks you", "Merge #21 now?"),
            "{name}"
        );
    }
}

#[test]
fn a_tap_outside_the_sidebars_menus_closes_them() {
    let (mut rt, _, _) = runtime_on("menus-tap-away", PAD, fixtures::agents_core());
    for (button, popup) in [
        ("ag-sort", model::Popup::SortMenu),
        ("ag-machines", model::Popup::AgentMachines),
    ] {
        tap(&mut rt, button);
        assert!(
            matches!(rt.state.model.mode(), model::Mode::Popup(p) if p.popup() == Some(popup)),
            "{button} opens its menu: {:?}",
            rt.state.model.mode()
        );
        rt.touch(9, TouchPhase::Started, PAD.0 - 60.0, PAD.1 - 120.0, 0.0);
        rt.touch(9, TouchPhase::Ended, PAD.0 - 60.0, PAD.1 - 120.0, 0.05);
        frames(&mut rt, 2);
        assert!(
            !matches!(rt.state.model.mode(), model::Mode::Popup(_)),
            "a tap away closes {button}'s menu"
        );
    }
}

#[test]
fn on_iphone_the_key_bar_scrolls_its_keys_and_pins_the_keyboard_button() {
    use herdr_frontend::mobile::{Hold, Modifier};
    let phone = (402.0, 874.0);
    let (mut rt, _, _) = runtime_at("keybar-phone", phone);
    rt.set_safe_area([62.0, 0.0, 34.0, 0.0]);
    frames(&mut rt, 2);
    assert!(!rt.state.mobile().unwrap().keyboard);
    let bar = rt
        .presented("keybar")
        .expect("the key bar without the keyboard")
        .0;
    assert!(
        (bar[1] + bar[3] - (phone.1 - 34.0)).abs() < 0.5,
        "on the home indicator: {bar:?}"
    );
    let button = rt.presented("keybar-keyboard").unwrap().0;
    assert!(
        (button[0] + button[2] - phone.0).abs() < 8.0,
        "on the right: {button:?}"
    );
    assert_eq!(label(&rt, "keybar-keyboard"), "show keyboard");
    let tray = rt.presented("keybar-tray").unwrap().0;
    assert!((tray[1] + tray[3] - phone.1).abs() < 0.5, "{tray:?}");
    tap(&mut rt, "keybar-keyboard");
    assert!(rt.state.mobile().unwrap().keyboard);
    assert!(rt.state.wants_soft_keyboard(rt.presented_focus_key()));

    rt.set_keyboard_inset(336.0);
    frames(&mut rt, 2);
    assert_eq!(label(&rt, "keybar-keyboard"), "hide keyboard");
    for k in ["keybar-paste", "keybar-keyboard"] {
        assert!(no_text_under(&rt, k), "{k} is an icon");
    }
    let strip = rt.presented("keybar-keys").unwrap().0;
    let paste = rt.presented("keybar-paste").unwrap().0;
    let fixed = rt.presented("keybar-fixed").unwrap().0;
    assert!(
        paste[0] + paste[2] > strip[0] + strip[2],
        "paste starts off the strip: {paste:?} past {strip:?}"
    );
    assert!(
        strip[0] + strip[2] <= fixed[0] + 0.5,
        "the strip stops at the pinned button"
    );
    rt.state.take_mobile_requests();
    let y = strip[1] + strip[3] / 2.0;
    swipe(&mut rt, 7, (strip[0] + 240.0, y), (-220.0, 0.0));
    frames(&mut rt, 30);
    let moved = rt.presented("keybar-paste").unwrap().0;
    assert!(
        moved[0] < paste[0] - 50.0,
        "the keys scrolled: {paste:?} → {moved:?}"
    );
    assert!(
        moved[0] + moved[2] <= fixed[0] + 0.5,
        "paste in view: {moved:?}"
    );
    assert_eq!(
        rt.presented("keybar-fixed").unwrap().0,
        fixed,
        "the button stays put"
    );
    assert!(
        rt.state.take_mobile_requests().is_empty(),
        "the swipe sent no key"
    );
    for m in Modifier::ALL {
        assert_eq!(rt.state.mobile().unwrap().keybar.hold(m), Hold::Off);
    }

    tap(&mut rt, "keybar-keyboard");
    assert!(!rt.state.mobile().unwrap().keyboard);
    rt.set_keyboard_inset(0.0);
    frames(&mut rt, 2);
    assert!(
        rt.find("keybar").is_some(),
        "the bar stays without the keyboard"
    );
    tap(&mut rt, "keybar-paste");
    assert!(matches!(
        &rt.state.take_mobile_requests()[..],
        [herdr_frontend::mobile::Request::Paste(_)]
    ));
}

fn label(rt: &Runtime<State>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .and_then(|e| e.label)
        .unwrap_or_else(|| panic!("no label on {key}"))
}

fn no_text_under(rt: &Runtime<State>, key: &str) -> bool {
    let path = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
        .path;
    rt.elements()
        .into_iter()
        .filter(|e| e.path.starts_with(&path))
        .all(|e| e.text.as_deref().is_none_or(str::is_empty))
}

#[test]
fn with_the_keyboard_down_the_ipad_key_bar_runs_into_the_bottom_inset() {
    let (mut rt, _) = runtime("bottom-inset");
    rt.set_safe_area([24.0, 0.0, 20.0, 0.0]);
    frames(&mut rt, 2);
    let content = rt.presented("mobile-content").unwrap().0;
    let bar = rt.presented("keybar").unwrap().0;
    let tray = rt.presented("keybar-tray").unwrap().0;
    assert!(
        (content[1] + content[3] - tray[1]).abs() < 0.5,
        "down to the bar: {content:?} {tray:?}"
    );
    assert!((tray[1] + tray[3] - PAD.1).abs() < 0.5, "{tray:?}");
    assert!((bar[1] + bar[3] - (PAD.1 - 20.0)).abs() < 0.5, "{bar:?}");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let bar = rt.presented("keybar").unwrap().0;
    assert!((bar[1] + bar[3] - (PAD.1 - 300.0)).abs() < 0.5, "{bar:?}");
    assert_eq!(label(&rt, "keybar-keyboard"), "hide keyboard");
    assert!(no_text_under(&rt, "keybar-keyboard") && no_text_under(&rt, "keybar-paste"));
}

#[test]
fn a_long_press_selection_leaves_the_keyboard_up() {
    let (mut rt, _) = runtime("select-keyboard");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    assert!(rt.state.mobile().unwrap().keyboard);
    let (x, y) = rt.find(&key).unwrap();
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for _ in 0..50 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.touch(1, TouchPhase::Ended, x, y, 0.9);
    rt.state.settle();
    frames(&mut rt, 3);
    let mobile = rt.state.mobile().unwrap();
    assert!(mobile.selection.is_some(), "the long press selected");
    assert!(
        mobile.keyboard,
        "the keyboard stays up: only the keyboard button puts it away"
    );
    assert!(rt.state.wants_soft_keyboard(rt.presented_focus_key()));
}

#[test]
fn on_iphone_toasts_stand_in_the_top_right_below_the_header_and_clear_of_the_key_bar() {
    use model::{Level, Toast};
    let phone = (402.0, 874.0);
    let (mut rt, _, _) = runtime_at("toast-phone", phone);
    rt.set_safe_area([62.0, 0.0, 34.0, 0.0]);
    rt.update(|s, _| s.toast(Toast::new(Level::Success, "Copied", "hello")));
    frames(&mut rt, 2);
    let toasts = rt.presented("toasts").expect("the toast").0;
    let header = rt.presented("tabs").unwrap().0;
    assert!(header[1] >= 62.0, "{header:?}");
    assert!(
        (toasts[1] - (header[1] + header[3] + 16.0)).abs() < 0.5,
        "the toast {toasts:?} is 16 below the header {header:?}"
    );
    assert!(
        (toasts[0] + toasts[2] - (phone.0 - 16.0)).abs() < 0.5,
        "{toasts:?}"
    );
    let bar = rt.presented("keybar").unwrap().0;
    assert!(toasts[1] + toasts[3] <= bar[1], "{toasts:?} over {bar:?}");

    for i in 0..3 {
        rt.update(|s, _| s.toast(Toast::new(Level::Info, format!("{i}"), "")));
    }
    tap(&mut rt, "keybar-keyboard");
    rt.set_keyboard_inset(500.0);
    frames(&mut rt, 2);
    let toasts = rt.presented("toasts").unwrap().0;
    let bar = rt.presented("keybar").unwrap().0;
    assert!(toasts[1] + toasts[3] <= bar[1], "{toasts:?} over {bar:?}");
    let newest = rt.state.toasts.shown.last().unwrap().id;
    let oldest = rt.state.toasts.shown[0].id;
    assert!(
        rt.presented(&format!("toast-{newest}")).is_some(),
        "the newest shows"
    );
    assert!(
        rt.presented(&format!("toast-{oldest}")).is_none(),
        "the oldest gives way to the key bar"
    );
}

fn strip_scrolled(rt: &Runtime<State>) -> f32 {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("tab-pills"))
        .expect("the pills")
        .scrolled[0]
}

fn shown_tab(rt: &Runtime<State>) -> String {
    rt.state.model.shown_tab().expect("a shown tab").id.clone()
}

fn drag_still(rt: &mut Runtime<State>, from: (f32, f32), by: f32) {
    touch_now(rt, 7, TouchPhase::Started, from.0, from.1);
    for i in 1..=4 {
        let x = from.0 + by * i as f32 / 4.0;
        touch_now(rt, 7, TouchPhase::Moved, x, from.1);
    }
    frames(rt, 1);
    hold(rt, 0.2);
    touch_now(rt, 7, TouchPhase::Ended, from.0 + by, from.1);
    frames(rt, 2);
}

#[test]
fn a_finger_swipe_scrolls_the_tab_strip_and_the_sidebar_button_stays() {
    for (name, size) in [("strip-pad", PAD), ("strip-phone", (402.0, 874.0))] {
        let (mut rt, _, _) = runtime_on(name, size, fixtures::many_tabs_core());
        rt.update(|s, tx| s.mobile_sidebar(false, tx));
        frames(&mut rt, 2);
        assert!(rt.find("mobile-drawer").is_none());
        let button = rt.presented("mobile-sidebar-button").expect("the button").0;
        let strip = rt.presented("tab-scroll").expect("the strip").0;
        assert!(
            strip[0] >= button[0] + button[2],
            "{name}: the button is before the strip"
        );
        let (x, y) = rt.find("tab-tb-02").unwrap();
        drag_still(&mut rt, (x, y), -120.0);
        let after = strip_scrolled(&rt);
        assert!(after > 100.0, "{name}: from a pill, {after}");
        assert_eq!(shown_tab(&rt), "tb-01", "{name}: the swipe shows no tab");
        assert!(
            !matches!(rt.state.model.mode(), model::Mode::Popup(_)),
            "{name}: and opens no menu"
        );
        assert_eq!(
            rt.presented("mobile-sidebar-button").unwrap().0,
            button,
            "{name}: the button stays"
        );
        let gap = |rt: &Runtime<State>| {
            (1..=20)
                .map(|i| rt.presented(&format!("tab-tb-{i:02}")).unwrap().0)
                .map(|a| (a[0] + a[2] + 1.5, a[1] + a[3] / 2.0))
                .find(|&(x, _)| x > strip[0] + 20.0 && x < strip[0] + strip[2] - 20.0)
                .expect("a gap in view")
        };
        let from = gap(&rt);
        drag_still(&mut rt, from, 60.0);
        assert!(strip_scrolled(&rt) < after - 50.0, "{name}: between pills");
        let from = gap(&rt);
        drag_still(&mut rt, from, -150.0);
        let cut = (1..=20)
            .map(|i| format!("tab-tb-{i:02}"))
            .find(|k| {
                let r = rt.presented(k).unwrap().0;
                r[0] < strip[0] && r[0] + r[2] > strip[0] + 12.0
            })
            .unwrap_or_else(|| panic!("{name}: a pill cut off at the start"));
        let r = rt.presented(&cut).unwrap().0;
        let (tx, ty) = (strip[0] + 6.0, r[1] + r[3] / 2.0);
        rt.touch(8, TouchPhase::Started, tx, ty, 1.0);
        rt.touch(8, TouchPhase::Ended, tx, ty, 1.05);
        frames(&mut rt, 1);
        assert_eq!(
            format!("tab-{}", shown_tab(&rt)),
            cut,
            "{name}: the tap shows it"
        );
        let r = rt.presented(&cut).unwrap().0;
        assert!(r[0] >= strip[0] - 0.5, "{name}: whole, {r:?}");
    }
}

fn tab_order(fake: &herdr_frontend::link::Fake) -> Vec<String> {
    let doc = fake.core().docs[&None].0.clone();
    doc["spaces"][0]["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect()
}

pub(crate) fn hold(rt: &mut Runtime<State>, seconds: f32) {
    for _ in 0..(seconds * 60.0).ceil() as usize {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn a_double_tap_on_a_pill_renames_and_a_hold_let_go_opens_the_tab_menu() {
    let (mut rt, _, _) = runtime_on("pill-taps", PAD, fixtures::many_tabs_core());
    let (x, y) = rt.find("tab-tb-02").unwrap();
    for (i, t) in [(1, 0.0), (2, 0.15)] {
        rt.touch(i, TouchPhase::Started, x, y, t);
        rt.touch(i, TouchPhase::Ended, x, y, t + 0.05);
        frames(&mut rt, 1);
    }
    frames(&mut rt, 1);
    assert!(matches!(
        rt.state.model.mode(),
        model::Mode::Popup(model::PopupState::Prompt(p))
            if p.rename == model::mode::Rename::Tab("tb-02".into())
    ));
    rt.state
        .step(0.0, model::Action::Popup(model::PopupAction::Close));
    frames(&mut rt, 1);
    let (x, y) = rt.find("tab-tb-03").unwrap();
    rt.touch(3, TouchPhase::Started, x, y, 2.0);
    hold(&mut rt, 0.3);
    assert!(
        !matches!(rt.state.model.mode(), model::Mode::Popup(_)),
        "not while it's held"
    );
    hold(&mut rt, 0.3);
    rt.touch(3, TouchPhase::Ended, x, y, 2.8);
    frames(&mut rt, 2);
    assert!(matches!(
        rt.state.model.mode(),
        model::Mode::Popup(model::PopupState::Menu(m))
            if m.target == model::MenuTarget::Tab("tb-03".into())
    ));
    assert_eq!(rt.state.menu_at, Some((x, y)), "where the finger was");
    assert_eq!(
        shown_tab(&rt),
        "tb-02",
        "the double tap's; a hold shows none"
    );
}

#[test]
fn a_hold_then_a_drag_on_a_pill_moves_the_tab() {
    let (mut rt, fake, _) = runtime_on("pill-drag", PAD, fixtures::many_tabs_core());
    let (x0, y0) = rt.find("tab-tb-02").unwrap();
    let (x1, y1) = rt.find("tab-tb-04").unwrap();
    rt.touch(1, TouchPhase::Started, x0, y0, 0.0);
    hold(&mut rt, 0.6);
    for i in 1..=6 {
        let t = i as f32 / 6.0;
        rt.touch(
            1,
            TouchPhase::Moved,
            x0 + (x1 - x0) * t,
            y0 + (y1 - y0) * t,
            0.6 + 0.02 * f64::from(i),
        );
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(
        strip_scrolled(&rt),
        0.0,
        "a held tab drags, the strip stays"
    );
    rt.touch(1, TouchPhase::Ended, x1, y1, 0.8);
    frames(&mut rt, 3);
    rt.state.settle();
    let order = tab_order(&fake);
    assert_eq!(
        &order[..4],
        ["tb-01", "tb-03", "tb-04", "tb-02"],
        "tb-04's place"
    );
    assert_eq!(shown_tab(&rt), "tb-01", "moving shows nothing new");
    assert!(
        !matches!(rt.state.model.mode(), model::Mode::Popup(_)),
        "and opens no menu"
    );
    let (x, y) = rt.find("tab-tb-03").unwrap();
    rt.touch(2, TouchPhase::Started, x, y, 2.0);
    hold(&mut rt, 0.6);
    rt.touch(2, TouchPhase::Moved, x, y + 300.0, 2.7);
    rt.frame(1.0 / 60.0);
    rt.touch(2, TouchPhase::Ended, x, y + 300.0, 2.8);
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(tab_order(&fake), order);
}

#[test]
fn the_ipad_pointer_drags_a_tab_to_another_place_as_on_the_desktop() {
    let (mut rt, fake, _) = runtime_on("pill-pointer", PAD, fixtures::many_tabs_core());
    let (x0, y0) = rt.find("tab-tb-02").unwrap();
    let (x1, y1) = rt.find("tab-tb-04").unwrap();
    rt.state.mobile_finger(false);
    rt.pointer_move(x0, y0);
    rt.pointer_down(x0, y0);
    rt.frame(1.0 / 60.0);
    for i in 1..=6 {
        let t = i as f32 / 6.0;
        rt.pointer_move(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(x1, y1);
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(&tab_order(&fake)[..4], ["tb-01", "tb-03", "tb-04", "tb-02"]);
    let (x, y) = rt.find("tab-tb-05").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    frames(&mut rt, 2);
    assert_eq!(shown_tab(&rt), "tb-05");
}

fn clock(rt: &mut Runtime<State>) -> f64 {
    let mut now = 0.0;
    rt.update(|_, tx| now = tx.clock());
    now
}

pub(crate) fn touch_now(rt: &mut Runtime<State>, id: u64, phase: TouchPhase, x: f32, y: f32) {
    let t = clock(rt);
    rt.touch(id, phase, x, y, t);
}

fn fling(rt: &mut Runtime<State>, id: u64, from: (f32, f32), by: f32) -> (f32, f32) {
    let t = clock(rt);
    rt.touch(id, TouchPhase::Started, from.0, from.1, t);
    rt.frame(1.0 / 60.0);
    for i in 1..=6 {
        let x = from.0 + by * i as f32 / 6.0;
        touch_now(rt, id, TouchPhase::Moved, x, from.1);
        rt.frame(1.0 / 60.0);
    }
    let lifted = strip_scrolled(rt);
    touch_now(rt, id, TouchPhase::Ended, from.0 + by, from.1);
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
    (lifted, strip_scrolled(rt))
}

#[test]
fn a_swipe_flings_the_strip_on_alike_from_a_pill_or_between_two() {
    let (mut rt, _, _) = runtime_on("strip-fling", PAD, fixtures::many_tabs_core());
    let strip = rt.presented("tab-scroll").expect("the strip").0;
    let y = strip[1] + strip[3] / 2.0;
    let gap = {
        let a = rt.presented("tab-tb-03").unwrap().0;
        a[0] + a[2] + 1.5
    };
    let (lifted, rest) = fling(&mut rt, 1, (gap, y), -120.0);
    assert!(
        rest > lifted + 20.0,
        "between pills it coasts on: {lifted} then {rest}"
    );
    rt.update(|s, tx| {
        s.wheel.scroll_to(
            herdr_frontend::view::tabs::SCROLL,
            herdr_frontend::view::wheel::Axis::X,
            0.0,
            tx,
        );
    });
    frames(&mut rt, 2);
    assert_eq!(strip_scrolled(&rt), 0.0);
    let on = rt.presented("tab-tb-04").unwrap().0;
    let (pill_lifted, pill_rest) = fling(&mut rt, 2, (on[0] + 6.0, y), -120.0);
    assert!(
        pill_rest > pill_lifted + 20.0,
        "from a pill it coasts on too: {pill_lifted} then {pill_rest}"
    );
    assert!(
        (pill_rest - rest).abs() <= 0.05 * rest,
        "to the same place: {pill_rest} from a pill, {rest} between"
    );
    assert_eq!(shown_tab(&rt), "tb-01", "a swipe shows no tab");

    rt.update(|s, tx| {
        s.wheel.scroll_to(
            herdr_frontend::view::tabs::SCROLL,
            herdr_frontend::view::wheel::Axis::X,
            0.0,
            tx,
        );
    });
    frames(&mut rt, 2);
    let t = clock(&mut rt);
    let x = on[0] + 6.0;
    rt.touch(3, TouchPhase::Started, x, y, t);
    rt.frame(1.0 / 60.0);
    for i in 1..=6 {
        touch_now(&mut rt, 3, TouchPhase::Moved, x - 20.0 * i as f32, y);
        rt.frame(1.0 / 60.0);
    }
    touch_now(&mut rt, 3, TouchPhase::Ended, x - 120.0, y);
    for _ in 0..5 {
        rt.frame(1.0 / 60.0);
    }
    let (cx, cy) = rt.find("tab-scroll").unwrap();
    touch_now(&mut rt, 4, TouchPhase::Started, cx, cy);
    rt.frame(1.0 / 60.0);
    let caught = strip_scrolled(&rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(strip_scrolled(&rt), caught, "caught where it was");
    touch_now(&mut rt, 4, TouchPhase::Ended, cx, cy);
    frames(&mut rt, 2);
}

#[test]
fn every_terminal_is_on_another_machine_so_a_pasted_file_is_sent_there() {
    use herdr_frontend::link::Upload;
    let (mut rt, fake, _) = runtime_with_core("send");
    let content = rune::ClipboardContent::default().with_files([PathBuf::from("/tmp/shot.png")]);
    rt.update(|s: &mut State, _| {
        assert!(!s.on_this_device("t1"));
        s.paste_content("t1", &content);
    });
    frames(&mut rt, 3);
    assert_eq!(
        fake.core().puts,
        [(
            "t1".to_owned(),
            vec![Upload::File(PathBuf::from("/tmp/shot.png"))]
        )]
    );
    let png = rune::ClipboardImage::from_rgba(1, 1, &[255, 0, 0, 255]).unwrap();
    rt.update(|s: &mut State, _| {
        s.paste_content("t1", &rune::ClipboardContent::default().with_image(png))
    });
    frames(&mut rt, 3);
    assert_eq!(fake.core().puts.len(), 2);
}

#[test]
fn what_the_host_read_from_the_clipboard_is_sent_and_its_paths_pasted() {
    use herdr_frontend::link::Upload;
    use herdr_frontend::mobile::Request;
    use model::{Action, TerminalAction};
    let (mut rt, fake, _) = runtime_with_core("ios-send");
    rt.update(|s: &mut State, tx| {
        s.step(tx.clock(), Action::Terminal(TerminalAction::PasteImage));
    });
    frames(&mut rt, 1);
    let address = match &rt.state.take_mobile_requests()[..] {
        [Request::PasteImage(address)] => address.clone(),
        other => panic!("{other:?}"),
    };
    let photo = Upload::Bytes {
        name: "IMG_0042.jpg".into(),
        data: vec![1, 2, 3].into(),
    };
    rt.update(|s: &mut State, tx| s.mobile_send(&address, vec![photo.clone()], tx));
    frames(&mut rt, 3);
    assert_eq!(fake.core().puts, [(address.clone(), vec![photo])]);
    let typed: Vec<u8> = fake
        .sent_to(&address)
        .iter()
        .filter_map(|o| match o {
            herdr_frontend::link::Out::Input(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    let typed = String::from_utf8(typed).unwrap();
    assert!(typed.contains("/there/IMG_0042.jpg "), "{typed:?}");
}

#[test]
fn going_to_the_background_ends_an_upload_under_way_and_says_so() {
    use herdr_frontend::link::Upload;
    let (mut rt, fake, _) = runtime_with_core("send-background");
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "shot.png".into(),
        data: vec![7u8; 2 << 20].into(),
    };
    rt.update(|s: &mut State, tx| s.mobile_send("t1", vec![upload], tx));
    frames(&mut rt, 40);
    let titles = |rt: &Runtime<State>| -> Vec<(String, String)> {
        rt.state
            .toasts
            .shown
            .iter()
            .map(|t| (t.toast.title.clone(), t.toast.body.clone()))
            .collect()
    };
    assert_eq!(
        titles(&rt),
        [(
            "Sending shot.png to MacBook".to_owned(),
            "1.0 of 2.0 MB".to_owned()
        )]
    );
    rt.state.disconnect("in the background");
    rt.invalidate();
    rt.frame(30.0);
    frames(&mut rt, 2);
    assert_eq!(
        titles(&rt),
        [(
            "Couldn't send shot.png to MacBook".to_owned(),
            "The app went to the background before it was sent".to_owned()
        )]
    );
}

fn typed_and_focus(
    fake: &herdr_frontend::link::Fake,
    address: &str,
    from: usize,
) -> (String, Vec<bool>) {
    use herdr_frontend::link::Out;
    let mut typed = Vec::new();
    let mut focus = Vec::new();
    for out in &fake.sent_to(address)[from..] {
        match out {
            Out::Input(bytes) => typed.extend_from_slice(bytes),
            Out::Focus(gained) => focus.push(*gained),
            _ => {}
        }
    }
    (String::from_utf8_lossy(&typed).into_owned(), focus)
}

#[test]
fn a_quick_switch_detaches_the_panes_and_reattaches_them_at_their_size_over_the_same_core() {
    let (mut rt, fake, _) = runtime_with_core("quick-switch");
    rt.update(|s: &mut State, tx| State::on_focus(s, true, tx));
    frames(&mut rt, 3);
    rt.state.settle();
    let attached: Vec<String> = rt
        .state
        .viewers
        .iter()
        .filter(|(_, v)| v.attach == herdr_frontend::state::Attach::Attached)
        .map(|(a, _)| a.clone())
        .collect();
    assert!(attached.contains(&"t1".to_owned()), "{attached:?}");
    let (_, focus) = typed_and_focus(&fake, "t1", 0);
    assert_eq!(focus.last(), Some(&true));
    let sent_before = fake.sent_to("t1").len();
    let attaches_before = fake.core().attaches.len();

    rt.update(|s: &mut State, tx| State::on_focus(s, false, tx));
    rt.state.pause();
    let mut detached = fake.core().detached.clone();
    detached.sort();
    let mut want = attached.clone();
    want.sort();
    assert_eq!(detached, want);
    let (_, focus) = typed_and_focus(&fake, "t1", sent_before);
    assert_eq!(focus, [false]);
    frames(&mut rt, 5);
    assert_eq!(
        fake.core().attaches.len(),
        attaches_before,
        "none attaches while away"
    );

    rt.state.resume();
    rt.update(|s: &mut State, tx| State::on_focus(s, true, tx));
    frames(&mut rt, 3);
    rt.state.settle();
    let core = fake.core();
    let again: Vec<&str> = core.attaches[attaches_before..]
        .iter()
        .map(|a| a.terminal.as_str())
        .collect();
    assert_eq!(again.len(), attached.len(), "{again:?}");
    for attach in &core.attaches[attaches_before..] {
        let snapshot = &rt.state.viewers[&attach.terminal]
            .pane
            .as_ref()
            .unwrap()
            .snapshot;
        assert_eq!((attach.cols, attach.rows), (snapshot.cols, snapshot.rows));
        assert!(!attach.resumed, "it takes the size as it attaches");
    }
    drop(core);
    assert_eq!(rt.state.status, herdr_frontend::state::Status::Connected);
    let (_, focus) = typed_and_focus(&fake, "t1", sent_before);
    assert_eq!(focus.last(), Some(&true), "the pane in use has focus again");
}

fn attached_since(fake: &herdr_frontend::link::Fake, from: usize) -> Vec<String> {
    let core = fake.core();
    let mut attached: Vec<String> = core.attaches[from..]
        .iter()
        .map(|a| a.terminal.clone())
        .collect();
    attached.sort();
    attached
}

#[test]
fn coming_back_attaches_only_what_is_on_screen_and_a_hidden_tab_once_it_shows() {
    let (mut rt, fake, _) = runtime_with_core("on-screen");
    let show = |rt: &mut Runtime<State>, tab: &str| {
        rt.state.step(0.0, model::Action::ShowTab(tab.into()));
        frames(rt, 2);
        rt.state.settle();
    };
    show(&mut rt, "tb-logs");
    show(&mut rt, "tb-work");
    let work = ["t1", "t2", "t3"];
    let mut from = fake.core().attaches.len();
    for reconnects in [false, true] {
        if reconnects {
            fake.drop_connection();
        } else {
            rt.state.pause();
            frames(&mut rt, 2);
            rt.state.resume();
        }
        frames(&mut rt, 3);
        rt.state.settle();
        assert_eq!(
            attached_since(&fake, from),
            work,
            "reconnects: {reconnects}"
        );
        from = fake.core().attaches.len();
        show(&mut rt, "tb-logs");
        assert_eq!(attached_since(&fake, from), ["t4"]);
        show(&mut rt, "tb-work");
        from = fake.core().attaches.len();
    }
}

#[test]
fn letters_typed_into_a_tab_before_it_attaches_reach_it() {
    for leaves in [false, true] {
        let (mut rt, fake, _) = runtime_with_core("on-screen-typed");
        let show = |rt: &mut Runtime<State>, tab: &str| {
            rt.state.step(0.0, model::Action::ShowTab(tab.into()));
            frames(rt, 3);
        };
        show(&mut rt, "tb-logs");
        show(&mut rt, "tb-work");
        rt.state.pause();
        frames(&mut rt, 2);
        rt.state.resume();
        frames(&mut rt, 3);
        rt.state.settle();

        fake.core().hold_attaches = true;
        show(&mut rt, "tb-logs");
        let from = fake.sent_to("t4").len();
        for c in "lost".chars() {
            rt.key(KeyEvent {
                key: Key::Text(c.to_string()),
                mods: Mods::default(),
            });
        }
        frames(&mut rt, 3);
        rt.state.settle();
        assert_eq!(typed_and_focus(&fake, "t4", from).0, "");
        if leaves {
            show(&mut rt, "tb-work");
        }
        fake.core().finish_attaches();
        frames(&mut rt, 3);
        rt.state.settle();
        assert_eq!(
            typed_and_focus(&fake, "t4", from).0,
            "lost",
            "leaves: {leaves}"
        );
    }
}

#[test]
fn an_upload_to_a_tab_left_hidden_still_pastes_after_coming_back() {
    use herdr_frontend::link::Upload;
    let (mut rt, fake, _) = runtime_with_core("on-screen-send");
    rt.state.step(0.0, model::Action::ShowTab("tb-logs".into()));
    frames(&mut rt, 2);
    rt.state.settle();
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "shot.png".into(),
        data: vec![7u8; 1 << 10].into(),
    };
    rt.update(|s: &mut State, tx| s.mobile_send("t4", vec![upload], tx));
    rt.state.step(0.0, model::Action::ShowTab("tb-work".into()));
    frames(&mut rt, 2);
    rt.state.pause();
    frames(&mut rt, 2);
    rt.state.resume();
    frames(&mut rt, 2);
    rt.state.settle();
    let from = fake.sent_to("t4").len();
    fake.core().finish_puts();
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    let (typed, _) = typed_and_focus(&fake, "t4", from);
    assert!(typed.contains("/there/shot.png"), "{typed:?}");
}

#[test]
fn an_upload_carries_on_through_a_quick_switch_and_its_paths_paste_once_back() {
    use herdr_frontend::link::Upload;
    let (mut rt, fake, _) = runtime_with_core("quick-switch-send");
    fake.output("t1", b"\x1b[?2004h");
    frames(&mut rt, 3);
    rt.state.settle();
    let repaint = String::from_utf8_lossy(&fake.core().screens["t1"]).replace("\x1b[?2004h", "");
    fake.core()
        .screens
        .insert("t1".into(), repaint.into_bytes());
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "shot.png".into(),
        data: vec![7u8; 2 << 20].into(),
    };
    rt.update(|s: &mut State, tx| s.mobile_send("t1", vec![upload], tx));
    frames(&mut rt, 40);
    let from = fake.sent_to("t1").len();
    rt.state.pause();
    fake.core().finish_puts();
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(typed_and_focus(&fake, "t1", from).0, "");
    rt.state.resume();
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    let (typed, _) = typed_and_focus(&fake, "t1", from);
    assert!(
        typed.contains("\x1b[200~/there/shot.png \x1b[201~"),
        "{typed:?}"
    );
    let from = fake.sent_to("t1").len();
    rt.update(|s: &mut State, tx| s.mobile_pasted("t1", "later", tx));
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    assert_eq!(typed_and_focus(&fake, "t1", from).0, "later");
    assert!(
        rt.state.toasts.shown.is_empty(),
        "{:?}",
        rt.state
            .toasts
            .shown
            .iter()
            .map(|t| &t.toast.title)
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_background_task_running_out_lets_the_kept_core_go() {
    use herdr_frontend::link::Upload;
    let (mut rt, fake, _) = runtime_with_core("quick-switch-expire");
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "shot.png".into(),
        data: vec![7u8; 2 << 20].into(),
    };
    rt.update(|s: &mut State, tx| s.mobile_send("t1", vec![upload], tx));
    frames(&mut rt, 40);
    rt.state.pause();
    rt.state.disconnect("in the background");
    let attaches_before = fake.core().attaches.len();
    let again = fixtures::demo_core();
    rt.state.connect(Box::new(again.clone()));
    rt.state.resume();
    rt.invalidate();
    rt.frame(30.0);
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(fake.core().attaches.len(), attaches_before);
    assert!(again.core().attaches.iter().any(|a| a.terminal == "t1"));
    let titles: Vec<String> = rt
        .state
        .toasts
        .shown
        .iter()
        .map(|t| t.toast.title.clone())
        .collect();
    assert_eq!(titles, ["Couldn't send shot.png to MacBook"]);
}

#[test]
fn a_network_change_goes_to_the_core_link() {
    let (mut rt, fake, _) = runtime_with_core("network-change");
    rt.state.network_changed();
    assert_eq!(fake.core().network_changes, 1);
}

fn send_presses(rt: &mut Runtime<State>, presses: Vec<herdr_frontend::mobile::Press>) {
    use rune::PhysicalKeyCode as P;
    for press in presses {
        let physical = match (&press.event.key, press.base) {
            (_, Some('a')) => Some(P::KeyA),
            (_, Some(';')) => Some(P::Semicolon),
            (Key::End, _) => Some(P::End),
            (Key::Left, _) => Some(P::ArrowLeft),
            (Key::Up, _) => Some(P::ArrowUp),
            (Key::Tab, _) => Some(P::Tab),
            (Key::Enter, _) => Some(P::Enter),
            _ => None,
        };
        match physical {
            Some(code) => rt.key_with(press.event, code, press.base),
            None => rt.key(press.event),
        }
        rt.frame(1.0 / 60.0);
    }
}

fn tap_bar_key(rt: &mut Runtime<State>, key: &str) {
    use herdr_frontend::mobile::Request;
    rt.state.take_mobile_requests();
    tap(rt, key);
    let presses = rt
        .state
        .take_mobile_requests()
        .into_iter()
        .flat_map(|r| match r {
            Request::Keys(presses) => presses,
            other => panic!("{other:?}"),
        })
        .collect();
    send_presses(rt, presses);
}

fn soft_type(rt: &mut Runtime<State>, key: Key) {
    let presses = rt.state.mobile_typed(KeyEvent {
        key,
        mods: Mods::default(),
    });
    send_presses(rt, presses);
}

#[test]
fn the_key_bars_shift_and_end_send_what_the_desktop_does() {
    use herdr_frontend::mobile::{Hold, Modifier};
    let (mut rt, fake, _) = runtime_with_core("keybar-shift-end");
    let key = focused_pane_key(&rt);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    tap(&mut rt, &key);
    let pane = rt.state.model.focused_pane().unwrap();
    let address = rt
        .state
        .model
        .world()
        .address_of(&pane)
        .expect("its terminal")
        .to_owned();

    let x = |k: &str| rt.presented(k).unwrap_or_else(|| panic!("no {k}")).0[0];
    assert!(x("keybar-tab") < x("keybar-shift"));
    assert!(x("keybar-shift") < x("keybar-end"));
    assert!(x("keybar-end") < x("keybar-left"));
    assert!(x("keybar-left") < x("keybar-up"));
    assert!(x("keybar-up") < x("keybar-down"));
    assert!(x("keybar-down") < x("keybar-right"));
    assert_eq!(label(&rt, "keybar-shift"), "shift");
    assert_eq!(label(&rt, "keybar-end"), "end");

    fake.output(&address, b"\x1bc$ ");
    frames(&mut rt, 3);
    let sent = |rt: &mut Runtime<State>, f: &dyn Fn(&mut Runtime<State>)| {
        let from = fake.sent_to(&address).len();
        f(rt);
        typed_and_focus(&fake, &address, from).0
    };
    assert_eq!(sent(&mut rt, &|rt| tap_bar_key(rt, "keybar-end")), "\x1b[F");
    let shifted = |k: &'static str| {
        move |rt: &mut Runtime<State>| {
            tap(rt, "keybar-shift");
            tap_bar_key(rt, k);
        }
    };
    assert_eq!(sent(&mut rt, &shifted("keybar-end")), "\x1b[1;2F");
    assert_eq!(sent(&mut rt, &shifted("keybar-left")), "\x1b[1;2D");
    assert_eq!(sent(&mut rt, &shifted("keybar-tab")), "\x1b[Z");
    assert_eq!(
        rt.state.mobile().unwrap().keybar.hold(Modifier::Shift),
        Hold::Off,
        "once is spent"
    );
    let typed_shifted = |k: &'static str| {
        move |rt: &mut Runtime<State>| {
            tap(rt, "keybar-shift");
            soft_type(rt, Key::Text(k.into()));
        }
    };
    assert_eq!(sent(&mut rt, &typed_shifted("a")), "A");
    assert_eq!(sent(&mut rt, &typed_shifted(";")), ":");
    let with = |m: Modifier, k: &'static str| {
        move |rt: &mut Runtime<State>| {
            tap(rt, "keybar-shift");
            tap(rt, m.key());
            tap_bar_key(rt, k);
        }
    };
    assert_eq!(
        sent(&mut rt, &with(Modifier::Ctrl, "keybar-up")),
        "\x1b[1;6A"
    );
    assert_eq!(
        sent(&mut rt, &with(Modifier::Option, "keybar-end")),
        "\x1b[1;4F"
    );
    tap(&mut rt, "keybar-shift");
    tap(&mut rt, "keybar-shift");
    assert_eq!(
        rt.state.mobile().unwrap().keybar.hold(Modifier::Shift),
        Hold::Latched
    );
    let latched = sent(&mut rt, &|rt| {
        tap_bar_key(rt, "keybar-left");
        tap_bar_key(rt, "keybar-left");
        soft_type(rt, Key::Text("a".into()));
    });
    assert_eq!(latched, "\x1b[1;2D\x1b[1;2DA");
    tap(&mut rt, "keybar-shift");
    assert_eq!(
        sent(&mut rt, &|rt| tap_bar_key(rt, "keybar-left")),
        "\x1b[D"
    );

    fake.output(&address, b"\x1b[>11u");
    frames(&mut rt, 3);
    let shifted_return = |rt: &mut Runtime<State>| {
        tap(rt, "keybar-shift");
        soft_type(rt, Key::Enter);
    };
    assert_eq!(sent(&mut rt, &shifted_return), "\x1b[13;2u");
    assert_eq!(
        sent(&mut rt, &|rt| soft_type(rt, Key::Text("A".into()))),
        "\x1b[97;2u"
    );
    assert_eq!(
        sent(&mut rt, &|rt| soft_type(rt, Key::Text(":".into()))),
        "\x1b[59;2u"
    );
    assert_eq!(sent(&mut rt, &shifted("keybar-end")), "\x1b[1;2:1F");
}

#[test]
fn on_an_ipad_mini_in_portrait_the_key_bar_scrolls_under_the_pinned_keyboard_button() {
    let mini = (744.0, 1133.0);
    let (mut rt, _, _) = runtime_at("keybar-mini", mini);
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let strip = rt.presented("keybar-keys").unwrap().0;
    let fixed = rt.presented("keybar-fixed").unwrap().0;
    let button = rt.presented("keybar-keyboard").unwrap().0;
    assert!(
        (button[0] + button[2] - mini.0).abs() < 8.0,
        "on the right: {button:?}"
    );
    assert!(
        strip[0] + strip[2] <= fixed[0] + 0.5,
        "the strip stops at the button"
    );
    assert!(rt.find("keybar-hide").is_none());
    let path = |k: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(k))
            .unwrap_or_else(|| panic!("no {k}"))
            .path
    };
    let scrolls = path("keybar-keys");
    for k in [
        "keybar-esc",
        "keybar-shift",
        "keybar-end",
        "keybar-paste",
        "keybar-share",
    ] {
        assert!(path(k).starts_with(&scrolls), "{k} scrolls");
    }
    assert!(
        !path("keybar-keyboard").starts_with(&scrolls),
        "the button doesn't"
    );
    let x = |k: &str| rt.presented(k).unwrap().0[0];
    assert!(x("keybar-right") < x("keybar-paste") && x("keybar-paste") < x("keybar-share"));
}

#[test]
fn a_hardware_keyboard_hides_the_key_bar_until_it_goes_away() {
    for (name, size, inset) in [
        ("hardware-pad", PAD, 300.0),
        ("hardware-phone", (402.0, 874.0), 336.0),
    ] {
        let (mut rt, _, _) = runtime_at(name, size);
        if rt.state.mobile_drawer() {
            rt.update(|s, tx| s.mobile_sidebar(false, tx));
            frames(&mut rt, 2);
        }
        let key = focused_pane_key(&rt);
        for keyboard in [false, true] {
            if keyboard {
                tap(&mut rt, &key);
                rt.set_keyboard_inset(inset);
                frames(&mut rt, 2);
            }
            assert!(rt.find("keybar").is_some(), "{name}: the bar");
            let with_bar = rt.presented(&key).unwrap().0;

            rt.state.mobile_hardware_keyboard(true);
            frames(&mut rt, 2);
            assert!(rt.find("keybar").is_none(), "{name}: hidden");
            let without = rt.presented(&key).unwrap().0;
            let bottom = |r: [f32; 4]| r[1] + r[3];
            assert!(
                (bottom(without) - bottom(with_bar) - herdr_frontend::mobile::view::KEYBAR).abs()
                    < 1.0,
                "{name}: the terminal gets the bar's rows: {with_bar:?} → {without:?}"
            );
            assert_eq!(rt.state.mobile().unwrap().keyboard, keyboard, "{name}");

            rt.state.mobile_hardware_keyboard(false);
            frames(&mut rt, 2);
            assert!(rt.find("keybar").is_some(), "{name}: back");
            assert_eq!(
                label(&rt, "keybar-keyboard"),
                if keyboard {
                    "hide keyboard"
                } else {
                    "show keyboard"
                },
                "{name}: as it was"
            );
            assert_eq!(
                rt.state.wants_soft_keyboard(rt.presented_focus_key()),
                keyboard,
                "{name}"
            );
        }
    }
}

fn t1_cell(rt: &Runtime<State>, col: u16, row: u16) -> (f32, f32) {
    let grid = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains("pane-pn-1/"))
        .expect("t1's grid");
    let (w, h) = rt.state.face(2.0).cell_pt();
    (
        grid.rect[0] + (f32::from(col) + 0.5) * w,
        grid.rect[1] + (f32::from(row) + 0.5) * h,
    )
}

fn tap_at(
    rt: &mut Runtime<State>,
    fake: &herdr_frontend::link::Fake,
    (col, row): (u16, u16),
    at: f64,
) -> String {
    use herdr_frontend::link::Out;
    let (x, y) = t1_cell(rt, col, row);
    let from = fake.sent_to("t1").len();
    rt.touch(9, TouchPhase::Started, x, y, at);
    rt.touch(9, TouchPhase::Ended, x, y, at + 0.08);
    frames(rt, 3);
    rt.state.settle();
    frames(rt, 2);
    let sent: Vec<u8> = fake.sent_to("t1")[from..]
        .iter()
        .filter_map(|o| match o {
            Out::Input(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    String::from_utf8(sent).unwrap()
}

#[test]
fn a_tap_on_a_hyperlink_opens_it_on_the_device_whatever_the_program_does_with_the_mouse() {
    let (mut rt, fake, _) = runtime_with_core("tap-hyperlink");
    fake.output(
        "t1",
        b"\x1bc\x1b[?1000h\x1b[?1006hsee \x1b]8;;https://example.com/pr\x1b\\the PR\x1b]8;;\x1b\\ and \x1b]8;;file:///srv/notes.md\x1b\\notes\x1b]8;;\x1b\\",
    );
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    rt.take_url_requests();

    let sent = tap_at(&mut rt, &fake, (6, 0), 0.0);
    assert_eq!(rt.take_url_requests(), ["https://example.com/pr"]);
    assert_eq!(sent, "", "Pi never hears the tap");
    assert!(
        !rt.state.mobile().unwrap().keyboard,
        "a tap on a link leaves the keyboard down"
    );

    let sent = tap_at(&mut rt, &fake, (6, 0), 0.2);
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(sent, "");
    assert!(!rt.state.mobile().unwrap().keyboard);

    let sent = tap_at(&mut rt, &fake, (1, 0), 2.0);
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(sent, "\x1b[<0;2;1M\x1b[<0;2;1m");
    assert!(rt.state.mobile().unwrap().keyboard);

    let (x, y) = t1_cell(&rt, 6, 0);
    rt.touch(10, TouchPhase::Started, x, y, 3.0);
    hold(&mut rt, 0.9);
    rt.touch(10, TouchPhase::Ended, x, y, 3.9);
    rt.state.settle();
    frames(&mut rt, 3);
    assert!(
        rt.state.mobile().unwrap().selection.is_some(),
        "the hold selected"
    );
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn a_tap_on_a_file_link_opens_neovim_in_a_new_tab_on_iphone_and_in_a_split_on_ipad() {
    let phone = (402.0, 874.0);
    let mouse = "\x1b[?1000h\x1b[?1006h";
    for (name, size, tracks, link) in [
        ("tap-file-phone", phone, mouse, "file:///srv/notes.md"),
        ("tap-file-phone-shell", phone, "", "file:///srv/notes.md"),
        ("tap-file-pad", PAD, mouse, "file:///srv/notes.md"),
        ("tap-relative-phone", phone, mouse, "notes.md"),
        ("tap-relative-pad", PAD, mouse, "notes.md"),
    ] {
        let fake = fixtures::demo_core();
        fake.core().terminals.get_mut("t1").unwrap().argv = vec!["pi".into()];
        let (mut rt, fake, _) = runtime_on(name, size, fake);
        if rt.state.mobile_drawer() {
            rt.update(|s, tx| s.mobile_sidebar(false, tx));
            frames(&mut rt, 2);
        }
        let cwd = rt.state.model.world().folder_of("t1").unwrap_or("");
        let argv = model::links::Lookup::of(link).unwrap().argv(cwd);
        fixtures::exec_answers(
            &fake,
            &argv.iter().map(String::as_str).collect::<Vec<_>>(),
            0,
            "0\tf\t/srv/notes.md\n",
        );
        fake.output(
            "t1",
            format!("\x1bc{tracks}\x1b]8;;{link}\x1b\\notes\x1b]8;;\x1b\\").as_bytes(),
        );
        frames(&mut rt, 3);
        rt.state.settle();
        frames(&mut rt, 2);
        rt.take_url_requests();
        let shape = |rt: &Runtime<State>| {
            let world = rt.state.model.world();
            let pane = world.pane_of("t1").unwrap();
            (
                world.space_of(&pane).unwrap().tabs.len(),
                world.tab_of(&pane).unwrap().root.panes().len(),
            )
        };
        let (tabs, panes) = shape(&rt);

        let sent = tap_at(&mut rt, &fake, (2, 0), 0.0);
        assert_eq!(sent, "", "{name}: the program never hears the tap");
        assert!(rt.take_url_requests().is_empty(), "{name}");
        assert!(!rt.state.mobile().unwrap().keyboard, "{name}");
        let runs = fake.core().runs();
        let run = runs.last().expect("Neovim runs");
        assert_eq!(run.argv, ["nvim", "--", "/srv/notes.md"], "{name}");
        let want = if size == phone {
            (tabs + 1, panes)
        } else {
            (tabs, panes + 1)
        };
        assert_eq!(shape(&rt), want, "{name}");
    }
}

#[test]
fn a_tap_on_a_url_in_the_text_opens_it_when_the_program_leaves_the_mouse() {
    let (mut rt, fake, _) = runtime_with_core("tap-url");
    fake.output("t1", b"\x1bcsee https://example.com/x or src/main.rs\r\n$ ");
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    rt.take_url_requests();

    let sent = tap_at(&mut rt, &fake, (8, 0), 0.0);
    assert_eq!(rt.take_url_requests(), ["https://example.com/x"]);
    assert_eq!(sent, "");
    assert!(!rt.state.mobile().unwrap().keyboard);

    tap_at(&mut rt, &fake, (30, 0), 1.0);
    assert!(rt.take_url_requests().is_empty());
    assert!(rt.state.mobile().unwrap().keyboard);

    fake.output("t1", b"\x1b[?1000h\x1b[?1006h");
    frames(&mut rt, 3);
    let sent = tap_at(&mut rt, &fake, (8, 0), 2.0);
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(sent, "\x1b[<0;9;1M\x1b[<0;9;1m");
}

#[test]
fn the_key_bar_s_ctrl_g_after_a_latched_ctrl_s_key_shows_its_popup_on_ctrl_s_timer() {
    let (mut rt, _) = runtime("keybar-which-key-cancelled");
    let key = focused_pane_key(&rt);
    tap(&mut rt, &key);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 2);
    let title = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("which-key-title") && !e.exiting)
            .and_then(|e| e.text)
    };
    let (x, y) = rt.find("keybar-ctrl").unwrap();
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.01);
    rt.touch(9, TouchPhase::Started, x, y, 0.02);
    rt.touch(9, TouchPhase::Ended, x, y, 0.03);
    frames(&mut rt, 31);
    assert_eq!(title(&rt).as_deref(), Some("ctrl"));
    for press in rt.state.mobile_typed(KeyEvent {
        key: Key::Text("u".into()),
        mods: Mods::default(),
    }) {
        rt.key(press.event);
    }
    rt.state.settle();
    frames(&mut rt, 31);
    assert!(rt.state.mobile().unwrap().keybar.active(), "still latched");
    assert_eq!(title(&rt), None, "ctrl-u cancelled ctrl's popup");
    tap(&mut rt, "keybar-prefix");
    assert_eq!(
        title(&rt).as_deref(),
        Some("ctrl-g ctrl"),
        "latched past 500 ms: at once"
    );
    tap(&mut rt, "keybar-prefix");
    tap(&mut rt, "keybar-prefix");
    assert_eq!(
        rt.state.model.key_bar(),
        (
            model::Mods {
                ctrl: true,
                ..model::Mods::NONE
            },
            false
        )
    );
    frames(&mut rt, 31);
    assert_eq!(title(&rt), None, "⌃G off: ctrl's stays cancelled");
}

const DUO_CLOSED: (f32, f32) = (466.0, 678.0);
const DUO_PORTRAIT: (f32, f32) = (669.0, 951.0);
const DUO_LANDSCAPE: (f32, f32) = (951.0, 669.0);
const OPEN_ROUND: Round = Round {
    top: 55.0,
    bottom: 55.0,
};
const COLUMN_FROM_BOTTOM: [&str; 15] = [
    "keyboard", "esc", "ctrl", "opt", "cmd", "prefix", "tab", "shift", "end", "left", "up", "down",
    "right", "paste", "share",
];

fn close_duo(rt: &mut Runtime<State>) {
    rt.state.window_sized(DUO_CLOSED.0, DUO_CLOSED.1);
    rt.set_safe_area([0.0, 84.0, 34.0, 0.0]);
    let strip = Strip::Side {
        side: Side::Right,
        edge: 27.667,
        top: 148.333,
        clear: 15.0,
        bottom: 20.0,
        round: Round::default(),
    };
    rt.update(|s, _| s.mobile_strip(Some(strip)));
    frames(rt, 3);
}

fn open_duo_portrait(rt: &mut Runtime<State>) {
    rt.state.window_sized(DUO_PORTRAIT.0, DUO_PORTRAIT.1);
    rt.set_safe_area([82.0, 0.0, 34.0, 0.0]);
    let strip = Strip::Top {
        clock: 48.0,
        right: 144.0,
        round: OPEN_ROUND,
    };
    rt.update(|s, _| s.mobile_strip(Some(strip)));
    frames(rt, 3);
}

pub(crate) fn placed(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    rt.presented(key).unwrap_or_else(|| panic!("no {key}")).0
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.6
}

#[test]
fn on_a_closed_duo_the_key_bar_is_a_column_beside_the_terminal() {
    let (mut rt, _, _) = runtime_at("duo-closed", DUO_CLOSED);
    close_duo(&mut rt);
    let column = placed(&rt, "keybar");
    assert!(
        near(column[0], 397.667) && near(column[2], 40.667),
        "{column:?}"
    );
    assert!(
        rt.presented("keybar-tray").is_none(),
        "no bar at the bottom"
    );
    let content = placed(&rt, "mobile-content");
    assert!(near(content[0] + content[2], column[0]), "{content:?}");
    assert!(
        near(content[1], 0.0) && near(content[3], 678.0),
        "{content:?}"
    );
    let area = rt.state.model.geometry().area;
    assert!(near(area.w, column[0]), "{area:?}");
    let pane = placed(&rt, &focused_pane_key(&rt));
    assert!(near(pane[1] + pane[3], 678.0), "{pane:?}");
    let name = placed(&rt, "tab-machine");
    assert!(near(name[0] + name[2], column[0] - 10.0), "{name:?}");

    let mut under = 678.0 - 20.0;
    for (i, key) in COLUMN_FROM_BOTTOM.iter().enumerate() {
        let key = placed(&rt, &format!("keybar-{key}"));
        assert!(
            near(key[1] + key[3], under) && near(key[3], 32.0),
            "{i}: {key:?}"
        );
        assert!(
            near(key[0], column[0]) && near(key[2], column[2]),
            "{i}: {key:?}"
        );
        under = key[1] - 4.0;
    }
}

#[test]
fn on_an_open_duo_in_landscape_the_top_key_touches_the_battery_and_pulls_clear_of_it() {
    for steps in [-1, 0, 3] {
        let (mut rt, _, _) = runtime_at(&format!("duo-landscape{steps}"), DUO_LANDSCAPE);
        rt.update(|s, _| s.zoom_by(steps));
        rt.set_safe_area([0.0, 84.0, 34.0, 0.0]);
        let strip = Strip::Side {
            side: Side::Right,
            edge: 27.667,
            top: 95.667,
            clear: 15.0,
            bottom: 20.0,
            round: OPEN_ROUND,
        };
        rt.update(|s, _| s.mobile_strip(Some(strip)));
        frames(&mut rt, 3);
        let pane = on_screen(&rt, &focused_pane_key(&rt));
        clear_of_corners(&rt, DUO_LANDSCAPE, OPEN_ROUND, Side::Left);
        assert!(near(pane[1] + pane[3], 669.0 - 38.0), "{steps}: {pane:?}");
        let column = COLUMN_FROM_BOTTOM.map(|key| on_screen(&rt, &format!("keybar-{key}")));
        assert!(near(column[14][1], 95.667), "{steps}: {column:?}");
        assert!(
            near(column[0][1] + column[0][3], 649.0),
            "{steps}: {column:?}"
        );
        for pair in column.windows(2) {
            let gap = pair[0][1] - pair[1][1] - pair[1][3];
            assert!(near(gap, 5.238), "{steps}: {gap}");
            assert!(near(pair[1][3], 32.0), "{steps}: {pair:?}");
        }
        let zoom = rt.state.zoom();
        swipe(
            &mut rt,
            7,
            (900.0 / zoom, 300.0 / zoom),
            (0.0, 200.0 / zoom),
        );
        frames(&mut rt, 60);
        let share = on_screen(&rt, "keybar-share");
        assert!(near(share[1], 95.667 + 15.0), "{steps}: {share:?}");
    }
}

/// Each corner of the terminal and of the machine's name is inside the screen's rounded corners.
fn clear_of_corners(rt: &Runtime<State>, (w, h): (f32, f32), round: Round, beside: Side) {
    for (key, tall) in [
        (focused_pane_key(rt), 1.0),
        ("tab-machine-name".to_owned(), 0.7),
    ] {
        let [x, y, kw, kh] = on_screen(rt, &key);
        let edge = match beside {
            Side::Left => x,
            Side::Right => w - x - kw,
        };
        let trimmed = kh * (1.0 - tall) / 2.0;
        for (radius, depth) in [
            (round.top, y + trimmed),
            (round.bottom, h - y - kh + trimmed),
        ] {
            let from_center = (radius - depth).max(0.0);
            let corner = radius - (radius * radius - from_center * from_center).sqrt();
            assert!(
                edge >= corner - 0.1,
                "{key} is {edge} in and {depth} deep, the corner {corner}"
            );
        }
    }
}

#[test]
fn on_a_closed_duo_turned_sideways_the_terminal_clears_only_its_rounded_corners() {
    let rounded_down = Round {
        top: 0.0,
        bottom: 59.0,
    };
    let sharp_down = Round {
        top: 59.0,
        bottom: 0.0,
    };
    for (name, side, safe, round) in [
        ("rounded", Side::Right, [0.0, 84.0, 34.0, 0.0], rounded_down),
        ("sharp", Side::Left, [0.0, 0.0, 34.0, 84.0], sharp_down),
    ] {
        for steps in [-5, 0, 3] {
            for hardware in [false, true] {
                let what = format!("duo-{name}{steps}{hardware}");
                let (mut rt, _, _) = runtime_at(&what, (678.0, 466.0));
                rt.update(|s, _| s.zoom_by(steps));
                rt.set_safe_area(safe);
                let strip = Strip::Side {
                    side,
                    edge: 27.667,
                    top: 82.0,
                    clear: 0.0,
                    bottom: 20.0,
                    round,
                };
                rt.update(|s, _| {
                    s.mobile_strip(Some(strip));
                    s.mobile_hardware_keyboard(hardware);
                });
                frames(&mut rt, 3);
                let pane = on_screen(&rt, &focused_pane_key(&rt));
                let bottom = 466.0 - round.bottom.min(38.0);
                assert!(near(pane[1] + pane[3], bottom), "{what}: {pane:?}");
                let zoom = rt.state.zoom();
                let top = (38.0 - 38.0 * zoom).max(0.0);
                let tabs = on_screen(&rt, "tabs");
                let top = if round.top > 0.0 { top } else { 0.0 };
                assert!(near(tabs[1], top), "{what}: {tabs:?}");
                let beside = match side {
                    Side::Left => Side::Right,
                    Side::Right => Side::Left,
                };
                clear_of_corners(&rt, (678.0, 466.0), round, beside);
                let area = rt.state.model.geometry().area;
                assert!(near(area.h * rt.state.zoom(), pane[3]), "{what}: {area:?}");
            }
        }
    }
}

#[test]
fn the_duos_keys_go_up_to_the_top_of_the_screen_and_pull_clear_of_the_battery() {
    for keyboard in [0.0, 300.0] {
        let (mut rt, _, _) = runtime_at(&format!("duo-scroll{keyboard}"), DUO_CLOSED);
        close_duo(&mut rt);
        rt.set_keyboard_inset(keyboard);
        frames(&mut rt, 3);
        rt.state.take_mobile_requests();
        let viewport = placed(&rt, "keybar-keys");
        let button = placed(&rt, "keybar-keyboard");
        assert!(near(viewport[1], 0.0), "{keyboard}: {viewport:?}");
        assert!(
            near(viewport[1] + viewport[3], button[1] - 4.0),
            "{keyboard}: {viewport:?}"
        );
        swipe(&mut rt, 7, (420.0, 200.0), (0.0, 400.0));
        frames(&mut rt, 60);
        let share = placed(&rt, "keybar-share");
        assert!(near(share[1], 148.333 + 15.0), "{keyboard}: {share:?}");
        assert_eq!(placed(&rt, "keybar-keyboard"), button, "it stays put");
        assert!(rt.state.take_mobile_requests().is_empty(), "no key sent");
        tap(&mut rt, "keybar-share");
        assert!(matches!(
            &rt.state.take_mobile_requests()[..],
            [Request::Share(_)]
        ));
    }
}

#[test]
fn the_duos_key_column_stands_on_the_keyboard() {
    let (mut rt, _, _) = runtime_at("duo-typing", DUO_CLOSED);
    close_duo(&mut rt);
    tap(&mut rt, "keybar-keyboard");
    assert!(rt.state.mobile().unwrap().keyboard);
    rt.set_keyboard_inset(300.0);
    frames(&mut rt, 3);
    let button = placed(&rt, "keybar-keyboard");
    assert!(near(button[1] + button[3], 378.0 - 4.0), "{button:?}");
    assert_eq!(label(&rt, "keybar-keyboard"), "hide keyboard");
    let esc = placed(&rt, "keybar-esc");
    assert!(near(esc[1] + esc[3], button[1] - 4.0), "{esc:?}");
    let content = placed(&rt, "mobile-content");
    assert!(near(content[1] + content[3], 378.0), "{content:?}");
}

#[test]
fn the_duos_column_goes_back_to_its_first_keys_when_the_keyboard_comes_or_goes() {
    let (mut rt, _, _) = runtime_at("duo-back", DUO_CLOSED);
    close_duo(&mut rt);
    for inset in [300.0, 336.0, 0.0] {
        let before = placed(&rt, "keybar-esc");
        swipe(&mut rt, 7, (420.0, 200.0), (0.0, 30.0));
        frames(&mut rt, 60);
        let scrolled = placed(&rt, "keybar-esc");
        assert!(scrolled[1] > before[1] + 10.0, "{before:?} {scrolled:?}");
        rt.set_keyboard_inset(inset);
        frames(&mut rt, 2);
        let (esc, button) = (placed(&rt, "keybar-esc"), placed(&rt, "keybar-keyboard"));
        assert!(
            near(esc[1] + esc[3], button[1] - 4.0),
            "{inset}: {esc:?} above {button:?}"
        );
    }
}

#[test]
fn a_hardware_keyboard_hides_the_duos_column_and_the_terminal_keeps_its_width() {
    let (mut rt, _, _) = runtime_at("duo-hardware", DUO_CLOSED);
    close_duo(&mut rt);
    let width = placed(&rt, "mobile-content")[2];
    rt.update(|s, _| s.mobile_hardware_keyboard(true));
    frames(&mut rt, 3);
    assert!(rt.presented("keybar").is_none());
    assert_eq!(placed(&rt, "mobile-content")[2], width);
}

#[test]
fn on_an_open_duo_in_portrait_the_top_bar_shares_the_clocks_line() {
    let (mut rt, _, _) = runtime_at("duo-portrait", DUO_PORTRAIT);
    open_duo_portrait(&mut rt);
    let clock = 48.0;
    let button = placed(&rt, "mobile-sidebar-button");
    assert!(near(button[1] + button[3] / 2.0, clock), "{button:?}");
    let name = placed(&rt, "tab-machine-name");
    assert!(near(name[1] + name[3] / 2.0, clock), "{name:?}");
    assert!(near(name[0] + name[2], 669.0 - 144.0), "{name:?}");
    let pane = placed(&rt, &focused_pane_key(&rt));
    assert!(near(pane[1], 27.5 + 38.0), "{pane:?}");
    let tray = placed(&rt, "keybar-tray");
    assert!(
        near(tray[2], 669.0) && near(tray[1] + tray[3], 951.0),
        "{tray:?}"
    );
    assert!(near(pane[1] + pane[3], tray[1]), "{pane:?} {tray:?}");

    rt.update(|s, tx| {
        s.sidebar.width = 640.0;
        s.mobile_sidebar(true, tx)
    });
    frames(&mut rt, 3);
    let settings = placed(&rt, "mobile-settings-button");
    assert!(settings[0] + settings[2] <= 669.0 - 144.0, "{settings:?}");
    assert!(
        near(settings[1] + settings[3] / 2.0, 27.5 + 19.0),
        "{settings:?}"
    );
}

#[test]
fn the_layout_follows_the_duo_as_it_opens_and_closes() {
    let (mut rt, _, _) = runtime_at("duo-folds", DUO_CLOSED);
    close_duo(&mut rt);
    let area = rt.state.model.geometry().area;
    assert!(near(area.w, 397.667), "{area:?}");
    open_duo_portrait(&mut rt);
    assert!(rt.presented("keybar-tray").is_some());
    let area = rt.state.model.geometry().area;
    assert!(
        near(area.h, placed(&rt, &focused_pane_key(&rt))[3]),
        "{area:?}"
    );
    close_duo(&mut rt);
    assert!(rt.presented("keybar-tray").is_none());
    rt.update(|s, _| s.mobile_strip(None));
    rt.set_safe_area([62.0, 0.0, 34.0, 0.0]);
    frames(&mut rt, 3);
    let tabs = placed(&rt, "tabs");
    assert!(near(tabs[1], 62.0) && rt.presented("keybar-tray").is_some());
}

const HINGE: f32 = 495.5;

/// Half folded with the keyboard up, `keyboard` tall.
fn half_fold(rt: &mut Runtime<State>, keyboard: f32) {
    rt.set_keyboard_inset(HINGE);
    rt.update(|s, _| s.mobile_bar_at(Some(keyboard)));
    frames(rt, 3);
}

#[test]
fn on_a_half_folded_duo_the_terminal_ends_at_the_hinge_and_the_key_bar_stands_on_the_keyboard() {
    // Hordex and Apple's keyboard, and Apple's with suggestions.
    for keyboard in [396.0, 445.0] {
        for steps in [-1, 0, 1] {
            let what = format!("duo-half{keyboard}{steps}");
            let (mut rt, _, _) = runtime_at(&what, DUO_PORTRAIT);
            rt.update(|s, _| s.zoom_by(steps));
            open_duo_portrait(&mut rt);
            half_fold(&mut rt, keyboard);
            let hinge = DUO_PORTRAIT.1 - HINGE;
            let pane = on_screen(&rt, &focused_pane_key(&rt));
            assert!(near(pane[1] + pane[3], hinge), "{what}: {pane:?}");
            let area = rt.state.model.geometry().area;
            assert!(near(area.h * rt.state.zoom(), pane[3]), "{what}: {area:?}");
            let tray = on_screen(&rt, "keybar-tray");
            assert!(
                near(tray[1] + tray[3], DUO_PORTRAIT.1 - keyboard),
                "{what}: {tray:?}"
            );
            assert!(tray[1] >= hinge, "{what}: {tray:?} is under the hinge");
            assert!(
                near(tray[0], 0.0) && near(tray[2], DUO_PORTRAIT.0),
                "{what}: {tray:?}"
            );
        }
    }
}

#[test]
fn the_key_bar_works_on_a_half_folded_duo() {
    let (mut rt, _, _) = runtime_at("duo-half-keys", DUO_PORTRAIT);
    open_duo_portrait(&mut rt);
    tap(&mut rt, "keybar-keyboard");
    half_fold(&mut rt, 396.0);
    assert_eq!(label(&rt, "keybar-keyboard"), "hide keyboard");
    let bar = placed(&rt, "keybar");
    assert!(bar[1] > DUO_PORTRAIT.1 - HINGE, "{bar:?}");
    tap(&mut rt, "keybar-ctrl");
    let held = rt.state.mobile().unwrap().keybar.hold(Modifier::Ctrl);
    assert!(matches!(held, Hold::Once(_)), "{held:?}");
    tap(&mut rt, "keybar-esc");
    let held = rt.state.mobile().unwrap().keybar.hold(Modifier::Ctrl);
    assert_eq!(held, Hold::Off, "esc went with it");
    tap(&mut rt, "keybar-keyboard");
    assert!(!rt.state.mobile().unwrap().keyboard, "put away");
}

#[test]
fn folding_and_unfolding_a_duo_with_the_keyboard_up_moves_the_key_bar_and_back() {
    let (mut rt, _, _) = runtime_at("duo-half-and-back", DUO_PORTRAIT);
    open_duo_portrait(&mut rt);
    let away = placed(&rt, "keybar-tray");
    rt.set_keyboard_inset(311.0);
    frames(&mut rt, 3);
    let open = placed(&rt, "keybar-tray");
    let pane = placed(&rt, &focused_pane_key(&rt));
    assert!(near(open[1] + open[3], 951.0 - 311.0), "{open:?}");
    half_fold(&mut rt, 396.0);
    assert!(placed(&rt, "keybar-tray")[1] < open[1]);
    rt.set_keyboard_inset(311.0);
    rt.update(|s, _| s.mobile_bar_at(None));
    frames(&mut rt, 3);
    assert_eq!(placed(&rt, "keybar-tray"), open);
    assert_eq!(placed(&rt, &focused_pane_key(&rt)), pane);
    rt.set_keyboard_inset(0.0);
    frames(&mut rt, 3);
    assert_eq!(placed(&rt, "keybar-tray"), away, "as with it never up");
}

#[test]
fn a_key_bar_too_tall_for_the_room_under_the_hinge_stays_over_it() {
    let (mut rt, _, _) = runtime_at("duo-half-tight", DUO_PORTRAIT);
    open_duo_portrait(&mut rt);
    half_fold(&mut rt, HINGE - 30.0);
    let tray = placed(&rt, "keybar-tray");
    assert!(near(tray[1] + tray[3], 951.0 - HINGE), "{tray:?}");
    let pane = placed(&rt, &focused_pane_key(&rt));
    assert!(near(pane[1] + pane[3], tray[1]), "{pane:?} {tray:?}");
}

#[test]
fn an_ipad_has_no_strip() {
    let (mut rt, _) = runtime("duo-pad");
    let strip = Strip::Top {
        clock: 48.0,
        right: 144.0,
        round: OPEN_ROUND,
    };
    rt.update(|s, _| s.mobile_strip(Some(strip)));
    assert_eq!(rt.state.mobile().unwrap().strip, None);
}

fn on_screen(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    placed(rt, key).map(|v| v * rt.state.zoom())
}

#[test]
fn zoomed_the_duos_terminal_still_ends_at_the_column_the_top_bar_and_the_keyboard() {
    for steps in [-5, -1, 3] {
        let (mut rt, _, _) = runtime_at(&format!("duo-zoom{steps}"), DUO_CLOSED);
        rt.update(|s, _| s.zoom_by(steps));
        close_duo(&mut rt);
        let zoom = rt.state.zoom();
        assert_ne!(zoom, 1.0);
        let content = on_screen(&rt, "mobile-content");
        assert!(
            near(content[0] + content[2], 397.667),
            "{zoom}: {content:?}"
        );
        assert!(near(content[1] + content[3], 678.0), "{zoom}: {content:?}");
        let area = rt.state.model.geometry().area;
        assert!(near(area.w * zoom, 397.667), "{zoom}: {area:?}");
        for (key, bottom) in [("keyboard", 658.0), ("esc", 622.0)] {
            let key = on_screen(&rt, &format!("keybar-{key}"));
            assert!(
                near(key[0], 397.667) && near(key[2], 40.667),
                "{zoom}: {key:?}"
            );
            assert!(
                near(key[1] + key[3], bottom) && near(key[3], 32.0),
                "{zoom}: {key:?}"
            );
        }
        assert!(near(on_screen(&rt, "keybar-keys")[1], 0.0), "{zoom}");

        rt.set_keyboard_inset(300.0);
        frames(&mut rt, 3);
        let button = on_screen(&rt, "keybar-keyboard");
        assert!(near(button[1] + button[3], 374.0), "{zoom}: {button:?}");
        let content = on_screen(&rt, "mobile-content");
        assert!(near(content[1] + content[3], 378.0), "{zoom}: {content:?}");
        rt.set_keyboard_inset(0.0);

        open_duo_portrait(&mut rt);
        let name = on_screen(&rt, "tab-machine-name");
        assert!(near(name[1] + name[3] / 2.0, 48.0), "{zoom}: {name:?}");
        assert!(name[0] + name[2] <= 669.0 - 143.4, "{zoom}: {name:?}");
        let pane = on_screen(&rt, &focused_pane_key(&rt));
        let bar = 48.0 + (38.0 - 6.0 - 29.0 / 2.0) * zoom;
        assert!(near(pane[1], bar), "{zoom}: {pane:?} under {bar}");
    }
}

const ZOOMS: [i32; 4] = [-5, -1, 3, 10];

fn zoomed_at(name: &str, size: (f32, f32), steps: i32) -> (Runtime<State>, f32) {
    let (mut rt, _, _) = runtime_on(&format!("{name}{steps}"), size, fixtures::many_tabs_core());
    rt.update(|s, _| s.zoom_by(steps));
    frames(&mut rt, 3);
    let zoom = rt.state.zoom();
    assert!(zoom != 1.0 && zoom == rt.zoom(), "{zoom}");
    (rt, zoom)
}

#[test]
fn zoomed_the_bars_stay_clear_of_the_clock_the_home_indicator_and_the_keyboard() {
    for (name, size) in [("bars-phone", (402.0, 874.0)), ("bars-pad", PAD)] {
        for steps in ZOOMS {
            let (mut rt, zoom) = zoomed_at(name, size, steps);
            rt.set_safe_area([62.0, 0.0, 34.0, 0.0]);
            frames(&mut rt, 3);
            assert!(near(on_screen(&rt, "tabs")[1], 62.0), "{name} at {zoom}");
            let bar = on_screen(&rt, "keybar");
            assert!(near(bar[1] + bar[3], size.1 - 34.0), "{zoom}: {bar:?}");
            let tray = on_screen(&rt, "keybar-tray");
            assert!(near(tray[1] + tray[3], size.1), "{zoom}: {tray:?}");

            tap(&mut rt, "keybar-keyboard");
            rt.set_keyboard_inset(336.0);
            frames(&mut rt, 3);
            let bar = on_screen(&rt, "keybar");
            assert!(near(bar[1] + bar[3], size.1 - 336.0), "{zoom}: {bar:?}");
            let content = on_screen(&rt, "mobile-content");
            assert!(
                near(content[1] + content[3], bar[1]),
                "{zoom}: {content:?} over {bar:?}"
            );
        }
    }
}

#[test]
fn zoomed_a_popup_fills_the_iphone_between_the_clock_and_the_keyboard() {
    for steps in [-5, -1, 3] {
        let (mut rt, zoom) = zoomed_at("popup-phone", (402.0, 874.0), steps);
        rt.set_safe_area([62.0, 0.0, 34.0, 0.0]);
        rt.set_keyboard_inset(336.0);
        rt.update(|s, tx| s.act(model::Action::Open(model::Popup::SpacePicker), tx));
        frames(&mut rt, 3);
        let r = on_screen(&rt, "space-picker");
        assert!(
            near(r[1], 62.0) && near(r[1] + r[3], 874.0 - 336.0),
            "{zoom}: {r:?}"
        );
    }
}

#[test]
fn on_a_duo_popups_start_below_the_rounded_corners_as_the_tab_bar_does() {
    let sharp_down = Round {
        top: 59.0,
        bottom: 0.0,
    };
    for (size, side, safe, round) in [
        (
            (678.0, 466.0),
            Side::Left,
            [0.0, 0.0, 34.0, 84.0],
            sharp_down,
        ),
        (
            DUO_LANDSCAPE,
            Side::Right,
            [0.0, 84.0, 34.0, 0.0],
            OPEN_ROUND,
        ),
    ] {
        for steps in [-5, 0, 3] {
            for (popup, key) in [
                (model::Popup::SpacePicker, "space-picker"),
                (model::Popup::Questions, "questions-popup"),
            ] {
                let what = format!("duo-popup-{key}{}{steps}", size.0);
                let (mut rt, _, _) = runtime_at(&what, size);
                rt.update(|s, _| s.zoom_by(steps));
                rt.set_safe_area(safe);
                let strip = Strip::Side {
                    side,
                    edge: 27.667,
                    top: 95.667,
                    clear: 15.0,
                    bottom: 20.0,
                    round,
                };
                rt.update(|s, _| s.mobile_strip(Some(strip)));
                frames(&mut rt, 3);
                let bar = on_screen(&rt, "tabs");
                rt.update(|s, tx| s.act(model::Action::Open(popup), tx));
                frames(&mut rt, 3);
                let r = on_screen(&rt, key);
                assert!(near(r[1], bar[1]), "{what}: {r:?} {bar:?}");
                assert!(r[1] + 38.0 * rt.state.zoom() >= 37.9, "{what}: {r:?}");
            }
        }
    }
}

#[test]
fn zoomed_a_held_tabs_menu_opens_under_the_finger() {
    for steps in ZOOMS {
        let (mut rt, zoom) = zoomed_at("menu-pad", PAD, steps);
        rt.update(|s, tx| s.mobile_sidebar(false, tx));
        frames(&mut rt, 2);
        let (x, y) = rt.find(&format!("tab-{}", shown_tab(&rt))).unwrap();
        rt.touch(3, TouchPhase::Started, x, y, 2.0);
        hold(&mut rt, 0.6);
        rt.touch(3, TouchPhase::Ended, x, y, 2.8);
        frames(&mut rt, 2);
        assert!(rt.presented("menu").is_some(), "{zoom}");
        assert_eq!(rt.state.menu_at, Some((x, y)), "{zoom}");
    }
}

const SCREENS: [(&str, (f32, f32), [f32; 4]); 4] = [
    ("phone", (402.0, 874.0), [62.0, 0.0, 34.0, 0.0]),
    ("phone-sideways", (874.0, 402.0), [0.0, 62.0, 21.0, 62.0]),
    ("pad", PAD, [24.0, 0.0, 20.0, 0.0]),
    ("pad-portrait", PAD_PORTRAIT, [24.0, 0.0, 20.0, 0.0]),
];

pub(crate) fn every_screen(
    name: &str,
    core: fn() -> herdr_frontend::link::Fake,
    check: impl Fn(&mut Runtime<State>, &str),
) {
    for (screen, size, safe) in SCREENS {
        for steps in [-3, 0, 3] {
            let what = format!("{name}-{screen}{steps}");
            let (mut rt, _, _) = runtime_on(&what, size, core());
            rt.update(|s, _| s.zoom_by(steps));
            rt.set_safe_area(safe);
            hide_sidebar(&mut rt);
            check(&mut rt, &what);
        }
    }
}

fn hide_sidebar(rt: &mut Runtime<State>) {
    rt.update(|s, tx| s.mobile_sidebar(false, tx));
    frames(rt, 3);
}

pub(crate) fn sidebar_shown(rt: &Runtime<State>) -> bool {
    rt.state.sidebar.shown().is_some()
}

/// `from` is in the view's points and `by` in the screen's, as a finger measures it.
pub(crate) fn finger(rt: &mut Runtime<State>, from: (f32, f32), by: &[(f32, f32)]) {
    let zoom = rt.zoom();
    touch_now(rt, 1, TouchPhase::Started, from.0, from.1);
    frames(rt, 1);
    let mut at = from;
    for (dx, dy) in by {
        at = (from.0 + dx / zoom, from.1 + dy / zoom);
        touch_now(rt, 1, TouchPhase::Moved, at.0, at.1);
        frames(rt, 1);
    }
    touch_now(rt, 1, TouchPhase::Ended, at.0, at.1);
    frames(rt, 3);
}

fn sideways(rt: &mut Runtime<State>, from: (f32, f32)) {
    let by: Vec<_> = (1..=6).map(|i| (10.0 * i as f32, i as f32)).collect();
    finger(rt, from, &by);
}

#[test]
fn a_swipe_right_from_anywhere_opens_the_sidebar() {
    every_screen("swipe-anywhere", fixtures::many_tabs_core, |rt, what| {
        let (w, h) = rt.state.view_size();
        let pane = rt.presented(&focused_pane_key(rt)).unwrap().0;
        let middle = pane[1] + pane[3] / 2.0;
        let mut starts = vec![
            ("the left edge", (2.0, middle)),
            ("the terminal's left", (pane[0] + 40.0, middle)),
            ("the terminal's middle", (pane[0] + pane[2] / 2.0, middle)),
            ("the terminal's right", (pane[0] + pane[2] - 5.0, middle)),
            ("the terminal's top", (w / 2.0, pane[1] + 2.0)),
            ("the terminal's bottom", (w / 2.0, pane[1] + pane[3] - 2.0)),
            ("under the key bar", (w / 2.0, h - 2.0)),
        ];
        for key in ["mobile-sidebar-button", "tab-machine", "keybar-keyboard"] {
            starts.push((key, rt.find(key).unwrap_or_else(|| panic!("{key}"))));
        }
        let bar = rt.presented("tabs").unwrap().0;
        let machine = rt.presented("tab-machine").unwrap().0;
        let (bar_y, machine_x) = (bar[1] + bar[3] / 2.0, machine[0] + machine[2] / 2.0);
        starts.extend([
            ("the top bar's left end", (bar[0] + 1.0, bar_y)),
            ("the top bar's right end", (bar[0] + bar[2] - 1.0, bar_y)),
            ("above the machine's name", (machine_x, bar[1] + 1.0)),
            ("below it", (machine_x, bar[1] + bar[3] - 1.0)),
        ]);
        let keys = rt.presented("keybar").unwrap().0;
        let button = rt.presented("keybar-keyboard").unwrap().0;
        let button_x = button[0] + button[2] / 2.0;
        starts.extend([
            (
                "the key bar's right end",
                (keys[0] + keys[2] - 1.0, keys[1] + keys[3] / 2.0),
            ),
            ("above the keyboard button", (button_x, keys[1] + 1.0)),
            ("below it", (button_x, keys[1] + keys[3] - 1.0)),
            (
                "before the keyboard button",
                (button[0] - 2.0, keys[1] + keys[3] / 2.0),
            ),
        ]);
        for (start, from) in starts {
            assert!(!sidebar_shown(rt), "{what}: closed before {start}");
            sideways(rt, from);
            assert!(sidebar_shown(rt), "{what}: from {start}");
            let mobile = rt.state.mobile().unwrap();
            assert!(!mobile.keyboard, "{what}: {start}: not a tap");
            assert!(mobile.coast.is_none(), "{what}: {start}: not a scroll");
            hide_sidebar(rt);
        }
    });
}

#[test]
fn a_swipe_right_opens_the_sidebar_with_no_terminal_to_start_on() {
    let none = || herdr_frontend::link::Fake::new(serde_json::json!({"spaces": []}), Vec::new());
    every_screen("swipe-empty", none, |rt, what| {
        let (w, h) = rt.state.view_size();
        for from in [rt.find("status").unwrap(), (w / 3.0, h / 3.0)] {
            sideways(rt, from);
            assert!(sidebar_shown(rt), "{what}: {from:?}");
            hide_sidebar(rt);
        }
    });
}

#[test]
fn a_swipe_right_on_the_duos_column_of_keys_opens_the_sidebar() {
    for side in [Side::Left, Side::Right] {
        for steps in [-3, 0, 3] {
            let what = format!("swipe-column-{side:?}{steps}");
            let (mut rt, _, _) = runtime_at(&what, (669.0, 474.0));
            rt.update(|s, _| s.zoom_by(steps));
            let strip = Strip::Side {
                side,
                edge: 27.667,
                top: 95.667,
                clear: 15.0,
                bottom: 20.0,
                round: Round::default(),
            };
            rt.update(|s, _| s.mobile_strip(Some(strip)));
            hide_sidebar(&mut rt);
            for key in ["keybar-esc", "keybar-keyboard"] {
                let from = rt.find(key).unwrap();
                sideways(&mut rt, from);
                assert!(sidebar_shown(&rt), "{what}: {key}");
                assert!(
                    rt.state.take_mobile_requests().is_empty(),
                    "{what}: {key} isn't pressed"
                );
                hide_sidebar(&mut rt);
            }
            let picker = model::Action::Open(model::Popup::SpacePicker);
            rt.update(|s, tx| s.act(picker, tx));
            frames(&mut rt, 2);
            let from = rt.find("keybar-keyboard").unwrap();
            sideways(&mut rt, from);
            assert!(!sidebar_shown(&rt), "{what}: behind a popup");
        }
    }
}

#[test]
fn a_swipe_right_that_scrolls_the_tabs_or_the_key_bar_opens_nothing() {
    every_screen("swipe-strips", fixtures::many_tabs_core, |rt, what| {
        let left = |rt: &Runtime<State>, key: &str| rt.presented(key).unwrap().0[0];
        let middle = |rt: &Runtime<State>, key: &str| {
            let [x, y, w, h] = rt.presented(key).unwrap().0;
            (x + w / 2.0, y + h / 2.0)
        };
        for (strip, first) in [("tab-scroll", "tab-tb-01"), ("keybar-keys", "keybar-esc")] {
            let from = middle(rt, strip);
            let rest = left(rt, first);
            sideways(rt, from);
            assert!(!sidebar_shown(rt), "{what}: {strip} at its start");
            let back: Vec<_> = (1..=6).map(|i| (-20.0 * i as f32, 0.0)).collect();
            finger(rt, from, &back);
            frames(rt, 120);
            let scrolled = left(rt, first);
            // The key bar has nothing to scroll where every key fits.
            assert!(
                scrolled < rest - 20.0 || strip == "keybar-keys",
                "{what}: {strip} scrolled"
            );
            sideways(rt, from);
            assert!(!sidebar_shown(rt), "{what}: {strip}");
            assert!(
                left(rt, first) > scrolled || scrolled == rest,
                "{what}: {strip} scrolled back"
            );
        }
        let pill = middle(rt, "tab-tb-02");
        let (x, y) = (
            pill.0 - rt.presented("tab-tb-02").unwrap().0[2] / 2.0 - 1.5,
            pill.1,
        );
        for from in [pill, (x, y)] {
            sideways(rt, from);
            assert!(!sidebar_shown(rt), "{what}: a tab, and between two");
        }
    });
}

#[test]
fn a_swipe_right_that_drags_a_selections_handle_or_a_divider_opens_nothing() {
    let words = || {
        let fake = fixtures::demo_core();
        let text = "hello world ".repeat(400).into_bytes();
        fake.core().screens.insert("t1".into(), text);
        fake
    };
    every_screen("swipe-handles", words, |rt, what| {
        let divider = rt.find("divider-tb-work-0").unwrap();
        let wide = width(rt, "pane-pn-1");
        sideways(rt, divider);
        assert!(!sidebar_shown(rt), "{what}: the divider");
        assert!(width(rt, "pane-pn-1") > wide, "{what}: it moved");

        let pane = rt.presented("pane-pn-1").unwrap().0;
        let select = |rt: &mut Runtime<State>, y: f32| {
            touch_now(rt, 1, TouchPhase::Started, pane[0] + 30.0, y);
            hold(rt, 0.8);
            touch_now(rt, 1, TouchPhase::Ended, pane[0] + 30.0, y);
            rt.state.settle();
            frames(rt, 3);
            rt.state.mobile_selection_ends("pn-1").expect("a selection")
        };
        let (_, row) = rt.state.face(2.0).cell_pt();
        let first = select(rt, pane[1] + row);
        assert!(first.start.1 < row, "{what}: the first row, {first:?}");
        for (x, _) in [first.start, first.end] {
            sideways(rt, (pane[0] + x.max(2.0), pane[1] - 1.0));
            assert!(!sidebar_shown(rt), "{what}: just above a handle");
        }
        rt.update(|s, tx| s.mobile_back(tx));
        frames(rt, 3);
        assert!(rt.state.mobile().unwrap().selection.is_none(), "{what}");

        select(rt, pane[1] + pane[3] / 3.0);
        for handle in ["mobile-handle-start", "mobile-handle-end"] {
            let (x, y) = rt
                .find(handle)
                .unwrap_or_else(|| panic!("{what}: {handle}"));
            if pane[0] > 3.0 {
                sideways(rt, (pane[0] - 3.0, y));
                assert!(!sidebar_shown(rt), "{what}: just beside {handle}");
            }
            let from = (x.max(pane[0] + 2.0), y);
            let before = rt.state.mobile_selection_ends("pn-1");
            sideways(rt, from);
            rt.state.settle();
            frames(rt, 3);
            let after = rt.state.mobile_selection_ends("pn-1");
            assert!(after.is_some() && after != before, "{what}: {handle} moved");
            assert!(!sidebar_shown(rt), "{what}: {handle}");
        }
        assert!(rt.state.mobile().unwrap().selection.is_some(), "{what}");
        sideways(rt, (pane[0] + 30.0, pane[1] + pane[3] * 0.9));
        assert!(sidebar_shown(rt), "{what}: beside the selection");
    });
}

#[test]
fn scrolls_taps_long_presses_and_pinches_open_nothing() {
    every_screen("swipe-others", fixtures::many_tabs_core, |rt, what| {
        let (x, y) = rt.find(&focused_pane_key(rt)).unwrap();
        let line = |dx: f32, dy: f32| -> Vec<(f32, f32)> {
            (1..=10)
                .map(|i| (dx * i as f32 / 10.0, dy * i as f32 / 10.0))
                .collect()
        };
        let then = |mut first: Vec<(f32, f32)>, more: &[(f32, f32)]| {
            first.extend_from_slice(more);
            first
        };
        for (scroll, by) in [
            ("down", line(0.0, 100.0)),
            ("up", line(0.0, -100.0)),
            ("at a slant", line(70.0, 90.0)),
            ("up at a slant", line(70.0, -90.0)),
            (
                "a sideways start",
                then(vec![(9.0, 6.0)], &line(12.0, 100.0)),
            ),
            (
                "back, then right",
                then(line(0.0, 60.0), &[(0.0, 0.0), (50.0, 0.0), (90.0, 0.0)]),
            ),
        ] {
            let last = by.last().unwrap().1 / rt.zoom();
            finger(rt, (x, y), &by);
            assert!(!sidebar_shown(rt), "{what}: {scroll}");
            let mobile = rt.state.mobile().unwrap();
            assert!(mobile.moved, "{what}: {scroll}");
            assert!(
                (mobile.dragged - last).abs() < 0.5,
                "{what}: {scroll} scrolled"
            );
        }
        finger(rt, (x, y), &line(-100.0, 0.0));
        assert!(!sidebar_shown(rt), "{what}: a swipe left");

        finger(rt, (x, y), &[]);
        finger(rt, (x, y), &[(5.0, 1.0)]);
        assert!(!sidebar_shown(rt), "{what}: a tap");
        assert!(rt.state.mobile().unwrap().keyboard, "{what}: a tap");

        touch_now(rt, 1, TouchPhase::Started, x, y);
        hold(rt, 0.8);
        for i in 1..=6 {
            touch_now(rt, 1, TouchPhase::Moved, x + 20.0 * i as f32, y);
            frames(rt, 1);
        }
        touch_now(rt, 1, TouchPhase::Ended, x + 120.0, y);
        frames(rt, 3);
        assert!(!sidebar_shown(rt), "{what}: a long press");
        rt.update(|s, tx| s.mobile_back(tx));
        frames(rt, 2);

        touch_now(rt, 1, TouchPhase::Started, x, y);
        touch_now(rt, 2, TouchPhase::Started, x - 40.0, y);
        for i in 1..=6 {
            let by = 20.0 * i as f32;
            touch_now(rt, 1, TouchPhase::Moved, x + by, y);
            touch_now(rt, 2, TouchPhase::Moved, x - 40.0 - by, y);
            frames(rt, 1);
        }
        touch_now(rt, 1, TouchPhase::Ended, x + 120.0, y);
        touch_now(rt, 2, TouchPhase::Ended, x - 160.0, y);
        frames(rt, 3);
        assert!(!sidebar_shown(rt), "{what}: a pinch");
    });
}
