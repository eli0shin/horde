//! What happens to a selection whose text leaves the terminal.

use std::time::Instant;

use terminal::{Config, SelectAction, SelectEvent, Vt};

const CELL: f32 = 10.0;
const LINE: f32 = 22.0;

fn vt(rows: u16, text: &str) -> Vt {
    let mut vt = Vt::new(&Config {
        cols: 20,
        rows,
        cell_width: CELL as u32,
        cell_height: LINE as u32,
        ..Config::default()
    });
    vt.write(text.as_bytes());
    vt
}

/// A program that fills the screen, which has no scrollback.
fn full_screen(rows: u16, text: &str) -> Vt {
    vt(rows, &format!("\x1b[?1049h\x1b[H{text}"))
}

fn lines(from: usize, to: usize) -> String {
    (from..=to).map(|i| format!("line {i}\r\n")).collect()
}

fn send(vt: &mut Vt, action: SelectAction, clicks: u32, (x, y): (f32, f32)) {
    let event = SelectEvent {
        clicks,
        ..SelectEvent::new(action, x, y)
    };
    vt.select(&event, Instant::now());
}

/// Selects the word at a cell, as a long press does.
fn hold(vt: &mut Vt, (col, row): (u16, u16)) {
    let at = (
        f32::from(col) * CELL + 2.0,
        f32::from(row) * LINE + LINE / 2.0,
    );
    send(vt, SelectAction::Press, 2, at);
    send(vt, SelectAction::Release, 2, at);
}

/// Selects from one cell to another, both included.
fn drag(vt: &mut Vt, from: (u16, u16), to: (u16, u16)) {
    let at = |(col, row): (u16, u16), x: f32| {
        (
            f32::from(col) * CELL + x,
            f32::from(row) * LINE + LINE / 2.0,
        )
    };
    send(vt, SelectAction::Press, 1, at(from, 1.0));
    send(vt, SelectAction::Drag, 1, at(to, CELL - 1.0));
    send(vt, SelectAction::Release, 1, at(to, CELL - 1.0));
}

#[track_caller]
fn stays(vt: &mut Vt, text: &str) {
    let snap = vt.snapshot();
    assert!(snap.selected);
    assert_eq!(vt.selection_text().as_deref(), Some(text));
}

#[track_caller]
fn goes(vt: &mut Vt) {
    let snap = vt.snapshot();
    assert!(!snap.selected);
    assert!(snap.screen.iter().all(|row| row.selection.is_none()));
    assert_eq!(vt.selection_text(), None);
}

#[test]
fn the_keyboard_over_a_full_screen_program_takes_only_a_selection_all_above_it() {
    let rows: String = (1..=40)
        .map(|row| format!("\x1b[{row};1Hword{row} x"))
        .collect();
    let shrunk = |from, to| {
        let mut vt = full_screen(40, &rows);
        drag(&mut vt, from, to);
        assert!(vt.snapshot().selected);
        vt.resize(20, 20, CELL as u32, LINE as u32);
        vt
    };
    goes(&mut shrunk((0, 4), (4, 4)));
    goes(&mut shrunk((0, 4), (0, 4)));
    goes(&mut shrunk((0, 4), (4, 19)));
    stays(&mut shrunk((0, 20), (5, 20)), "word21");
    stays(&mut shrunk((0, 34), (5, 34)), "word35");
    let mut across = shrunk((0, 4), (4, 20));
    assert!(across.snapshot().selected);
    let text = across.selection_text().expect("its last lines");
    assert!(text.ends_with("word2"), "{text:?}");
}

#[test]
fn a_selection_scrolled_off_a_screen_with_no_scrollback_goes() {
    let mut vt = full_screen(5, &lines(1, 4));
    drag(&mut vt, (0, 1), (5, 1));
    vt.write(b"line 5\r\n");
    stays(&mut vt, "line 2");
    vt.write(b"line 6\r\n");
    goes(&mut vt);
}

#[test]
fn a_selection_whose_first_lines_scroll_away_keeps_the_others() {
    let mut vt = full_screen(5, &lines(1, 4));
    drag(&mut vt, (0, 1), (5, 2));
    vt.write(b"line 5\r\nline 6\r\n");
    stays(&mut vt, "line 3");
}

#[test]
fn one_letter_scrolled_off_leaves_nothing_selected() {
    let mut vt = full_screen(5, "one\r\na\r\ndog\r\n");
    hold(&mut vt, (0, 1));
    vt.write(b"\x1b[5;1H\r\n");
    stays(&mut vt, "a");
    vt.write(b"\r\n");
    goes(&mut vt);
}

#[test]
fn one_letter_left_of_a_selection_stays_selected() {
    let mut vt = full_screen(5, "one\r\ntwo\r\n");
    drag(&mut vt, (0, 0), (0, 1));
    vt.write(b"\x1b[5;1H\r\n");
    stays(&mut vt, "t");
    vt.write(b"\r\n");
    goes(&mut vt);
}

#[test]
fn a_selection_dropped_from_a_full_scrollback_goes() {
    let mut vt = vt(5, &lines(1, 4));
    drag(&mut vt, (0, 1), (5, 1));
    vt.write(lines(5, 200).as_bytes());
    stays(&mut vt, "line 2");
    vt.write(lines(201, 20_000).as_bytes());
    goes(&mut vt);
}

#[test]
fn everything_selected_goes_only_with_its_last_line() {
    let mut vt = full_screen(3, "one\r\ntwo\r\nend");
    vt.select_all();
    vt.write(b"\r\n\r\n");
    stays(&mut vt, "end");
    vt.write(b"\r\n");
    goes(&mut vt);
}

#[test]
fn a_drag_held_past_the_top_selects_nothing_more_once_the_selection_is_cleared() {
    let mut vt = vt(5, &lines(1, 20));
    send(&mut vt, SelectAction::Press, 1, (5.0, 50.0));
    send(&mut vt, SelectAction::Drag, 1, (5.0, -30.0));
    let due = vt.autoscroll_deadline().expect("it scrolls");
    vt.clear_selection();
    assert!(!vt.autoscroll(due));
    goes(&mut vt);
}
