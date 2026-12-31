//! When a selection made by touch ends, and when it stays.

use herdr_frontend::link::Fake;
use herdr_frontend::{State, fixtures};
use rune::{Key, KeyEvent, Mods, Runtime, TouchPhase};

use crate::mobile_input::{PAD, frames, hold, placed, runtime_on, tap, touch_now, unsettled};

const PANE: &str = "pn-1";

/// A program that fills the screen with words.
fn full_screen(name: &str) -> (Runtime<State>, Fake) {
    let (mut rt, fake, _) = runtime_on(name, PAD, fixtures::demo_core());
    tap(&mut rt, "pane-pn-1");
    let words = "hello world\r\n".repeat(200);
    fake.output("t1", format!("\x1b[?1049h\x1b[H{words}hello").as_bytes());
    settle(&mut rt);
    (rt, fake)
}

fn settle(rt: &mut Runtime<State>) {
    rt.state.settle();
    frames(rt, 3);
}

fn grid(rt: &Runtime<State>) -> [f32; 4] {
    let screen =
        |e: &rune::ElementInfo| e.key.as_deref() == Some("screen") && e.path.contains("pane-pn-1/");
    let found = rt.elements().into_iter().find(screen);
    found.expect("t1's grid").rect
}

/// Holds a spot on the terminal's left, `down` of the way from its top.
fn long_press(rt: &mut Runtime<State>, down: f32) {
    let grid = grid(rt);
    let at = (grid[0] + 12.0, grid[1] + 8.0 + (grid[3] - 16.0) * down);
    touch_now(rt, 1, TouchPhase::Started, at.0, at.1);
    hold(rt, 0.8);
    touch_now(rt, 1, TouchPhase::Ended, at.0, at.1);
}

fn menu(rt: &Runtime<State>) -> bool {
    rt.find("mobile-edit-menu").is_some()
}

#[track_caller]
fn stays(rt: &Runtime<State>) {
    assert!(rt.state.mobile().unwrap().selection.is_some());
    assert!(rt.state.mobile_selection_ends(PANE).is_some());
    assert!(menu(rt) && rt.find("mobile-handle-start").is_some());
}

#[track_caller]
fn ended(rt: &Runtime<State>) {
    assert_eq!(rt.state.mobile().unwrap().selection, None);
    assert_eq!(rt.state.mobile_selection_ends(PANE), None, "a highlight");
    assert!(!menu(rt) && rt.find("mobile-handle-start").is_none());
}

#[test]
fn the_keyboard_coming_up_ends_a_selection_only_when_it_takes_its_text() {
    for (name, down, kept) in [("top", 0.0, false), ("bottom", 0.9, true)] {
        let (mut rt, _) = full_screen(&format!("selection-keyboard-{name}"));
        long_press(&mut rt, down);
        settle(&mut rt);
        stays(&rt);
        let before = placed(&rt, "pane-pn-1");
        rt.set_keyboard_inset(300.0);
        frames(&mut rt, 3);
        settle(&mut rt);
        assert!(placed(&rt, "pane-pn-1")[3] < before[3] - 100.0);
        if kept {
            stays(&rt);
        } else {
            ended(&rt);
        }
    }
}

#[test]
fn a_program_scrolling_the_text_away_ends_the_selection() {
    let (mut rt, fake) = full_screen("selection-scrolled");
    long_press(&mut rt, 0.5);
    settle(&mut rt);
    fake.output("t1", b"\r\nmore");
    settle(&mut rt);
    stays(&rt);
    fake.output("t1", "\r\nmore".repeat(100).as_bytes());
    settle(&mut rt);
    ended(&rt);
}

#[test]
fn a_program_clearing_the_terminal_ends_the_selection() {
    let (mut rt, fake) = full_screen("selection-cleared");
    long_press(&mut rt, 0.5);
    settle(&mut rt);
    fake.output("t1", b"\x1bcgone");
    settle(&mut rt);
    ended(&rt);
}

#[test]
fn a_key_typed_ends_the_selection() {
    let (mut rt, _) = full_screen("selection-typed");
    long_press(&mut rt, 0.5);
    settle(&mut rt);
    stays(&rt);
    rt.key(KeyEvent {
        key: Key::Text("a".into()),
        mods: Mods::default(),
    });
    settle(&mut rt);
    ended(&rt);
}

/// Whether the selection is still there after the terminal shows none as of an event.
fn stays_as_of(rt: &mut Runtime<State>, select_seq: u64) -> bool {
    let address = rt.state.model.world().address_of(PANE).unwrap().to_owned();
    let viewer = rt.state.viewers.get_mut(&address).unwrap();
    let snapshot = &mut viewer.pane.as_mut().unwrap().snapshot;
    snapshot.selected = false;
    snapshot.select_seq = select_seq;
    rt.update(|s, tx| {
        s.pump(tx.clock());
    });
    rt.state.mobile().unwrap().selection.is_some()
}

/// It sends a press, which clears the selection, and then a drag, which selects again.
#[test]
fn a_touched_handle_stays_when_the_terminal_shows_the_press_alone() {
    let (mut rt, _) = full_screen("selection-press");
    long_press(&mut rt, 0.5);
    settle(&mut rt);
    let (x, y) = rt.find("mobile-handle-end").unwrap();
    touch_now(&mut rt, 2, TouchPhase::Started, x + 12.0, y);
    settle(&mut rt);
    let sent = rt.state.mobile().unwrap().select_seq;
    assert_eq!(sent, 4, "the long press was 1 and 2");
    assert!(stays_as_of(&mut rt, 3));
    assert!(!stays_as_of(&mut rt, 4));
}

#[test]
fn a_moving_handle_stays_until_the_terminal_has_its_last_move() {
    let (mut rt, _) = full_screen("selection-moving");
    long_press(&mut rt, 0.5);
    settle(&mut rt);
    let (x, y) = rt.find("mobile-handle-end").unwrap();
    touch_now(&mut rt, 2, TouchPhase::Started, x + 12.0, y);
    touch_now(&mut rt, 2, TouchPhase::Moved, x + 60.0, y);
    settle(&mut rt);
    let sent = rt.state.mobile().unwrap().select_seq;
    assert!(sent > 4, "{sent}");
    assert!(stays_as_of(&mut rt, sent - 1), "the move selects again");
    assert!(!stays_as_of(&mut rt, sent));
}

#[test]
fn a_long_press_on_a_blank_spot_keeps_the_menu_though_a_word_was_selected() {
    let fake = fixtures::demo_core();
    let text = b"hello world".to_vec();
    fake.core().screens.insert("t1".into(), text);
    let (mut rt, _) = unsettled("selection-blank", PAD, &fake);
    let shown = |rt: &Runtime<State>| {
        let address = rt.state.model.world().address_of(PANE)?;
        let snapshot = &rt.state.viewers.get(address)?.pane.as_ref()?.snapshot;
        let text = snapshot.line(0) == "hello world";
        text.then_some((snapshot.selected, snapshot.select_seq))
    };
    until(&mut rt, "the text", |rt| shown(rt) == Some((false, 0)));
    long_press(&mut rt, 0.0);
    until(&mut rt, "the word", |rt| shown(rt) == Some((true, 2)));
    assert!(menu(&rt));
    long_press(&mut rt, 0.5);
    until(&mut rt, "nothing", |rt| shown(rt) == Some((false, 4)));
    assert!(menu(&rt), "it has Paste");
}

fn until(rt: &mut Runtime<State>, what: &str, done: impl Fn(&Runtime<State>) -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !done(rt) {
        assert!(std::time::Instant::now() < end, "never got {what}");
        std::thread::sleep(std::time::Duration::from_millis(2));
        frames(rt, 1);
    }
    frames(rt, 2);
}
