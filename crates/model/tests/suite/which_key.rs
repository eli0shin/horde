use crate::support;

use model::mode::PopupState;
use model::which_key::{OPEN_DELAY, OPEN_FOR, WhichKey};
use model::{Action, Chord, Effect, Event, Mode, Mods, Popup};
use support::*;

fn one_tab() -> Core {
    Core::new(
        doc(vec![space("sp1", vec![tab("tb1", vec![pane("p1", "t1")])])]),
        vec![shell("t1", "/home/me")],
    )
}

fn at(m: &mut model::Model, now: f64, keys: &str) -> model::Effects {
    let mut last = model::Effects::default();
    for chord in Chord::parse_sequence(keys).unwrap() {
        last = m.step(now, Event::key(chord, true));
    }
    last
}

fn hold(m: &mut model::Model, now: f64, mods: &str) -> model::Effects {
    let mods = if mods.is_empty() {
        Mods::NONE
    } else {
        Chord::parse(&format!("{mods}-x")).unwrap().mods
    };
    m.step(
        now,
        Event::Modifiers {
            mods,
            terminal: true,
        },
    )
}

fn tick(m: &mut model::Model, now: f64) -> model::Effects {
    m.step(now, Event::Tick)
}

fn wakes(fx: &model::Effects) -> Vec<f64> {
    fx.list
        .iter()
        .filter_map(|e| match e {
            Effect::WakeAt(at) => Some(*at),
            _ => None,
        })
        .collect()
}

fn ran(fx: &model::Effects) -> bool {
    fx.list.iter().any(|e| matches!(e, Effect::Call { .. }))
}

fn title(w: Option<WhichKey>) -> Option<String> {
    w.map(|w| w.title)
}

fn label(w: &WhichKey, key: &str) -> Option<String> {
    w.rows.iter().find(|r| r.key == key).map(|r| r.what.label())
}

#[test]
fn a_prefix_shows_its_next_keys_after_500_ms() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    assert_eq!(m.which_key(), None);
    let fx = at(&mut m, 10.0, "ctrl-g");
    assert_eq!(wakes(&fx), [10.0 + OPEN_DELAY]);
    assert_eq!(m.which_key(), None, "not with the prefix");
    tick(&mut m, 10.2);
    assert_eq!(m.which_key(), None, "not before 500 ms");
    tick(&mut m, 10.0 + OPEN_DELAY);
    let w = m.which_key().expect("shown at 500 ms");
    assert_eq!(w.title, "ctrl-g");
    assert!(w.prefix);
    assert_eq!(label(&w, "t").as_deref(), Some("New tab"));
    assert_eq!(label(&w, "1–9").as_deref(), Some("Go to tab"));
    assert_eq!(label(&w, "1"), None);
    assert_eq!(label(&w, "!–)").as_deref(), Some("Go to agent row"));
    assert_eq!(
        label(&w, "n").as_deref(),
        Some("Next tab / next agent on an agent's tab")
    );
    assert_eq!(label(&w, "ctrl-l").as_deref(), Some("Clear screen"));
    at(&mut m, 10.6, "s");
    assert!(matches!(m.mode(), Mode::Popup(PopupState::List(l)) if l.popup == Popup::SpacePicker));
    assert_eq!(m.which_key(), None);
}

#[test]
fn a_shortcut_finished_under_500_ms_never_shows_it() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    m.set_keymap(
        model::Keymap::from_json(
            r#"{"global": {"ctrl-g t": "tab.new", "ctrl-g w h": "pane.go:left"}}"#,
        )
        .unwrap(),
    );
    at(&mut m, 10.0, "ctrl-g");
    let fx = at(&mut m, 10.4, "t");
    assert!(ran(&fx), "tab.new");
    assert_eq!(*m.mode(), Mode::Normal);
    for now in [10.45, 10.5, 16.0] {
        tick(&mut m, now);
        assert_eq!(m.which_key(), None, "at {now}");
    }
    at(&mut m, 20.0, "ctrl-g");
    let fx = at(&mut m, 20.1, "w");
    assert_eq!(
        wakes(&fx),
        [20.0 + OPEN_DELAY],
        "the prefix's 500 ms carries on"
    );
    at(&mut m, 20.2, "h");
    assert_eq!(*m.mode(), Mode::Normal);
    tick(&mut m, 20.0 + OPEN_DELAY);
    assert_eq!(m.which_key(), None);
    at(&mut m, 30.0, "ctrl-g");
    at(&mut m, 30.2, "w");
    tick(&mut m, 30.0 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl-g w"),
        "at 500 ms from ctrl-g, not from w"
    );
}

#[test]
fn the_popup_closes_5_s_after_it_opens_and_the_prefix_stays_pending() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    let opens = 10.0 + OPEN_DELAY;
    at(&mut m, 10.0, "ctrl-g");
    let fx = tick(&mut m, opens);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    assert_eq!(wakes(&fx), [opens + OPEN_FOR]);
    tick(&mut m, opens + 4.9);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    tick(&mut m, opens + OPEN_FOR);
    assert_eq!(m.which_key(), None, "closed at 5 s");
    assert!(matches!(m.mode(), Mode::Prefix { keys, .. } if keys.len() == 1));
    tick(&mut m, 60.0);
    assert!(matches!(m.mode(), Mode::Prefix { .. }), "no prefix timeout");
    let fx = at(&mut m, 60.0, "t");
    assert!(ran(&fx), "the next key still runs: tab.new");
    assert_eq!(*m.mode(), Mode::Normal);
    at(&mut m, 70.0, "ctrl-g");
    tick(&mut m, 80.0);
    assert_eq!(m.which_key(), None);
    let fx = at(&mut m, 80.0, "escape");
    assert!(fx.handled);
    assert_eq!(*m.mode(), Mode::Normal, "Esc still cancels");
}

#[test]
fn a_further_level_or_backspace_changes_its_contents_and_never_its_timing() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    m.set_keymap(
        model::Keymap::from_json(
            r#"{"global": {"ctrl-g t": "tab.new", "ctrl-g w h": "pane.go:left"}}"#,
        )
        .unwrap(),
    );
    let closes = 10.0 + OPEN_DELAY + OPEN_FOR;
    at(&mut m, 10.0, "ctrl-g");
    tick(&mut m, 10.0 + OPEN_DELAY);
    let fx = at(&mut m, 14.0, "w");
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl-g w"),
        "kept open"
    );
    assert_eq!(wakes(&fx), [closes], "the 5 s from when it opened");
    let fx = at(&mut m, 15.0, "backspace");
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"), "kept open");
    assert_eq!(wakes(&fx), [closes]);
    tick(&mut m, closes - 0.01);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    tick(&mut m, closes);
    assert_eq!(m.which_key(), None);
    at(&mut m, 30.0, "w");
    tick(&mut m, 30.0 + OPEN_DELAY);
    tick(&mut m, 40.0);
    assert_eq!(m.which_key(), None, "one popup per chord: it stays closed");
    assert!(matches!(m.mode(), Mode::Prefix { keys, .. } if keys.len() == 2));
}

#[test]
fn backspace_goes_back_a_level_and_esc_closes() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    m.set_keymap(
        model::Keymap::from_json(
            r#"{"global": {"ctrl-g t": "tab.new", "ctrl-g w h": "pane.go:left"}}"#,
        )
        .unwrap(),
    );
    at(&mut m, 10.0, "ctrl-g w");
    tick(&mut m, 10.0 + OPEN_DELAY);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g w"));
    let fx = at(&mut m, 10.6, "backspace");
    assert!(fx.handled, "Backspace doesn't reach the terminal");
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    assert!(matches!(m.mode(), Mode::Prefix { keys, .. } if keys.len() == 1));
    at(&mut m, 10.7, "backspace");
    assert_eq!(*m.mode(), Mode::Normal);
    assert_eq!(m.which_key(), None);
    at(&mut m, 11.0, "ctrl-g");
    let fx = at(&mut m, 11.1, "escape");
    assert!(fx.handled);
    assert_eq!(*m.mode(), Mode::Normal);
    assert_eq!(m.which_key(), None);
    m.set_keymap(
        model::Keymap::from_json(r#"{"global": {"ctrl-g backspace": "tab.new"}}"#).unwrap(),
    );
    at(&mut m, 12.0, "ctrl-g");
    let fx = at(&mut m, 12.1, "backspace");
    assert!(
        fx.list.iter().any(|e| matches!(e, Effect::Call { .. })),
        "tab.new"
    );
}

#[test]
fn a_modifier_held_alone_shows_its_keys_after_the_delay() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    let fx = hold(&mut m, 20.0, "ctrl");
    assert_eq!(wakes(&fx), [20.0 + OPEN_DELAY]);
    assert_eq!(m.which_key(), None, "not before the delay");
    m.step(20.2, Event::Tick);
    assert_eq!(m.which_key(), None, "still not");
    m.step(20.0 + OPEN_DELAY, Event::Tick);
    let w = m.which_key().expect("shown at 500 ms");
    assert_eq!(w.title, "ctrl");
    assert!(!w.prefix);
    assert_eq!(label(&w, "1–9").as_deref(), Some("Go to space"));
    assert_eq!(label(&w, "1"), None);
    assert_eq!(
        label(&w, "h j k l").as_deref(),
        Some("Focus the pane (Neovim-aware)")
    );
    assert_eq!(
        label(&w, "g").as_deref().map(|l| l.starts_with('+')),
        Some(true)
    );
    hold(&mut m, 20.5, "ctrl-shift");
    let w = m.which_key().expect("still shown");
    assert_eq!(w.title, "ctrl-shift");
    assert_eq!(
        label(&w, "tab").as_deref(),
        Some("Previous tab / previous agent")
    );
    hold(&mut m, 21.0, "");
    assert_eq!(m.which_key(), None);
}

#[test]
fn a_held_modifier_s_popup_closes_5_s_after_it_opens() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    let opens = 20.0 + OPEN_DELAY;
    hold(&mut m, 20.0, "ctrl");
    let fx = tick(&mut m, opens);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl"));
    assert_eq!(wakes(&fx), [opens + OPEN_FOR]);
    hold(&mut m, 21.0, "ctrl");
    tick(&mut m, opens + OPEN_FOR);
    assert_eq!(m.which_key(), None, "closed while still held");
    hold(&mut m, 26.0, "ctrl-shift");
    tick(&mut m, 27.0);
    assert_eq!(m.which_key(), None, "the same chord: ctrl never went up");
    at(&mut m, 27.0, "ctrl-g");
    tick(&mut m, 28.0);
    assert_eq!(m.which_key(), None, "nor does its prefix reopen it");
    at(&mut m, 28.0, "escape");
    hold(&mut m, 29.0, "");
    hold(&mut m, 30.0, "ctrl-shift");
    tick(&mut m, 30.0 + OPEN_DELAY);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-shift"));
    let fx = hold(&mut m, 31.0, "ctrl");
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl"),
        "new contents"
    );
    assert_eq!(wakes(&fx), [30.0 + OPEN_DELAY + OPEN_FOR], "the same 5 s");
    tick(&mut m, 30.0 + OPEN_DELAY + OPEN_FOR);
    assert_eq!(m.which_key(), None);
}

#[test]
fn ctrl_held_100_ms_then_g_opens_the_ctrl_g_popup_500_ms_after_ctrl() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 20.0, "ctrl");
    let fx = at(&mut m, 20.1, "ctrl-g");
    assert_eq!(
        wakes(&fx),
        [20.0 + OPEN_DELAY],
        "ctrl's 500 ms carries over"
    );
    assert_eq!(m.which_key(), None);
    tick(&mut m, 20.2);
    assert_eq!(m.which_key(), None, "not before 500 ms from ctrl");
    tick(&mut m, 20.0 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl-g"),
        "400 ms after g"
    );
    tick(&mut m, 20.0 + OPEN_DELAY + OPEN_FOR - 0.1);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    tick(&mut m, 20.0 + OPEN_DELAY + OPEN_FOR);
    assert_eq!(m.which_key(), None, "5 s after it opened");
    assert!(matches!(m.mode(), Mode::Prefix { .. }));
    hold(&mut m, 30.0, "ctrl");
    at(&mut m, 30.1, "ctrl-g");
    at(&mut m, 30.2, "t");
    tick(&mut m, 30.0 + OPEN_DELAY);
    assert_eq!(m.which_key(), None, "finished within 500 ms of ctrl");
}

#[test]
fn ctrl_held_600_ms_then_g_shows_the_ctrl_g_popup_at_once() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 20.0, "ctrl");
    tick(&mut m, 20.0 + OPEN_DELAY);
    tick(&mut m, 20.6);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl"));
    let fx = at(&mut m, 20.6, "ctrl-g");
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl-g"),
        "in the same step: no new 500 ms"
    );
    assert_eq!(wakes(&fx), [20.0 + OPEN_DELAY + OPEN_FOR]);
    tick(&mut m, 20.0 + OPEN_DELAY + OPEN_FOR - 0.01);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    tick(&mut m, 20.0 + OPEN_DELAY + OPEN_FOR);
    assert_eq!(m.which_key(), None, "5 s from when ctrl's popup opened");
}

#[test]
fn the_window_going_to_the_background_lets_go_of_held_keys() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 60.0, "cmd");
    m.step(60.0 + OPEN_DELAY, Event::Tick);
    assert_eq!(title(m.which_key()).as_deref(), Some("cmd"));
    m.step(61.0, Event::WindowActive(false));
    assert_eq!(m.which_key(), None);
    m.step(62.0, Event::WindowActive(true));
    m.step(63.0, Event::Tick);
    assert_eq!(m.which_key(), None, "not back until held again");
}

#[test]
fn a_tap_shows_nothing_and_shift_alone_never_shows() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 30.0, "cmd");
    hold(&mut m, 30.2, "");
    m.step(30.0 + OPEN_DELAY, Event::Tick);
    m.step(31.0, Event::Tick);
    assert_eq!(m.which_key(), None);
    let fx = hold(&mut m, 32.0, "shift");
    assert!(fx.list.iter().all(|e| !matches!(e, Effect::WakeAt(_))));
    m.step(33.0, Event::Tick);
    assert_eq!(m.which_key(), None);
}

#[test]
fn a_key_within_500_ms_of_ctrl_shows_nothing_until_ctrl_is_let_go() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 40.0, "ctrl");
    let fx = at(&mut m, 40.05, "ctrl-c");
    assert!(!fx.handled, "Ctrl+C goes to the terminal as ever");
    assert!(wakes(&fx).is_empty(), "no new 500 ms");
    for now in [40.0 + OPEN_DELAY, 41.0, 46.0] {
        tick(&mut m, now);
        assert_eq!(m.which_key(), None, "ctrl still held at {now}");
    }
    hold(&mut m, 47.0, "");
    let fx = hold(&mut m, 48.0, "ctrl");
    assert_eq!(wakes(&fx), [48.0 + OPEN_DELAY], "let go: a new hold");
    tick(&mut m, 48.0 + OPEN_DELAY);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl"));
    at(&mut m, 49.0, "ctrl-1");
    assert_eq!(m.which_key(), None, "a key hides it");
    tick(&mut m, 49.0 + OPEN_DELAY);
    assert_eq!(m.which_key(), None, "and it stays hidden");
}

#[test]
fn ctrl_held_through_u_d_d_shows_the_popup_once_until_let_go() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    let mut opened = Vec::new();
    let mut was = false;
    let mut look = |m: &model::Model, now: f64| {
        let shown = m.which_key().is_some();
        if shown && !was {
            opened.push(now);
        }
        was = shown;
    };
    hold(&mut m, 10.0, "ctrl");
    let mut now = 10.0;
    let mut step = 0;
    for key in ["ctrl-u", "ctrl-d", "ctrl-d", ""] {
        for _ in 0..10 {
            step += 1;
            now = 10.0 + f64::from(step) * OPEN_DELAY / 5.0;
            tick(&mut m, now);
            look(&m, now);
        }
        if !key.is_empty() {
            let fx = at(&mut m, now, key);
            assert!(wakes(&fx).is_empty(), "{key} restarts no timer");
            look(&m, now);
            assert_eq!(m.which_key(), None, "{key} hides it");
        }
    }
    assert_eq!(opened, [10.0 + OPEN_DELAY], "500 ms after ctrl went down");
    hold(&mut m, now, "ctrl-shift");
    tick(&mut m, now + 1.0);
    assert_eq!(m.which_key(), None, "shift too: ctrl never went up");
    hold(&mut m, now + 1.0, "");
    let fx = hold(&mut m, now + 2.0, "ctrl");
    assert_eq!(wakes(&fx), [now + 2.0 + OPEN_DELAY]);
    tick(&mut m, now + 2.0 + OPEN_DELAY - 0.01);
    assert_eq!(m.which_key(), None, "not before the new 500 ms");
    tick(&mut m, now + 2.0 + OPEN_DELAY);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl"));
}

#[test]
fn the_prefix_comes_before_held_keys_and_popups_list_their_own() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 50.0, "ctrl");
    m.step(50.0 + OPEN_DELAY, Event::Tick);
    at(&mut m, 50.5, "ctrl-g");
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl-g"),
        "the prefix's, kept open from the held popup"
    );
    at(&mut m, 50.6, "escape");
    hold(&mut m, 50.7, "");
    m.step(51.0, Action::Open(Popup::Palette));
    hold(&mut m, 51.0, "ctrl");
    m.step(52.0, Event::Tick);
    assert_eq!(m.which_key(), None, "Eli's file has no popup keys");
    m.set_keymap(model::Keymap::from_json(r#"{"popup": {"ctrl-j": "popup.down"}}"#).unwrap());
    let w = m.which_key().expect("the popup section's");
    assert_eq!(label(&w, "j").as_deref(), Some("Down"));
    assert_eq!(w.rows.len(), 1);
}

fn arm(m: &mut model::Model, now: f64, mods: Mods, prefix: bool) -> model::Effects {
    m.step(now, Event::KeyBar { mods, prefix })
}

#[test]
fn armed_key_bar_modifiers_show_after_500_ms_and_close_after_5_s() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    let ctrl = Chord::parse("ctrl-x").unwrap().mods;
    let shift = Chord::parse("shift-x").unwrap().mods;
    assert_eq!(m.which_key_armed(Mods::NONE, false, true), None);
    let fx = arm(&mut m, 1.0, Mods::NONE, true);
    assert_eq!(wakes(&fx), [1.0 + OPEN_DELAY]);
    assert_eq!(m.which_key_armed(Mods::NONE, true, true), None, "not yet");
    tick(&mut m, 1.0 + OPEN_DELAY);
    let w = m
        .which_key_armed(Mods::NONE, true, true)
        .expect("the bar's ⌃G");
    assert_eq!(w.title, "ctrl-g");
    assert_eq!(label(&w, "t").as_deref(), Some("New tab"));
    arm(&mut m, 2.0, ctrl, true);
    let w = m.which_key_armed(ctrl, true, true).expect("kept open");
    assert_eq!(w.title, "ctrl-g ctrl");
    assert_eq!(
        label(&w, "s").as_deref(),
        Some("New space in a picked folder")
    );
    assert_eq!(label(&w, "t"), None);
    arm(&mut m, 3.0, shift, true);
    let w = m.which_key_armed(shift, true, true).expect("⌃G and shift");
    assert_eq!(label(&w, "q").as_deref(), Some("Close tab"));
    tick(&mut m, 1.0 + OPEN_DELAY + OPEN_FOR - 0.01);
    assert!(m.which_key_armed(shift, true, true).is_some(), "one popup");
    tick(&mut m, 1.0 + OPEN_DELAY + OPEN_FOR);
    assert_eq!(m.which_key_armed(shift, true, true), None, "closed at 5 s");
    arm(&mut m, 10.0, Mods::NONE, false);
    arm(&mut m, 11.0, ctrl, false);
    assert_eq!(m.which_key_armed(ctrl, false, true), None);
    tick(&mut m, 11.0 + OPEN_DELAY);
    let w = m.which_key_armed(ctrl, false, true).expect("ctrl armed");
    assert_eq!(w.title, "ctrl");
    arm(&mut m, 12.0, Mods::NONE, false);
    arm(&mut m, 12.1, shift, false);
    tick(&mut m, 13.0);
    assert_eq!(m.which_key_armed(shift, false, true), None);
}

#[test]
fn a_key_typed_from_the_bar_keeps_its_popup_open_into_the_prefix() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    m.set_keymap(
        model::Keymap::from_json(
            r#"{"global": {"ctrl-g s": "mod.open:space-picker", "ctrl-g ctrl-s": "mod.open:new-space",
                "ctrl-g w h": "pane.go:left", "ctrl-g w ctrl-h": "pane.go:left",
                "ctrl-g w ctrl-g l": "pane.go:right"}}"#,
        )
        .unwrap(),
    );
    let ctrl = Chord::parse("ctrl-x").unwrap().mods;
    arm(&mut m, 1.0, Mods::NONE, true);
    tick(&mut m, 1.0 + OPEN_DELAY);
    at(&mut m, 2.0, "ctrl-g w");
    arm(&mut m, 2.0, Mods::NONE, false);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g w"));
    arm(&mut m, 3.0, ctrl, false);
    let w = m
        .which_key_armed(ctrl, false, true)
        .expect("the prefix with ctrl armed, kept open");
    assert_eq!(w.title, "ctrl-g w ctrl");
    at(&mut m, 3.5, "escape");
    arm(&mut m, 3.5, Mods::NONE, false);
    at(&mut m, 4.0, "ctrl-g");
    assert_eq!(m.which_key(), None, "closed by Esc, so it waits 500 ms");
    tick(&mut m, 4.0 + OPEN_DELAY);
    let w = m.which_key().expect("the prefix");
    assert_eq!(label(&w, "s").as_deref(), Some("Space picker"));
    at(&mut m, 4.5, "escape");
    arm(&mut m, 4.6, ctrl, false);
    tick(&mut m, 4.6 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key_armed(ctrl, false, true)).as_deref(),
        Some("ctrl")
    );
    at(&mut m, 5.4, "ctrl-g");
    assert_eq!(
        title(m.which_key_armed(ctrl, false, true)).as_deref(),
        Some("ctrl-g ctrl"),
        "a latched ctrl's popup kept open into the prefix"
    );
    tick(&mut m, 4.6 + OPEN_DELAY + OPEN_FOR - 0.01);
    assert!(m.which_key_armed(ctrl, false, true).is_some());
    tick(&mut m, 4.6 + OPEN_DELAY + OPEN_FOR);
    assert_eq!(
        m.which_key_armed(ctrl, false, true),
        None,
        "5 s from when ctrl's popup opened"
    );
    at(&mut m, 10.2, "escape");
    arm(&mut m, 10.2, Mods::NONE, false);
    arm(&mut m, 10.2, Mods::NONE, true);
    tick(&mut m, 10.2 + OPEN_DELAY);
    at(&mut m, 11.0, "ctrl-g w");
    assert_eq!(
        title(m.which_key_armed(Mods::NONE, true, true)).as_deref(),
        Some("ctrl-g w ctrl-g"),
        "a latched ⌃G's popup kept open into the level"
    );
    at(&mut m, 11.5, "escape");
    arm(&mut m, 11.5, ctrl, false);
    tick(&mut m, 11.5 + OPEN_DELAY);
    at(&mut m, 12.2, "ctrl-c");
    assert_eq!(
        m.which_key_armed(ctrl, false, true),
        None,
        "a key that isn't a prefix hides it as a held one does"
    );
    tick(&mut m, 15.0);
    assert_eq!(
        m.which_key_armed(ctrl, false, true),
        None,
        "and it stays hidden while ctrl stays latched"
    );
    arm(&mut m, 15.0, Mods::NONE, false);
    arm(&mut m, 15.1, ctrl, false);
    tick(&mut m, 15.1 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key_armed(ctrl, false, true)).as_deref(),
        Some("ctrl"),
        "latched again: a new 500 ms"
    );
    at(&mut m, 16.0, "escape");
    arm(&mut m, 16.0, Mods::NONE, false);
    m.step(16.0, Action::Open(Popup::Palette));
    arm(&mut m, 16.0, Mods::NONE, true);
    tick(&mut m, 17.0);
    assert_eq!(m.which_key_armed(Mods::NONE, true, true), None);
}

#[test]
fn a_prefix_after_a_cancelling_key_shows_its_popup_on_ctrl_s_timer() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    hold(&mut m, 10.0, "ctrl");
    at(&mut m, 10.1, "ctrl-u");
    let fx = at(&mut m, 10.2, "ctrl-g");
    assert_eq!(wakes(&fx), [10.0 + OPEN_DELAY], "500 ms from ctrl");
    tick(&mut m, 10.0 + OPEN_DELAY - 0.01);
    assert_eq!(m.which_key(), None);
    let fx = tick(&mut m, 10.0 + OPEN_DELAY);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    assert_eq!(wakes(&fx), [10.0 + OPEN_DELAY + OPEN_FOR]);
    at(&mut m, 11.0, "t");
    assert_eq!(*m.mode(), Mode::Normal);
    tick(&mut m, 12.0);
    assert_eq!(
        m.which_key(),
        None,
        "the prefix ran: ctrl's popup stays cancelled"
    );

    hold(&mut m, 19.0, "");
    hold(&mut m, 20.0, "ctrl");
    tick(&mut m, 20.0 + OPEN_DELAY);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl"));
    at(&mut m, 21.0, "ctrl-u");
    tick(&mut m, 25.0);
    assert_eq!(m.which_key(), None);
    let fx = at(&mut m, 27.0, "ctrl-g");
    assert_eq!(
        title(m.which_key()).as_deref(),
        Some("ctrl-g"),
        "held past 500 ms: at once"
    );
    assert_eq!(wakes(&fx), [27.0 + OPEN_FOR], "5 s after it opened");
    tick(&mut m, 27.0 + OPEN_FOR - 0.01);
    assert_eq!(title(m.which_key()).as_deref(), Some("ctrl-g"));
    tick(&mut m, 27.0 + OPEN_FOR);
    assert_eq!(m.which_key(), None);
    assert!(matches!(m.mode(), Mode::Prefix { .. }));
}

#[test]
fn the_bar_s_ctrl_g_after_a_cancelling_key_shows_its_popup_on_ctrl_s_timer() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    let ctrl = Chord::parse("ctrl-x").unwrap().mods;
    arm(&mut m, 10.0, ctrl, false);
    at(&mut m, 10.1, "ctrl-u");
    let fx = arm(&mut m, 10.2, ctrl, true);
    assert_eq!(wakes(&fx), [10.0 + OPEN_DELAY], "500 ms from ctrl's tap");
    tick(&mut m, 10.0 + OPEN_DELAY - 0.01);
    assert_eq!(m.which_key_armed(ctrl, true, true), None);
    tick(&mut m, 10.0 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key_armed(ctrl, true, true)).as_deref(),
        Some("ctrl-g ctrl")
    );
    arm(&mut m, 11.0, ctrl, false);
    tick(&mut m, 12.0);
    assert_eq!(
        m.which_key_armed(ctrl, false, true),
        None,
        "⌃G turned off: ctrl's popup stays cancelled"
    );

    arm(&mut m, 19.0, Mods::NONE, false);
    arm(&mut m, 20.0, ctrl, false);
    tick(&mut m, 20.0 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key_armed(ctrl, false, true)).as_deref(),
        Some("ctrl")
    );
    at(&mut m, 21.0, "ctrl-u");
    tick(&mut m, 25.0);
    assert_eq!(m.which_key_armed(ctrl, false, true), None);
    let fx = arm(&mut m, 27.0, ctrl, true);
    assert_eq!(
        title(m.which_key_armed(ctrl, true, true)).as_deref(),
        Some("ctrl-g ctrl"),
        "latched past 500 ms: at once"
    );
    assert_eq!(wakes(&fx), [27.0 + OPEN_FOR], "5 s after it opened");
    at(&mut m, 28.0, "ctrl-g t");
    arm(&mut m, 28.0, ctrl, false);
    tick(&mut m, 29.0);
    assert_eq!(
        m.which_key_armed(ctrl, false, true),
        None,
        "the prefix ran: ctrl's popup stays cancelled"
    );
}

#[test]
fn the_bar_s_ctrl_g_in_a_popup_leaves_a_cancelled_ctrl_s_popup_cancelled() {
    let mut core = one_tab();
    let mut m = connected(&mut core);
    m.set_keymap(
        model::Keymap::from_json(r#"{"popup": {"ctrl-j": "popup.down", "ctrl-k": "popup.up"}}"#)
            .unwrap(),
    );
    let ctrl = Chord::parse("ctrl-x").unwrap().mods;
    m.step(10.0, Action::Open(Popup::Palette));
    arm(&mut m, 10.0, ctrl, false);
    tick(&mut m, 10.0 + OPEN_DELAY);
    assert_eq!(
        title(m.which_key_armed(ctrl, false, true)).as_deref(),
        Some("ctrl")
    );
    at(&mut m, 11.0, "ctrl-j");
    assert_eq!(m.which_key_armed(ctrl, false, true), None);
    arm(&mut m, 12.0, ctrl, true);
    tick(&mut m, 13.0);
    assert_eq!(
        m.which_key_armed(ctrl, true, true),
        None,
        "⌃G lists no prefix in a popup: ctrl's stays cancelled"
    );
}
