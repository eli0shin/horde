use herdr_frontend::link::Out;

use super::app::App;
use super::drawn::{drawn, is_ahead, read};
use super::rig::{Horde, Rig, press};
use super::*;

impl<H: Horde> Rig<H> {
    /// As iOS does when a keyboard moves the cursor: nothing past either end of the text. The
    /// answer is how far it went.
    pub fn moves(&mut self, by: isize) -> isize {
        let cursor = |phone: &Self| phone.field.borrow().selection().end as isize;
        let was = cursor(self);
        let typed = {
            let mut field = self.field.borrow_mut();
            let to = field.selection().end.checked_add_signed(by);
            let to = to.filter(|&to| to <= field.len());
            to.and_then(|to| field.select(to..to))
        };
        if let Some(typed) = typed {
            self.horde.enter(&self.field, typed);
        }
        let went = cursor(self) - was;
        self.frame();
        self.pause();
        went
    }

    /// A finger dragging the space bar, `by` characters in all.
    pub fn drags(&mut self, by: isize) {
        for _ in 0..by.abs() {
            self.moves(by.signum());
        }
    }

    /// The keyboard's text on each side of the cursor.
    pub fn sides(&self) -> (String, String) {
        let field = self.field.borrow();
        let cursor = field.selection().end;
        (field.text_in(0..cursor), field.text_in(cursor..field.len()))
    }

    #[track_caller]
    fn both_have(&self, before: &str, after: &str) {
        assert_eq!((&*self.before, &*self.after), (before, after), "Pi");
        assert_eq!(self.sides(), (before.into(), after.into()), "the keyboard");
    }
}

fn arrows(phone: &Phone) -> usize {
    let arrow = |out: &&Out| matches!(out, Out::Input(b) if ARROWS.contains(&b.as_slice()));
    phone.sent.iter().filter(arrow).count()
}

#[test]
fn a_drag_on_the_space_bar_moves_pis_cursor() {
    for lag in [1, 20, 60] {
        let mut phone = Phone::new(lag);
        phone.pi_has("fix the bug", "");
        phone.news.clear();
        phone.drags(-7);
        assert_eq!(phone.sides(), ("fix ".into(), "the bug".into()), "at once");
        phone.wait();
        phone.both_have("fix ", "the bug");
        phone.drags(4);
        phone.wait();
        phone.both_have("fix the ", "bug");
        assert_eq!(phone.news, [], "the keyboard follows its own moves");
    }
}

#[test]
fn whats_typed_after_a_move_goes_in_at_the_cursor_before_pi_has_moved_it() {
    for lag in [1, 20, 90] {
        let mut phone = Phone::new(lag);
        phone.pi_has("fix bug now", "");
        phone.news.clear();
        phone.drags(-7);
        phone.types("teh");
        phone.corrects("teh", "the");
        phone.types(" big x");
        phone.does(Field::delete);
        assert_eq!(phone.before == "fix bug now", lag > 1);
        let whole = ("fix the big ".to_owned(), "bug now".to_owned());
        assert_eq!((phone.sides(), phone.traits()), (whole, CORRECTS));
        phone.moves(7);
        phone.types("!");
        phone.wait();
        phone.both_have("fix the big bug now!", "");
        assert_eq!(phone.news, []);
    }
}

#[test]
fn the_app_moves_pis_cursor_and_types_there_on_a_slow_connection() {
    let mut phone = App::new(5);
    phone.pi_has("fix the bug", "");
    phone.lag = 30;
    phone.news.clear();
    phone.drags(-3);
    phone.types("big ");
    assert_eq!(phone.before, "fix the bug", "Pi has none of it yet");
    assert_eq!(phone.sides(), ("fix the big ".into(), "bug".into()));
    phone.wait();
    phone.both_have("fix the big ", "bug");
    assert_eq!(phone.news, []);
}

#[test]
fn a_lit_modifier_on_the_key_bar_waits_for_a_letter() {
    let mut phone = Phone::new(5);
    phone.pi_has("fix bug", "");
    phone.horde.shift();
    phone.drags(-3);
    phone.types("b");
    phone.wait();
    phone.both_have("fix B", "bug");
}

#[test]
fn a_move_past_the_line_sends_nothing() {
    let mut phone = Phone::new(5);
    phone.pi_has("ab", "cd");
    let sent = arrows(&phone);
    phone.moves(-3);
    phone.moves(3);
    assert_eq!(arrows(&phone), sent);
    phone.drags(-9);
    assert_eq!(arrows(&phone), sent + 2);
    phone.wait();
    phone.both_have("", "abcd");
}

#[test]
fn an_emoji_is_passed_in_one_move() {
    let mut phone = Phone::new(20);
    phone.pi_has("a👩‍👩‍👧é", "👍🏽b");
    let sent = arrows(&phone);
    phone.moves(-(units("👩‍👩‍👧é") as isize));
    assert_eq!(arrows(&phone), sent + 2);
    phone.wait();
    phone.both_have("a", "👩‍👩‍👧é👍🏽b");
    phone.moves(units("👩‍👩‍👧é👍🏽") as isize);
    phone.wait();
    phone.both_have("a👩‍👩‍👧é👍🏽", "b");
}

#[test]
fn a_drag_crosses_a_line_longer_than_pi_sends() {
    for lag in [1, 20] {
        let mut phone = Phone::new(lag);
        let line = "0123456789 word 🎉 ".repeat(50);
        phone.pi_has(&line, "");
        while !phone.before.is_empty() {
            let left = phone.before.len();
            phone.drags(-20);
            phone.wait();
            assert!(phone.before.len() < left, "stuck {left} from the start");
        }
        phone.types("x");
        phone.wait();
        assert_eq!((&*phone.before, &*phone.after), ("x", &*line));
        while !phone.after.is_empty() {
            let left = phone.after.len();
            phone.drags(20);
            phone.wait();
            assert!(phone.after.len() < left, "stuck {left} from the end");
        }
        phone.types("y");
        phone.wait();
        assert_eq!(phone.before, format!("x{line}y"));
    }
}

#[test]
fn a_drag_without_a_stop_crosses_a_long_line_on_a_slow_connection() {
    let mut phone = Phone::new(12);
    let line = "0123456789 word ".repeat(50);
    phone.pi_has(&line, "");
    phone.slow = 1;
    phone.drags(-600);
    let (before, after) = line.split_at(line.len() - 600);
    let (shown, rest) = phone.sides();
    assert!(before.ends_with(&shown) && after.starts_with(&rest));
    phone.wait();
    assert_eq!((&*phone.before, &*phone.after), (before, after));
}

#[test]
fn moves_ask_pi_nothing() {
    let mut phone = Phone::new(20);
    phone.pi_has("fix the bug", "");
    let questions = phone.questions;
    phone.drags(-5);
    phone.drags(3);
    phone.wait();
    assert_eq!(phone.questions, questions);
}

#[test]
fn an_arrow_on_the_key_bar_leaves_the_text_to_correct() {
    let mut phone = Phone::new(60);
    phone.pi_has("say teh now", "");
    phone.news.clear();
    (0..4).for_each(|_| press(&mut phone, Key::Left));
    assert_eq!(phone.sides(), ("say teh".into(), " now".into()));
    phone.corrects("teh", "the");
    press(&mut phone, Key::Right);
    phone.types("right ");
    phone.wait();
    phone.both_have("say the right ", "now");
}

#[test]
fn in_a_pi_whose_text_isnt_known_yet_the_cursor_moves_in_whats_typed() {
    let mut phone = Phone::new(60);
    phone.pi_has("say ", "");
    phone.ctrl('e');
    phone.types("teh bug");
    assert_eq!(phone.sides(), ("teh bug".into(), String::new()));
    phone.drags(-4);
    phone.corrects("teh", "the");
    phone.types(" ");
    phone.wait();
    phone.both_have("say the ", " bug");
    phone.ctrl('e');
    phone.types("n");
    (0..2).for_each(|_| press(&mut phone, Key::Left));
    assert_eq!(phone.text(), "", "only Pi knows what the cursor passed");
    phone.types("s");
    phone.wait();
    phone.both_have("say thes", " n bug");
}

#[test]
fn moves_held_for_the_connection_or_lost_with_it_are_made_once() {
    for lost in [false, true] {
        for reconnects in [false, true] {
            let mut phone = Phone::new(20);
            phone.pi_has("fix the bug", "");
            if lost {
                phone.drags(-3);
                phone.types("big ");
                phone.up.clear();
            }
            phone.stops_answering();
            phone.drags(-4);
            phone.types("x");
            phone.wait();
            assert_eq!(phone.before, "fix the bug");
            if reconnects || lost {
                phone.reconnects();
            } else {
                phone.answers_again();
            }
            phone.wait();
            let (before, after) = match lost {
                true => ("fix the x", "big bug"),
                false => ("fix the x", " bug"),
            };
            let before = if lost { before } else { "fix thex" };
            phone.both_have(before, after);
        }
    }
}

#[test]
fn a_shell_command_stays_one_with_the_cursor_before_it() {
    let mut phone = Phone::new(60);
    phone.types("!gti");
    phone.drags(-4);
    assert_eq!(phone.traits(), RAW);
    phone.types("so ");
    assert_eq!(phone.traits(), CORRECTS);
}

#[test]
fn nothing_moves_while_an_input_method_is_composing() {
    let mut phone = Phone::new(5);
    phone.pi_has("ab", "");
    phone.field.borrow_mut().mark("に");
    let sent = arrows(&phone);
    phone.moves(-1);
    assert_eq!(arrows(&phone), sent);
    assert_eq!(phone.text(), "abに");
}

#[test]
fn on_a_slow_connection_the_cursor_is_drawn_where_the_drag_takes_it() {
    let mut phone = Phone::new(40);
    phone.draws = true;
    phone.pi_has("fix the bug", " — now");
    let at = |phone: &Phone| read(drawn(phone)).1.1;
    for col in (4..11).rev() {
        phone.moves(-1);
        assert_eq!(at(&phone), col);
    }
    phone.drags(13);
    assert_eq!(at(&phone), 17);
    phone.drags(-6);
    phone.types("s");
    assert!(is_ahead(&phone));
    assert_eq!(
        read(drawn(&phone)),
        (vec!["fix the bugs — now".into()], (0, 12))
    );
    let ahead = read(drawn(&phone));
    phone.wait();
    assert!(!is_ahead(&phone));
    assert_eq!(read(drawn(&phone)), ahead);
}

const CELL: (f32, f32) = (8.0, 16.0);

/// Apple's keyboard, whose finger goes from one point to the next.
pub fn slides<H: Horde>(
    phone: &mut Rig<H>,
    rows: impl Into<Rows>,
    points: &[(f32, f32)],
) -> Vec<String> {
    phone.field.borrow_mut().grab((0.0, 0.0), CELL, rows);
    let mut befores = Vec::new();
    for &(cols, rows) in points {
        slides_to(phone, (cols * CELL.0, rows * CELL.1));
        befores.push(phone.sides().0);
    }
    phone.field.borrow_mut().let_go();
    befores
}

fn slides_to<H: Horde>(phone: &mut Rig<H>, at: (f32, f32)) {
    let typed = phone.field.borrow_mut().drag(at);
    if let Some(typed) = typed {
        phone.horde.enter(&phone.field, typed);
    }
    phone.frame();
}

#[test]
fn apples_keyboard_moves_the_cursor_as_far_as_the_finger_goes() {
    for lag in [1, 60] {
        let mut phone = Phone::new(lag);
        phone.pi_has("fix the bug", "");
        let points = [
            (-0.4, 0.0),
            (-3.0, 0.1),
            (-3.4, 0.0),
            (-7.0, 0.2),
            (-4.0, 0.0),
        ];
        let befores = slides(&mut phone, 38, &points);
        let expected = ["fix the bug", "fix the ", "fix the ", "fix ", "fix the"];
        assert_eq!(befores, expected);
        phone.types("n");
        phone.wait();
        phone.both_have("fix then", " bug");
    }
}

#[test]
fn a_finger_that_turns_back_at_an_end_moves_the_cursor_at_once() {
    let mut phone = Phone::new(5);
    phone.pi_has("ab", "cd");
    let points = [(-30.0, -9.0), (-29.0, -9.0), (60.0, 9.0), (59.0, 0.0)];
    assert_eq!(slides(&mut phone, 38, &points)[..2], ["", "a"]);
    phone.wait();
    phone.both_have("abcd", "");
}

#[test]
fn a_finger_going_up_and_down_crosses_the_rows_of_a_long_line() {
    let mut phone = Phone::new(20);
    // In rows of 9: "one two ", "three ", "four five ", "six".
    phone.pi_has("one two three four five six", "");
    let points = [
        (0.0, -1.0),
        (6.0, -1.0),
        (6.0, -2.0),
        (6.0, -1.0),
        (6.0, -3.0),
        (6.0, 0.0),
    ];
    let expected = [
        "one two three fou",
        "one two three four five",
        "one two three",
        "one two three four five",
        "one two",
        "one two three four five six",
    ];
    assert_eq!(slides(&mut phone, 9, &points), expected);
}

/// Frames that Pi's answers take, one after another. They arrive in bunches.
const UNEVEN: [usize; 7] = [2, 45, 8, 3, 30, 60, 1];

#[test]
fn a_thumbs_arc_on_apples_keyboard_never_takes_the_cursor_back() {
    let wrapped = "some words that wrap ".repeat(12);
    let lines = "a line of some thirty letters\n".repeat(8);
    for text in [wrapped, lines] {
        let (before, after) = text.split_at(145);
        let mut phone = with_lines(5, before, after);
        phone.field.borrow_mut().grab((0.0, 0.0), CELL, 38);
        for swing in 0..4 {
            for step in 1..=60 {
                let left = if swing % 2 == 0 { step } else { 60 - step } as f32;
                let was = phone.sides().0.len() as isize;
                phone.lag = UNEVEN[step % UNEVEN.len()];
                slides_to(&mut phone, (-2.0 * left, 0.8 * left));
                let went = phone.sides().0.len() as isize - was;
                let went = if swing % 2 == 0 { -went } else { went };
                assert!((0..=1).contains(&went), "{swing}, {step}: {went}");
            }
            let left = if swing % 2 == 0 { 15 } else { 0 };
            assert_eq!(phone.sides().0.len(), 145 - left);
        }
        phone.field.borrow_mut().let_go();
        phone.wait();
        phone.both_have(before, after);
    }
}

#[test]
fn a_finger_that_goes_up_after_sliding_along_crosses_a_row() {
    let mut phone = Phone::new(5);
    // In rows of 9: "one two ", "three ", "four five ", "six".
    phone.pi_has("one two three four five six", "");
    let along = (1..=12).map(|i| (i as f32 * -0.25, i as f32 * -0.05));
    let up = (1..=8).map(|i| (-3.0, -0.6 - i as f32 * 0.125));
    let points: Vec<(f32, f32)> = along.chain(up).collect();
    let befores = slides(&mut phone, 9, &points);
    assert_eq!(befores[11], "one two three four five ");
    assert_eq!(befores[19], "one two three ");
}

#[test]
fn a_slide_along_after_going_up_or_down_stays_on_its_row() {
    let text = "some words that wrap ".repeat(24);
    let (before, after) = text.split_at(250);
    let mut rows_changed = 0;
    for way in [-1.0, 1.0] {
        for far in 14..=64 {
            for (side, drift) in [(-1.0, -0.4), (-1.0, 0.4), (1.0, -0.4), (1.0, 0.4)] {
                let up = (1..=far).map(|i| (0.0, way * i as f32 / 32.0));
                let end = way * far as f32 / 32.0;
                let along = (1..=40).map(|i| {
                    let rows = i as f32 / 32.0;
                    (side * rows * CELL.1 / CELL.0, end + drift * rows)
                });
                let points: Vec<(f32, f32)> = up.chain(along).collect();
                let mut phone = with_lines(1, before, after);
                let befores = slides(&mut phone, 38, &points);
                let at: Vec<f32> = befores.iter().map(|b| b.len() as f32).collect();
                let slide = &at[far - 1..];
                rows_changed += usize::from((slide[0] - 250.0).abs() > 20.0);
                for step in slide.windows(2) {
                    let went = (step[1] - step[0]) * side;
                    assert!(
                        (0.0..=1.0).contains(&went),
                        "{end}, {side}, {drift}: {went}"
                    );
                }
            }
        }
    }
    assert!(rows_changed > 300, "{rows_changed}");
}

#[test]
fn a_finger_that_turns_back_from_the_middle_of_a_row_changes_rows_at_its_edge() {
    let text = "some words that wrap ".repeat(24);
    let (before, after) = text.split_at(250);
    let mut phone = with_lines(1, before, after);
    let points = [(0.0, -0.45), (0.0, -1.0), (0.0, -0.55), (0.0, -0.45)];
    let befores = slides(&mut phone, 38, &points);
    let at: Vec<usize> = befores.iter().map(String::len).collect();
    assert_eq!(at, [250, 213, 213, 250]);
}

#[test]
fn a_finger_that_goes_up_and_back_down_leaves_the_cursor_where_it_was() {
    let text = "some words that wrap ".repeat(24);
    let (before, after) = text.split_at(250);
    for step in [0.05, 0.1, 0.3, 0.5] {
        for turn in 5..=30 {
            let rows = turn as f32 / 8.0;
            let steps = (rows / step).ceil() as usize;
            let up = (1..=steps).map(|i| -(i as f32 * step).min(rows));
            let points: Vec<(f32, f32)> = up
                .clone()
                .chain(up.rev().skip(1))
                .chain([0.0])
                .map(|row| (0.0, row))
                .collect();
            let mut phone = with_lines(1, before, after);
            let befores = slides(&mut phone, 38, &points);
            assert!(befores.iter().any(|b| b.len() < 230), "{step}, {rows}");
            assert_eq!(befores.last().unwrap().len(), 250, "{step}, {rows}");
        }
    }
}

#[test]
fn late_and_uneven_answers_never_move_the_cursor_during_a_drag() {
    let wrapped = "some words that wrap ".repeat(40);
    let lines = "a line of it\n\n".repeat(40);
    for text in [wrapped, lines] {
        let (before, after) = text.split_at(300);
        let mut phone = with_lines(5, before, after);
        for (i, by) in [-1, 1, -3, 2, -1, -5, 4, 3]
            .into_iter()
            .cycle()
            .take(600)
            .enumerate()
        {
            phone.lag = UNEVEN[i % UNEVEN.len()];
            assert_eq!(phone.moves(by), by, "move {i}");
        }
        phone.wait();
        assert_eq!((&*phone.before, &*phone.after), (before, after));
        let (shown, rest) = phone.sides();
        assert!(before.ends_with(&shown) && after.starts_with(&rest));
        assert_eq!(phone.news, []);
    }
}

#[test]
fn a_finger_on_apples_keyboard_with_no_text_known_sends_nothing() {
    let mut phone = Phone::new(5);
    phone.focus(SHELL);
    phone.wait();
    phone.types("ls");
    slides(&mut phone, 38, &[(-2.0, 0.0), (3.0, -2.0)]);
    phone.wait();
    assert_eq!(phone.shell, b"ls");
}

#[test]
fn a_drag_goes_past_the_word_typed_before_pi_said_what_follows_it() {
    let mut phone = Phone::new(20);
    phone.pi_has("fix bug", "");
    phone.clicked = Some(("fix ".into(), "bug".into()));
    phone.taps();
    phone.types("teh");
    phone.wait();
    phone.news.clear();
    phone.drags(2);
    phone.wait();
    assert_eq!((&*phone.before, &*phone.after), ("fix tehbu", "g"));
    assert_eq!(phone.sides().1, "g");
}

#[test]
fn a_drag_crosses_a_long_line_without_a_space() {
    let mut phone = Phone::new(5);
    let line = "0123456789".repeat(56);
    phone.pi_has("", &line);
    for _ in 0..28 {
        phone.drags(20);
        phone.wait();
    }
    assert_eq!((&*phone.before, &*phone.after), (&*line, ""));
}

/// A Pi that says what's on every line of its prompt.
fn with_lines(lag: usize, before: &str, after: &str) -> Phone {
    let mut phone = Phone::new(lag);
    phone.lines = true;
    phone.pi_has(before, after);
    phone.news.clear();
    phone
}

#[test]
fn a_drag_goes_to_the_other_lines_and_whats_typed_goes_in_there() {
    for lag in [1, 20, 60] {
        let mut phone = with_lines(lag, "one\n\nthree", "\nfour");
        assert_eq!(phone.sides(), ("one\n\nthree".into(), "\nfour".into()));
        phone.drags(-7);
        assert_eq!(phone.sides(), ("one".into(), "\n\nthree\nfour".into()));
        phone.types(" teh");
        phone.corrects("teh", "the");
        phone.wait();
        phone.both_have("one the", "\n\nthree\nfour");
        phone.drags(10);
        phone.types("x");
        phone.wait();
        phone.both_have("one the\n\nthree\nfox", "ur");
        assert_eq!(phone.messages, [""; 0], "nothing is sent");
        assert_eq!(phone.news, [], "the keyboard follows its own moves");
    }
}

#[test]
fn the_app_drags_the_cursor_to_another_line() {
    let mut phone = App::new(5);
    phone.lines = true;
    phone.pi_has("fix the bug\nand test it", "");
    phone.lag = 30;
    phone.moves(-14);
    phone.types("ig b");
    phone.wait();
    phone.both_have("fix the big b", "ug\nand test it");
}

#[test]
fn a_finger_on_apples_keyboard_goes_up_to_a_shorter_line_and_back() {
    let mut phone = with_lines(20, "a longer line\nshort\nanother line", "");
    let points = [(0.0, -1.0), (0.0, -2.0), (0.0, 0.0)];
    let befores = slides(&mut phone, 38, &points);
    let expected = [
        "a longer line\nshort",
        "a longer lin",
        "a longer line\nshort\nanother line",
    ];
    assert_eq!(befores, expected);
}

#[test]
fn a_drag_goes_through_more_lines_than_pi_sends() {
    for lag in [1, 20] {
        let text = "a line 🎉 of it\n\n".repeat(100) + &"0123456789 ".repeat(40) + "\nend";
        let mut phone = with_lines(lag, &text, "");
        while !phone.before.is_empty() {
            let left = phone.before.len();
            phone.drags(-60);
            phone.wait();
            assert!(phone.before.len() < left, "stuck {left} from the start");
        }
        while !phone.after.is_empty() {
            let left = phone.after.len();
            phone.drags(60);
            phone.wait();
            assert!(phone.after.len() < left, "stuck {left} from the end");
        }
        phone.types("s");
        phone.wait();
        assert_eq!(phone.before, format!("{text}s"));
    }
}

#[test]
fn a_backspace_at_the_start_of_a_line_joins_it_to_the_one_above() {
    let mut phone = with_lines(20, "one\n", "two");
    phone.does(Field::delete);
    assert_eq!(phone.sides(), ("one".into(), "two".into()));
    phone.wait();
    phone.both_have("one", "two");
    assert_eq!(phone.news, []);
}

#[test]
fn a_change_on_a_line_above_the_cursors_sends_nothing() {
    let mut phone = with_lines(5, "teh\nbug", "");
    phone.does(|field| field.replace(0..3, "the"));
    phone.wait();
    phone.both_have("teh\nbug", "");
    assert_eq!(phone.messages, [""; 0]);
}

#[test]
fn a_new_line_deleted_and_lost_with_the_connection_never_sends_the_prompt() {
    let mut phone = with_lines(20, "one\ntwo", "");
    phone.types("!");
    phone.up.clear();
    phone.stops_answering();
    (0..6).for_each(|_| phone.does(Field::delete));
    phone.types("x");
    phone.before = "changed\n".into();
    phone.reconnects();
    phone.wait();
    phone.types(" ");
    phone.wait();
    assert_eq!(phone.messages, [""; 0]);
    phone.both_have("changed\nonx ", "");
}

#[test]
fn what_a_held_drag_passed_isnt_typed_again_in_a_prompt_changed_elsewhere() {
    for (deletes, expected) in [
        (0, ("fix the bug and tesx", "t it now ok")),
        (1, ("fix the bug and tex", "t it now ok")),
    ] {
        let mut phone = with_lines(20, "fix the bug and test it now", "");
        phone.types("!");
        phone.up.clear();
        phone.stops_answering();
        phone.drags(-11);
        (0..deletes).for_each(|_| phone.does(Field::delete));
        phone.types("x");
        phone.before.push_str(" ok");
        phone.reconnects();
        phone.wait();
        phone.both_have(expected.0, expected.1);
    }
}

#[test]
fn a_command_is_one_only_on_the_first_line_and_a_shell_line_makes_all_of_it_one() {
    let mut phone = with_lines(5, "/mo", "");
    assert_eq!(phone.traits(), RAW);
    phone.pi_has("say\n/mo", "");
    assert_eq!(phone.traits(), CORRECTS);
    phone.raw = true;
    phone.pi_has("!echo\nteh", "");
    phone.types(" ");
    assert_eq!(phone.traits(), RAW);
}

#[test]
fn on_a_slow_connection_letters_typed_on_a_line_dragged_to_are_drawn_there() {
    let mut phone = with_lines(40, "fix\nthe bug", "\nnow");
    phone.draws = true;
    phone.pi_has("fix\nthe bug", "\nnow");
    phone.drags(-3);
    phone.types("big ");
    let lines = |second: &str| vec!["fix".into(), second.into(), "now".into()];
    assert_eq!(read(drawn(&phone)), (lines("the big bug"), (1, 8)));
    phone.drags(-9);
    phone.wait();
    phone.types("s");
    assert_eq!(read(drawn(&phone)).0[..1], ["fixs".to_owned()]);
    phone.drags(-2);
    phone.wait();
    assert!(!is_ahead(&phone));
}
