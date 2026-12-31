//! Two thumbs on Hordex, a keyboard, moving the ends of the terminal's selection.

use herdr_frontend::link::{Fake, Out};
use herdr_frontend::mobile::{Ends, Request, Thumbs};
use herdr_frontend::{State, fixtures};
use model::{Action, Mode, Popup};
use rune::{Key, KeyEvent, Mods, Runtime, TouchPhase};

use crate::mobile_input::{PAD, frames, hold, placed, runtime_on, tap, touch_now, unsettled};

const PANE: &str = "pn-1";
const NOWHERE: (f32, f32) = (0.0, 0.0);

/// A terminal of `hello world` with a word a third of the way down it selected by a long press.
fn selected(name: &str) -> (Runtime<State>, Fake) {
    let fake = fixtures::demo_core();
    let text = "hello world ".repeat(400).into_bytes();
    fake.core().screens.insert("t1".into(), text);
    let (mut rt, fake, _) = runtime_on(name, PAD, fake);
    tap(&mut rt, "pane-pn-1");
    long_press(&mut rt);
    assert!(rt.state.mobile_selects(rt.presented_focus_key()));
    (rt, fake)
}

fn long_press(rt: &mut Runtime<State>) {
    let pane = placed(rt, "pane-pn-1");
    let at = (pane[0] + pane[2] / 2.0, pane[1] + pane[3] / 3.0);
    touch_now(rt, 1, TouchPhase::Started, at.0, at.1);
    hold(rt, 0.8);
    touch_now(rt, 1, TouchPhase::Ended, at.0, at.1);
    rt.state.settle();
    frames(rt, 3);
}

fn said(drag: u16, start: (f32, f32), end: (f32, f32)) -> Thumbs {
    Thumbs {
        drag,
        down: true,
        start,
        end,
    }
}

fn say(rt: &mut Runtime<State>, said: Thumbs) {
    rt.update(|s, tx| s.mobile_thumbs(said, tx));
    rt.state.settle();
    frames(rt, 2);
}

fn lift(rt: &mut Runtime<State>, last: Thumbs) {
    say(
        rt,
        Thumbs {
            down: false,
            ..last
        },
    );
}

fn ends(rt: &Runtime<State>) -> Ends {
    rt.state.mobile_selection_ends(PANE).expect("a selection")
}

fn dragging(rt: &Runtime<State>) -> bool {
    rt.state.mobile().unwrap().thumbs.is_some()
}

fn menu(rt: &Runtime<State>) -> bool {
    rt.find("mobile-edit-menu").is_some()
}

/// How many cells right and rows down the start and the end went.
fn moved(rt: &Runtime<State>, from: Ends) -> [(i32, i32); 2] {
    let (cell, _) = rt.state.face(2.0).cell_pt();
    let now = ends(rt);
    [(from.start, now.start), (from.end, now.end)].map(|(was, to)| {
        (
            ((to.0 - was.0) / cell).round() as i32,
            ((to.1 - was.1) / from.height).round() as i32,
        )
    })
}

#[test]
fn the_thumbs_move_the_ends_and_the_menu_is_back_once_both_lift() {
    let (mut rt, _) = selected("thumbs");
    let from = ends(&rt);
    let (cell, _) = rt.state.face(2.0).cell_pt();
    let row = from.height;
    assert!(menu(&rt));
    say(&mut rt, said(7, NOWHERE, NOWHERE));
    assert!(!menu(&rt), "it would cover the lines");
    assert!(rt.find("mobile-handle-start").is_some());
    assert_eq!(moved(&rt, from), [(0, 0), (0, 0)], "nothing jumps");
    say(&mut rt, said(7, NOWHERE, (3.0 * cell, 0.0)));
    assert_eq!(moved(&rt, from), [(0, 0), (3, 0)]);
    // The one between was lost.
    let last = said(7, (-2.0 * cell, -row), (5.0 * cell, 2.0 * row));
    say(&mut rt, last);
    assert_eq!(moved(&rt, from), [(-2, -1), (5, 2)]);
    lift(&mut rt, last);
    assert_eq!(moved(&rt, from), [(-2, -1), (5, 2)]);
    assert!(menu(&rt) && !dragging(&rt));

    say(&mut rt, said(8, NOWHERE, (cell, 0.0)));
    assert_eq!(moved(&rt, from), [(-2, -1), (6, 2)], "the next drag");
    lift(&mut rt, said(8, NOWHERE, (cell, 0.0)));
    rt.state.take_mobile_requests();
    tap(&mut rt, "mobile-edit-copy");
    rt.state.settle();
    frames(&mut rt, 2);
    let requests = rt.state.take_mobile_requests();
    let copied =
        |r: &Request| matches!(r, Request::Copy(text) if text.contains("hello world hello"));
    assert!(requests.iter().any(copied), "{requests:?}");
    assert!(!rt.state.mobile_selects(rt.presented_focus_key()));
}

#[test]
fn a_message_after_its_drag_is_over_moves_nothing() {
    let (mut rt, _) = selected("thumbs-late");
    let from = ends(&rt);
    say(&mut rt, said(7, NOWHERE, NOWHERE));
    lift(&mut rt, said(7, NOWHERE, NOWHERE));
    say(&mut rt, said(7, NOWHERE, (90.0, 0.0)));
    assert_eq!(moved(&rt, from), [(0, 0), (0, 0)]);
    assert!(!dragging(&rt) && menu(&rt));
}

#[test]
fn a_drag_with_nothing_selected_never_takes_a_later_selection() {
    let (mut rt, _) = selected("thumbs-none");
    rt.update(|s, tx| s.mobile_back(tx));
    rt.state.settle();
    frames(&mut rt, 2);
    assert!(!rt.state.mobile_selects(rt.presented_focus_key()));
    say(&mut rt, said(7, NOWHERE, (30.0, 0.0)));
    assert!(!dragging(&rt));
    long_press(&mut rt);
    let from = ends(&rt);
    say(&mut rt, said(7, NOWHERE, (90.0, 0.0)));
    assert_eq!(moved(&rt, from), [(0, 0), (0, 0)]);
    say(&mut rt, said(8, NOWHERE, (90.0, 0.0)));
    assert!(dragging(&rt));
}

#[test]
fn a_key_typed_ends_the_drag_and_the_selection_and_no_message_reaches_the_terminal() {
    let (mut rt, fake) = selected("thumbs-typed");
    let from = fake.sent_to("t1").len();
    let typed = |fake: &Fake| -> Vec<u8> {
        let sent = fake.sent_to("t1");
        let bytes = |out: &Out| match out {
            Out::Input(bytes) => Some(bytes.clone()),
            _ => None,
        };
        sent[from..].iter().filter_map(bytes).flatten().collect()
    };
    say(&mut rt, said(7, NOWHERE, (30.0, 0.0)));
    assert_eq!(typed(&fake), b"");
    rt.key(KeyEvent {
        key: Key::Text("a".into()),
        mods: Mods::default(),
    });
    rt.state.settle();
    frames(&mut rt, 3);
    assert_eq!(typed(&fake), b"a");
    let mobile = rt.state.mobile().unwrap();
    assert_eq!((mobile.thumbs, &mobile.selection), (None, &None));
    assert!(!menu(&rt));
    say(&mut rt, said(7, NOWHERE, (60.0, 0.0)));
    assert_eq!(rt.state.mobile_selection_ends(PANE), None);
}

#[test]
fn the_program_clearing_the_selection_ends_the_drag() {
    let (mut rt, fake) = selected("thumbs-cleared");
    say(&mut rt, said(7, NOWHERE, NOWHERE));
    fake.output("t1", b"\x1bcgone");
    rt.state.settle();
    frames(&mut rt, 3);
    assert!(!dragging(&rt) && !menu(&rt));
    assert!(!rt.state.mobile_selects(rt.presented_focus_key()));
}

#[test]
fn a_touch_on_a_handle_ends_the_drag() {
    let (mut rt, _) = selected("thumbs-handle");
    say(&mut rt, said(7, NOWHERE, NOWHERE));
    let (x, y) = rt.find("mobile-handle-end").unwrap();
    touch_now(&mut rt, 2, TouchPhase::Started, x + 12.0, y);
    frames(&mut rt, 2);
    assert!(!dragging(&rt));
    touch_now(&mut rt, 2, TouchPhase::Ended, x + 12.0, y);
}

/// It sends a press, which clears the selection, and then a drag, which selects again.
#[test]
fn a_touched_handle_stays_when_the_terminal_shows_the_press_alone() {
    let (mut rt, _) = selected("thumbs-press");
    let (x, y) = rt.find("mobile-handle-end").unwrap();
    touch_now(&mut rt, 2, TouchPhase::Started, x + 12.0, y);
    frames(&mut rt, 2);
    let address = rt.state.model.world().address_of(PANE).unwrap().to_owned();
    let mut shows = |select_seq: u64| {
        let viewer = rt.state.viewers.get_mut(&address).unwrap();
        let snapshot = &mut viewer.pane.as_mut().unwrap().snapshot;
        snapshot.selected = false;
        snapshot.select_seq = select_seq;
        rt.update(|s, tx| {
            s.pump(tx.clock());
        });
        rt.state.mobile().unwrap().selection.is_some()
    };
    assert!(shows(3), "the long press was 1 and 2, this one is 3");
    assert!(!shows(4), "and its drag 4");
}

#[test]
fn leaving_the_app_ends_the_drag_and_keeps_the_selection() {
    let (mut rt, _) = selected("thumbs-away");
    say(&mut rt, said(7, NOWHERE, NOWHERE));
    rt.state.pause();
    assert!(!dragging(&rt));
    assert!(rt.state.mobile().unwrap().selection.is_some());
}

#[test]
fn a_popup_over_the_terminal_takes_its_selection_from_the_thumbs() {
    let (mut rt, _) = selected("thumbs-popup");
    rt.update(|s, tx| s.act(Action::Open(Popup::SpacePicker), tx));
    frames(&mut rt, 3);
    assert!(matches!(rt.state.model.mode(), Mode::Popup(_)));
    assert!(!rt.state.mobile_selects(rt.presented_focus_key()));
    let from = ends(&rt);
    say(&mut rt, said(7, NOWHERE, (90.0, 0.0)));
    assert_eq!(moved(&rt, from), [(0, 0), (0, 0)]);
    rt.update(|s, tx| s.mobile_back(tx));
    rt.update(|s, tx| s.mobile_back(tx));
    frames(&mut rt, 3);
}

#[test]
fn a_long_press_on_a_blank_spot_keeps_the_menu_though_a_word_was_selected() {
    let fake = fixtures::demo_core();
    fake.core()
        .screens
        .insert("t1".into(), b"hello world".to_vec());
    let (mut rt, _) = unsettled("thumbs-blank", PAD, &fake);
    let shown = |rt: &Runtime<State>| {
        let address = rt.state.model.world().address_of(PANE).unwrap();
        let pane = rt.state.viewers.get(address).unwrap().pane.as_ref();
        pane.map(|pane| (pane.snapshot.selected, pane.snapshot.select_seq))
    };
    until(&mut rt, "the text", |rt| {
        let address = rt.state.model.world().address_of(PANE);
        address
            .and_then(|a| rt.state.viewers.get(a)?.pane.as_ref())
            .is_some_and(|pane| pane.snapshot.line(0) == "hello world")
    });
    let grid = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains("pane-pn-1/"))
        .expect("t1's grid")
        .rect;
    let press = |rt: &mut Runtime<State>, at: (f32, f32)| {
        touch_now(rt, 1, TouchPhase::Started, at.0, at.1);
        hold(rt, 0.8);
        touch_now(rt, 1, TouchPhase::Ended, at.0, at.1);
    };
    press(&mut rt, (grid[0] + 12.0, grid[1] + 8.0));
    until(&mut rt, "the word", |rt| shown(rt) == Some((true, 2)));
    assert!(menu(&rt));
    press(&mut rt, (grid[0] + 12.0, grid[1] + grid[3] / 2.0));
    until(&mut rt, "nothing selected", |rt| {
        shown(rt) == Some((false, 4))
    });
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
