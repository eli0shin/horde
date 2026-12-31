//! Moving a selection's ends as two thumbs on the keyboard do.

use std::time::Instant;

use terminal::{Config, Scroll, SelectAction, SelectEvent, Vt};

const CELL: f32 = 10.0;
const LINE: f32 = 22.0;
const STILL: (f32, f32) = (0.0, 0.0);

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

fn lines(from: usize, to: usize) -> String {
    (from..=to).map(|i| format!("line {i}\r\n")).collect()
}

/// Selects the word at a cell as a long press does, then puts both thumbs down.
fn grab(vt: &mut Vt, col: u16, row: u16) {
    for action in [SelectAction::Press, SelectAction::Release] {
        let at = (
            f32::from(col) * CELL + 2.0,
            f32::from(row) * LINE + LINE / 2.0,
        );
        let event = SelectEvent {
            clicks: 2,
            ..SelectEvent::new(action, at.0, at.1)
        };
        vt.select(&event, Instant::now());
    }
    vt.grab_ends();
}

fn cells(cols: f32, rows: f32) -> (f32, f32) {
    (cols * CELL, rows * LINE)
}

fn text(vt: &Vt) -> String {
    vt.selection_text().expect("a selection")
}

#[test]
fn each_end_moves_by_characters_and_lines_from_where_it_is() {
    let mut vt = vt(5, "one two three\r\nfour five six");
    grab(&mut vt, 5, 0);
    assert_eq!(text(&vt), "two");
    vt.move_ends([cells(-4.0, 0.0), STILL]);
    assert_eq!(text(&vt), "one two");
    vt.move_ends([STILL, cells(2.0, 1.0)]);
    assert_eq!(text(&vt), "one two three\nfour five");
    vt.move_ends([cells(4.0, 0.0), cells(1.0, -1.0)]);
    assert_eq!(text(&vt), "two th");
}

#[test]
fn a_slow_slide_moves_as_far_as_the_same_slide_at_once() {
    let mut vt = vt(5, "one two three\r\nfour five six");
    grab(&mut vt, 5, 0);
    for _ in 0..40 {
        vt.move_ends([STILL, (1.0, 0.0)]);
    }
    assert_eq!(text(&vt), "two thr");
    for _ in 0..40 {
        vt.move_ends([STILL, (-1.0, 0.0)]);
    }
    assert_eq!(text(&vt), "two");
}

#[test]
fn going_along_a_line_takes_an_end_to_the_middle_of_it() {
    let mut vt = vt(5, "one two three\r\nfour five six");
    grab(&mut vt, 5, 0);
    vt.move_ends([STILL, cells(0.0, 0.4)]);
    vt.move_ends([STILL, (4.0, 0.0)]);
    vt.move_ends([STILL, (-4.0, 0.0)]);
    vt.move_ends([STILL, cells(0.0, 0.2)]);
    assert_eq!(
        text(&vt),
        "two three\nfour fi",
        "a thumb trembling sideways"
    );
    vt.grab_ends();
    vt.move_ends([STILL, cells(0.0, -1.0)]);
    vt.move_ends([STILL, cells(0.0, 0.4)]);
    vt.move_ends([STILL, cells(2.0, 0.0)]);
    vt.move_ends([STILL, cells(0.0, 0.4)]);
    assert_eq!(text(&vt), "two t", "the first 0.4 is forgotten");
    vt.move_ends([STILL, cells(0.0, 0.2)]);
    assert_eq!(text(&vt), "two three\nfour five");
}

#[test]
fn an_end_just_past_a_lines_edge_goes_back_only_when_meant() {
    let words = "one two three\r\nfour five six\r\nseven eight nine";
    for way in [1.0, -1.0] {
        let mut vt = vt(5, words);
        grab(&mut vt, 5, 1);
        let on = |vt: &Vt| text(vt) != "five";
        assert!(!on(&vt));
        vt.move_ends([STILL, cells(0.0, 0.55 * way)]);
        assert!(on(&vt));
        vt.move_ends([STILL, cells(0.0, -0.15 * way)]);
        assert!(on(&vt), "a little drift back");
        vt.move_ends([STILL, cells(0.0, -0.15 * way)]);
        assert!(!on(&vt), "meant");

        vt.move_ends([STILL, cells(0.0, 0.75 * way)]);
        assert!(on(&vt));
        vt.move_ends([STILL, cells(0.0, 0.25 * way)]);
        vt.move_ends([STILL, cells(0.0, -0.8 * way)]);
        assert!(!on(&vt), "from further in, at the edge");
    }
}

#[test]
fn an_end_goes_past_the_other_and_back() {
    let mut vt = vt(5, "one two three");
    grab(&mut vt, 5, 0);
    vt.move_ends([STILL, cells(-2.0, 0.0)]);
    assert_eq!(text(&vt), "t", "a character stays selected");
    vt.move_ends([STILL, cells(-4.0, 0.0)]);
    assert_eq!(text(&vt), "one t");
    vt.move_ends([cells(1.0, 0.0), STILL]);
    assert_eq!(text(&vt), "one tw", "each thumb keeps its own end");
    vt.move_ends([STILL, cells(6.0, 0.0)]);
    assert_eq!(text(&vt), "wo");
}

#[test]
fn an_end_pushed_past_an_edge_turns_back_at_once() {
    let words = "aaaaa bbbbb ccccc dd\r\n".repeat(3) + "aaaaa bbbbb ccccc dd";
    // An alternate screen, which has nothing to scroll to.
    let mut vt = vt(4, &format!("\x1b[?1049h\x1b[H{words}"));
    let far = 300.0;
    let end = |vt: &mut Vt| {
        let snap = vt.snapshot();
        let row = snap.screen.iter().rposition(|row| row.selection.is_some());
        let row = row.expect("a selection");
        (snap.screen[row].selection.unwrap().1, row)
    };
    let start = |vt: &mut Vt| {
        let snap = vt.snapshot();
        let row = snap.screen.iter().position(|row| row.selection.is_some());
        let row = row.expect("a selection");
        (snap.screen[row].selection.unwrap().0, row)
    };
    grab(&mut vt, 7, 1);
    vt.move_ends([STILL, (far, 0.0)]);
    assert_eq!(end(&mut vt), (19, 1));
    vt.move_ends([STILL, (-0.6 * CELL, 0.0)]);
    assert_eq!(end(&mut vt), (18, 1), "from the right");
    vt.move_ends([STILL, (0.0, far)]);
    assert_eq!(end(&mut vt), (18, 3));
    vt.move_ends([STILL, (0.0, -0.6 * LINE)]);
    assert_eq!(end(&mut vt), (18, 2), "from the bottom");
    vt.move_ends([(-far, 0.0), STILL]);
    assert_eq!(start(&mut vt), (0, 1));
    vt.move_ends([(0.6 * CELL, 0.0), STILL]);
    assert_eq!(start(&mut vt), (1, 1), "from the left");
    vt.move_ends([(0.0, -far), STILL]);
    assert_eq!(start(&mut vt), (1, 0));
    vt.move_ends([(0.0, 0.6 * LINE), STILL]);
    assert_eq!(start(&mut vt), (1, 1), "from the top");
    assert_eq!(vt.snapshot().scrollbar.total, 4, "nothing scrolled");
}

#[test]
fn a_shell_scrolls_a_line_for_each_line_past_its_top_or_bottom() {
    let mut vt = vt(5, &lines(1, 20));
    let bottom = vt.snapshot().scrollbar.offset;
    grab(&mut vt, 1, 1);
    assert_eq!(text(&vt), "line");
    vt.move_ends([cells(0.0, -4.0), STILL]);
    assert_eq!(vt.snapshot().scrollbar.offset, bottom - 3);
    assert_eq!(vt.snapshot().line(0), "line 14");
    assert_eq!(text(&vt), "line 14\nline 15\nline 16\nline 17\nline");
    vt.move_ends([cells(0.0, 1.0), STILL]);
    assert_eq!(vt.snapshot().scrollbar.offset, bottom - 3, "it's in view");
    assert!(text(&vt).starts_with("line 15\n"));
    vt.move_ends([cells(0.0, -100.0), STILL]);
    assert_eq!(vt.snapshot().scrollbar.offset, 0);
    assert!(text(&vt).starts_with("line 1\n"));
    vt.move_ends([cells(0.0, 0.6), STILL]);
    assert!(text(&vt).starts_with("line 2\n"), "it turns back at once");

    vt.scroll(Scroll::Top);
    grab(&mut vt, 1, 3);
    vt.move_ends([STILL, cells(0.0, 3.0)]);
    assert_eq!(vt.snapshot().scrollbar.offset, 2);
    assert_eq!(text(&vt), "line 4\nline 5\nline 6\nline");
    vt.move_ends([STILL, cells(0.0, 100.0)]);
    assert!(vt.snapshot().scrollbar.at_bottom);
}

#[test]
fn printed_lines_leave_both_ends_on_their_text() {
    let mut vt = vt(5, &lines(1, 4));
    grab(&mut vt, 1, 1);
    vt.move_ends([STILL, cells(0.0, 1.0)]);
    assert_eq!(text(&vt), "line 2\nline");
    vt.write(lines(5, 12).as_bytes());
    assert_eq!(text(&vt), "line 2\nline", "both are out of sight");
    let offset = vt.snapshot().scrollbar.offset;
    vt.move_ends([STILL, cells(0.4, 0.9)]);
    assert_eq!(text(&vt), "line 2\nline", "a thumb at rest");
    assert_eq!(vt.snapshot().scrollbar.offset, offset);
    vt.move_ends([STILL, cells(0.0, 0.2)]);
    assert_eq!(text(&vt), "line 2\nline 3\nline");
    assert_eq!(vt.snapshot().line(0), "line 4", "the view goes to it");
}

#[test]
fn a_selection_goes_only_when_all_of_its_text_does() {
    let screen = |rows: usize| -> String {
        let rows = (1..=rows).map(|row| format!("\x1b[{row};1Hword{row} x"));
        format!("\x1b[?1049h{}", rows.collect::<String>())
    };
    for (row, stays) in [(4, false), (20, true), (34, true)] {
        let mut vt = vt(40, &screen(40));
        grab(&mut vt, 1, row);
        let word = format!("word{}", row + 1);
        assert_eq!(text(&vt), word);
        // The on-screen keyboard comes up over a program that fills the screen.
        vt.resize(20, 20, CELL as u32, LINE as u32);
        let snap = vt.snapshot();
        assert_eq!(snap.selected, stays, "{word}");
        assert_eq!(vt.selection_text(), stays.then_some(word));
        let shown = snap.screen.iter().any(|row| row.selection.is_some());
        assert_eq!(shown, stays);
    }
    let mut vt = vt(40, &screen(40));
    grab(&mut vt, 1, 4);
    vt.move_ends([STILL, cells(0.0, 25.0)]);
    vt.resize(20, 20, CELL as u32, LINE as u32);
    assert!(vt.snapshot().selected);
    assert!(text(&vt).ends_with("word29 x\nword3"), "{:?}", text(&vt));
}

/// Selects two words on a line of their own, a line below the top.
fn grab_two(vt: &mut Vt) {
    grab(vt, 1, 1);
    vt.move_ends([STILL, cells(2.0, 0.0)]);
    assert_eq!(text(vt), "line 2");
}

#[test]
fn a_selection_scrolled_off_a_screen_with_no_scrollback_goes() {
    let mut vt = vt(5, &format!("\x1b[?1049h\x1b[H{}", lines(1, 4)));
    grab_two(&mut vt);
    vt.write(b"line 5\r\n");
    assert!(vt.snapshot().selected);
    assert_eq!(text(&vt), "line 2", "on the top line");
    vt.write(b"line 6\r\n");
    assert!(!vt.snapshot().selected);
    assert_eq!(vt.selection_text(), None);
}

#[test]
fn a_selection_whose_first_lines_scroll_away_keeps_the_others() {
    let mut vt = vt(5, &format!("\x1b[?1049h\x1b[H{}", lines(1, 4)));
    grab_two(&mut vt);
    vt.move_ends([STILL, cells(0.0, 1.0)]);
    vt.write(b"line 5\r\nline 6\r\n");
    assert!(vt.snapshot().selected);
    assert_eq!(text(&vt), "line 3");
}

#[test]
fn one_letter_scrolled_off_leaves_nothing_selected() {
    let mut vt = vt(5, "\x1b[?1049h\x1b[Hone\r\na\r\ndog\r\n");
    grab(&mut vt, 0, 1);
    assert_eq!(text(&vt), "a");
    vt.write(b"\x1b[5;1H\r\n");
    assert!(vt.snapshot().selected);
    assert_eq!(text(&vt), "a");
    vt.write(b"\r\n");
    assert!(!vt.snapshot().selected);
}

#[test]
fn one_letter_left_of_a_selection_stays_selected() {
    let mut vt = vt(5, "\x1b[?1049h\x1b[Hone\r\ntwo\r\n");
    grab(&mut vt, 1, 0);
    vt.move_ends([STILL, cells(-2.0, 1.0)]);
    assert_eq!(text(&vt), "one\nt");
    vt.write(b"\x1b[5;1H\r\n");
    assert!(vt.snapshot().selected);
    assert_eq!(text(&vt), "t");
    vt.write(b"\r\n");
    assert!(!vt.snapshot().selected);
}

#[test]
fn a_selection_dropped_from_a_full_scrollback_goes() {
    let mut vt = vt(5, &lines(1, 4));
    grab_two(&mut vt);
    vt.write(lines(5, 200).as_bytes());
    assert!(vt.snapshot().selected);
    assert_eq!(text(&vt), "line 2", "it's in the scrollback");
    vt.write(lines(201, 20_000).as_bytes());
    assert!(!vt.snapshot().selected);
    vt.move_ends([STILL, cells(1.0, 0.0)]);
    assert_eq!(vt.selection_text(), None);
}

#[test]
fn with_nothing_selected_there_are_no_ends_to_move() {
    let mut vt = vt(5, "one two");
    vt.grab_ends();
    vt.move_ends([cells(1.0, 1.0), cells(1.0, 1.0)]);
    assert!(!vt.snapshot().selected);
}
