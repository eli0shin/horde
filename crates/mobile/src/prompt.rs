use std::cell::RefCell;
use std::cmp::Ordering;
use std::ops::Range;

use herdr_frontend::State;
use herdr_frontend::mobile::Press;
use herdr_frontend::state::Seen;
use herdr_frontend::state::typing::{Edit, Line, units};
use rune::{Ime, Key, Runtime, TextEdit};
use unicode_segmentation::UnicodeSegmentation;

use crate::session;
use drag::Drag;
pub use drag::Rows;

mod drag;

const BACKSPACE: char = '\u{8}';

/// The text box the on-screen keyboard is shown: all of the answer to a question or of the message
/// in a chat, or as much of Pi's prompt as is certain. Offsets are in UTF-16 units.
#[derive(Default)]
pub struct Field {
    place: Option<Place>,
    line: Option<Line>,
    /// What's selected in the answer, between the line's two sides.
    over: String,
    /// What the keyboard selected in Pi's prompt, which Pi isn't told.
    selected: Option<Range<usize>>,
    marked: String,
    drag: Option<Drag>,
    traits: Traits,
    /// The text went without the keyboard being told.
    dropped: bool,
    unsent: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Prompt,
    Answer,
    /// The message in a chat, where Return may start a new line.
    Message,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    /// Whether it's a box that takes corrections, even if not in the word being typed.
    pub prompt: bool,
    pub corrects: bool,
}

/// What the keyboard did, to pass to [`enter`] once.
#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    Keys(String),
    /// An arrow, this many times.
    Arrow(Key, usize),
    /// Bytes of the answer.
    Select(Range<usize>),
    /// Bytes of the answer, and where the cursor is afterwards.
    Replace {
        range: Range<usize>,
        text: String,
        cursor: usize,
    },
}

/// The text box that has the keyboard.
struct Shown {
    place: Place,
    corrects: bool,
    line: Option<Line>,
    over: String,
}

impl Shown {
    fn prompt(seen: &Seen) -> Shown {
        Shown {
            place: Place::Prompt,
            corrects: !seen.raw,
            line: seen.line.cloned(),
            over: String::new(),
        }
    }

    /// One of Horde's own text boxes.
    fn own(place: Place, answer: &TextEdit) -> Shown {
        let (start, end) = answer.range();
        let line = Line {
            before: answer.text[..start].to_owned(),
            after: answer.text[end..].to_owned(),
            ..Line::default()
        };
        let typing = line.before.rsplit('\n').next().unwrap_or_default();
        let typing = Line {
            before: typing.to_owned(),
            ..Line::default()
        };
        Shown {
            place,
            corrects: !typing.raw(),
            line: Some(line),
            over: answer.selected().to_owned(),
        }
    }
}

/// What the keyboard has to be told, in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub traits: bool,
    pub text: bool,
}

/// The byte where UTF-16 offset `at` falls, unless it's past the end or inside a character.
fn byte(text: &str, at: usize) -> Option<usize> {
    let mut passed = 0;
    for (i, c) in text.char_indices() {
        if passed >= at {
            return (passed == at).then_some(i);
        }
        passed += c.len_utf16();
    }
    (passed == at).then_some(text.len())
}

impl Field {
    pub fn traits(&self) -> Traits {
        self.traits
    }

    pub fn text(&self) -> String {
        let (before, over, after) = self.parts();
        let middle = if self.marked.is_empty() {
            over
        } else {
            &self.marked
        };
        [before, middle, after].concat()
    }

    pub fn text_in(&self, range: Range<usize>) -> String {
        let units: Vec<u16> = self.text().encode_utf16().collect();
        let end = range.end.min(units.len());
        String::from_utf16_lossy(&units[range.start.min(end)..end])
    }

    pub fn len(&self) -> usize {
        units(&self.text())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn selection(&self) -> Range<usize> {
        self.selected.clone().unwrap_or_else(|| {
            let (before, over, _) = self.parts();
            let start = units(before) + units(&self.marked);
            let over = if self.marked.is_empty() { over } else { "" };
            start..start + units(over)
        })
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        let start = units(self.parts().0);
        (!self.marked.is_empty()).then(|| start..start + units(&self.marked))
    }

    /// Third-party keyboards select what they're about to delete. Pi can't be told of a selection,
    /// so there it counts for the next key only. Arrows take its cursor where the keyboard does.
    pub fn select(&mut self, range: Range<usize>) -> Option<Typed> {
        if self.is_hordes() {
            if range == self.selection() {
                return None;
            }
            let (text, range) = self.in_answer(range)?;
            self.hold(&text, range.clone());
            self.unsent += 1;
            return Some(Typed::Select(range));
        }
        let cursor = units(self.parts().0);
        let inside = !range.is_empty() && range.end <= cursor && self.marked.is_empty();
        let moves = range.is_empty() && self.marked.is_empty();
        let to = range.start;
        self.selected = inside.then_some(range);
        moves.then(|| self.go(to)).flatten()
    }

    /// Moves the cursor in Pi's prompt, a character at a time as Pi does.
    fn go(&mut self, to: usize) -> Option<Typed> {
        let line = self.line.as_mut()?;
        let from = |line: &Line| units(&line.before).cmp(&to);
        let way = from(line);
        let (key, edit) = match way {
            Ordering::Greater => (Key::Left, Edit::Left),
            Ordering::Less => (Key::Right, Edit::Right),
            Ordering::Equal => return None,
        };
        let mut times = 0;
        while from(line) == way && line.takes(edit) {
            line.edit(edit);
            times += 1;
        }
        (times > 0).then(|| {
            self.unsent += 1;
            Typed::Arrow(key, times)
        })
    }

    /// Apple's keyboard starts dragging the cursor.
    pub fn grab(&mut self, at: (f32, f32), cell: (f32, f32), rows: impl Into<Rows>) {
        self.drag = Drag::new(at, cell, rows.into());
    }

    pub fn drag(&mut self, at: (f32, f32)) -> Option<Typed> {
        let (text, cursor) = (self.text(), self.selection().end);
        let to = self.drag.as_mut()?.to(at, &text, cursor);
        self.select(to..to)
    }

    pub fn let_go(&mut self) {
        self.drag = None;
    }

    pub fn mark(&mut self, text: &str) {
        self.selected = None;
        text.clone_into(&mut self.marked);
    }

    /// What to type for text the keyboard inserts.
    pub fn insert(&mut self, text: &str) -> Typed {
        self.marked.clear();
        if let Some(range) = self.selected.take() {
            return self.replace(range, text);
        }
        self.typed(text.to_owned())
    }

    pub fn unmark(&mut self) -> Typed {
        let text = std::mem::take(&mut self.marked);
        self.typed(text)
    }

    pub fn delete(&mut self) -> Typed {
        self.marked.clear();
        match self.selected.take() {
            Some(range) => self.replace(range, ""),
            None => self.typed(BACKSPACE.to_string()),
        }
    }

    /// In Pi's prompt nothing is typed for a range that isn't all before the cursor, where
    /// backspaces can't reach it, or that has a line break after it, which would send the prompt
    /// when typed again.
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> Typed {
        self.selected = None;
        if self.is_hordes() {
            return self.replace_in_answer(range, text);
        }
        let before = self.parts().0;
        let (start, end) = match (byte(before, range.start), byte(before, range.end)) {
            (Some(start), Some(end)) if start <= end && !before[end..].contains('\n') => {
                (start, end)
            }
            _ => return self.typed(String::new()),
        };
        let mut kept = before.len();
        let mut keys = String::new();
        for (at, _) in before.grapheme_indices(true).rev() {
            if kept <= start {
                break;
            }
            kept = at;
            keys.push(BACKSPACE);
        }
        keys.push_str(&before[kept..start.max(kept)]);
        keys.push_str(text);
        keys.push_str(&before[end..]);
        self.typed(keys)
    }

    /// Return would send the answer, so what's after `range` is never typed again.
    fn replace_in_answer(&mut self, range: Range<usize>, text: &str) -> Typed {
        let Some((mut whole, range)) = self.in_answer(range) else {
            return self.typed(String::new());
        };
        let (before, over, _) = self.parts();
        let cursor = before.len() + over.len();
        let cursor = if cursor >= range.end {
            cursor - range.len() + text.len()
        } else if cursor <= range.start {
            cursor
        } else {
            range.start + text.len()
        };
        whole.replace_range(range.clone(), text);
        self.hold(&whole, cursor..cursor);
        self.unsent += 1;
        Typed::Replace {
            range,
            text: text.to_owned(),
            cursor,
        }
    }

    /// The answer and the bytes of `range` in it, unless it's being composed in or isn't known.
    fn in_answer(&self, range: Range<usize>) -> Option<(String, Range<usize>)> {
        self.line.as_ref().filter(|_| self.marked.is_empty())?;
        let text = self.text();
        let range = byte(&text, range.start)?..byte(&text, range.end)?;
        (range.start <= range.end).then_some((text, range))
    }

    fn hold(&mut self, text: &str, selection: Range<usize>) {
        self.line = Some(Line {
            before: text[..selection.start].to_owned(),
            after: text[selection.end..].to_owned(),
            ..Line::default()
        });
        self.over = text[selection].to_owned();
    }

    /// Whether the word being typed is what `line` ends with. The keyboard is told of the rest once
    /// that word ends: told sooner, it forgets where the letters were tapped.
    fn has_its_word(&self, line: &Line) -> bool {
        let before = self.parts().0;
        let typing = !before.is_empty() && !before.ends_with(char::is_whitespace);
        let rest = line.before.strip_suffix(before).filter(|_| typing);
        rest.is_some_and(|rest| {
            rest.is_empty()
                || rest.ends_with(char::is_whitespace)
                || before.starts_with(char::is_whitespace)
        })
    }

    fn is_hordes(&self) -> bool {
        matches!(self.place, Some(Place::Answer | Place::Message))
    }

    fn parts(&self) -> (&str, &str, &str) {
        parts(self.line.as_ref(), &self.over)
    }

    fn typed(&mut self, keys: String) -> Typed {
        self.unsent += 1;
        let (hordes, message) = (self.is_hordes(), self.place == Some(Place::Message));
        for c in keys.chars() {
            let Some(line) = &mut self.line else {
                break;
            };
            let over = std::mem::take(&mut self.over);
            match c {
                '\n' | '\r' if message => line.edit(Edit::Type('\n')),
                '\n' | '\r' if !hordes => line.edit(Edit::Return),
                BACKSPACE | '\u{7f}' if !over.is_empty() => {}
                BACKSPACE | '\u{7f}' if hordes || !line.before.is_empty() => {
                    line.edit(Edit::Backspace);
                }
                c if c.is_control() => {
                    self.line = None;
                    self.dropped = true;
                }
                c => line.edit(Edit::Type(c)),
            }
        }
        Typed::Keys(keys)
    }

    /// What the keyboard did has been passed on.
    fn entered(&mut self) {
        self.unsent = self.unsent.saturating_sub(1);
    }

    fn turn(&mut self, settled: bool, shown: impl FnOnce() -> Option<Shown>) -> News {
        if self.unsent > 0 || !settled {
            return News::default();
        }
        self.hear(shown())
    }

    fn hear(&mut self, shown: Option<Shown>) -> News {
        let traits = shown.as_ref().map_or(Traits::default(), |shown| Traits {
            prompt: true,
            corrects: shown.corrects,
        });
        let place = shown.as_ref().map(|shown| shown.place);
        let moved = self.place.is_some() && place.is_some() && self.place != place;
        let (line, over) = shown.map_or((None, String::new()), |shown| (shown.line, shown.over));
        let goes_on = |line: &Line| place == Some(Place::Prompt) && self.has_its_word(line);
        let same =
            parts(line.as_ref(), &over) == self.parts() || line.as_ref().is_some_and(goes_on);
        let text = std::mem::take(&mut self.dropped) || moved || !same;
        self.place = place;
        if text || line.is_some() != self.line.is_some() {
            self.line = line;
            self.over = over;
        } else if let (Some(known), Some(line)) = (&mut self.line, line) {
            // The keyboard asks for this as the cursor gets there, and needn't be told.
            known.after = line.after;
        }
        if text {
            self.selected = None;
        }
        News {
            traits: std::mem::replace(&mut self.traits, traits) != traits,
            text,
        }
    }
}

fn parts<'a>(line: Option<&'a Line>, over: &'a str) -> (&'a str, &'a str, &'a str) {
    line.map_or(("", "", ""), |line| (&line.before, over, &line.after))
}

/// Does in the app what a [`Field`] answered with.
pub fn enter(field: &RefCell<Field>, rt: &mut Runtime<State>, typed: Typed) {
    match typed {
        Typed::Keys(keys) => session::type_text(rt, &keys),
        Typed::Arrow(key, times) => {
            for _ in 0..times {
                session::send(rt, Press::of(key.clone(), Default::default()));
            }
        }
        Typed::Select(range) => rt.ime(Ime::Select(range)),
        Typed::Replace {
            range,
            text,
            cursor,
        } => {
            let end = range.start + text.len();
            let deletes = text.is_empty() && !range.is_empty();
            rt.ime(Ime::Select(range));
            if deletes {
                session::send(rt, Press::of(Key::Backspace, Default::default()));
            } else {
                rt.ime(Ime::Commit(text));
            }
            if cursor != end {
                rt.ime(Ime::Select(cursor..cursor));
            }
        }
    }
    field.borrow_mut().entered();
}

/// Catches `field` up with the text box in use, once every key typed has gone to it.
pub fn turn(field: &RefCell<Field>, rt: &mut Runtime<State>, keyboard: bool) -> News {
    let settled = !rt.has_pending_input() && rt.state.window_active();
    field.borrow_mut().turn(settled, || {
        let focused = rt.presented_focus_key();
        let answer = rt.state.mobile_answer(focused);
        let answer = answer.map(|edit| Shown::own(Place::Answer, edit));
        let message = rt.state.mobile_message(focused);
        let message = message.map(|edit| Shown::own(Place::Message, edit));
        let shown = answer
            .or(message)
            .or_else(|| rt.state.prompt(focused).as_ref().map(Shown::prompt));
        shown.filter(|_| keyboard)
    })
}

/// The cell of the cursor in the text box in use, in the points of the zoomed view.
pub fn caret(rt: &Runtime<State>) -> Option<[f32; 4]> {
    let [x, y, w, h] = rt.ime_area?;
    if rt.state.mobile_message(rt.presented_focus_key()).is_some() {
        return Some([x, y, letter(rt).unwrap_or(w), h]);
    }
    let answering = rt.state.mobile_answer(rt.presented_focus_key()).is_some();
    let cell = || rt.state.face(rt.env.scale).cell_pt().0;
    Some([x, y, if answering { cell() } else { w }, h])
}

/// About how wide a letter of the message is.
fn letter(rt: &Runtime<State>) -> Option<f32> {
    let elements = rt.elements();
    let focused = rt.presented_focus_key();
    let field = elements.iter().find(|e| e.key.as_deref() == focused)?;
    Some(field.text_style.as_ref()?.size * 0.5)
}

/// Where each row of the message starts, in UTF-16 units.
fn drawn_rows(rt: &Runtime<State>) -> Option<Vec<usize>> {
    let focused = rt.presented_focus_key()?;
    let text = &rt.state.mobile_message(Some(focused))?.text;
    let elements = rt.elements();
    let field = elements
        .iter()
        .find(|e| e.key.as_deref() == Some(focused))?;
    let line = field.text_style.as_ref()?.line_height;
    let [x, y, _, h] = field.rect;
    let (left, top) = (x + field.inset[0], y + field.inset[1]);
    let lines = (h / line.max(1.0)).round() as usize;
    let starts = (0..lines).filter_map(|n| {
        let middle = top + (n as f32 + 0.5) * line;
        rt.text_offset_at(focused, left, middle)
    });
    let mut starts: Vec<usize> = starts.map(|at| units(&text[..at])).collect();
    starts.dedup();
    (starts.first() == Some(&0)).then_some(starts)
}

/// The rows of the text box in use.
pub fn rows(rt: &Runtime<State>) -> Rows {
    match drawn_rows(rt) {
        Some(starts) => Rows::At(starts),
        None => Rows::Of(width(rt)),
    }
}

/// The most characters in a row of the text box in use.
pub fn width(rt: &Runtime<State>) -> u16 {
    let s = &rt.state;
    let focused = rt.presented_focus_key();
    let width = if s.mobile_answer(focused).is_some() {
        let elements = rt.elements();
        let field = elements.iter().find(|e| e.key.as_deref() == focused);
        field.map(|field| {
            let [left, _, right, _] = field.inset;
            ((field.rect[2] - left - right) / s.face(rt.env.scale).cell_pt().0) as u16
        })
    } else {
        let address = s.model.keyboard_terminal();
        let pane = address.and_then(|address| s.viewers.get(address)?.pane.as_ref());
        pane.map(|pane| pane.snapshot.cols.saturating_sub(2))
    };
    width.map_or(u16::MAX, |width| width.max(1))
}

#[cfg(test)]
mod tests {
    use herdr_frontend::fixtures;
    use herdr_frontend::link::Out;
    use rune::Key;

    use super::*;
    use logic::Logic;
    use rig::{Horde, Rig, Said, press};

    mod answer;
    mod app;
    mod cursor;
    mod drawn;
    mod dropped;
    mod logic;
    mod message;
    mod moves;
    mod rig;
    mod steady;

    type Phone = Rig<Logic>;

    const PI: &str = "t1";
    const SHELL: &str = "t2";
    /// Another Pi, in another tab. It says nothing of what's typed into it.
    const OTHER: &str = "t3";
    const PID: i32 = 42;
    const OTHER_PID: i32 = 43;
    const SHIFT_RETURN: [&[u8]; 3] = [b"\x1b[27;2;13~", b"\x1b[13;2u", b"\x1b[13;2~"];
    /// Left and right.
    const ARROWS: [&[u8]; 2] = [b"\x1b[D", b"\x1b[C"];

    const CORRECTS: (bool, bool) = (true, true);
    const RAW: (bool, bool) = (true, false);
    const OFF: (bool, bool) = (false, false);

    #[test]
    fn corrections_typed_fast_over_a_slow_connection_change_the_right_letters() {
        let mut phone = Phone::new(60);
        for _ in 0..3 {
            phone.types("fix teh");
            phone.corrects("teh", "the");
            phone.types(" bug adn");
            phone.corrects("adn", "and");
            phone.types(" ");
        }
        assert_eq!(phone.before, "", "Pi has none of it yet");
        assert_eq!(phone.text(), "fix the bug and ".repeat(3));
        phone.wait();
        assert_eq!(phone.before, "fix the bug and ".repeat(3));
        assert_eq!(phone.text(), phone.before);
        assert_eq!(
            phone.news,
            [],
            "the keyboard hears nothing while they match"
        );
    }

    #[test]
    fn a_message_sent_on_a_slow_connection_leaves_the_next_one_to_correct() {
        let mut phone = Phone::new(60);
        phone.types("yes\nteh");
        phone.corrects("teh", "the");
        phone.wait();
        assert_eq!(phone.before, "the");
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_menu_in_pi_corrects_nothing() {
        let mut phone = Phone::new(2);
        phone.pi_has("hi", "");
        phone.focus = false;
        phone.pi_has("hi", "");
        assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
        phone.focus = true;
        phone.pi_has("hi", "");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, "hi".into()));
    }

    #[test]
    fn text_pi_changed_itself_under_a_letter_is_hidden_until_pi_answers() {
        let mut phone = Phone::new(20);
        phone.types("teh");
        phone.wait();
        phone.before = "from history".into();
        phone.pi_says();
        phone.types("a");
        assert_eq!(phone.text(), "teha", "Pi's change hasn't arrived");
        let hidden = phone.frames_until("");
        assert!(hidden < 60, "{hidden} frames");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, String::new()));
        let mut typed = 0;
        while phone.text().is_empty() {
            typed += 1;
            phone.types("b");
        }
        assert!(typed <= 2 * phone.lag + 3, "{typed} frames");
        assert_eq!(phone.text(), format!("from historya{}", "b".repeat(typed)));
        phone.types(&"b".repeat(50 - typed));
        phone.wait();
        assert_eq!(phone.before, format!("from historya{}", "b".repeat(50)));
        assert_eq!(phone.text(), phone.before);
        let text = News {
            traits: false,
            text: true,
        };
        assert_eq!(phone.news, [text, text]);
    }

    #[test]
    fn a_correction_for_text_thats_gone_types_nothing() {
        let mut phone = Phone::new(20);
        phone.types("say teh");
        phone.wait();
        press(&mut phone, Key::Up);
        assert_eq!(phone.text(), "", "the arrow moved Pi's cursor");
        phone.does(|field| field.replace(4..7, "the"));
        phone.wait();
        assert_eq!(phone.before, "say teh");
    }

    #[test]
    fn a_command_or_a_file_is_never_corrected() {
        let mut phone = Phone::new(20);
        phone.types("/");
        assert_eq!(phone.traits(), RAW, "before Pi says so");
        phone.types("mdoel x");
        assert_eq!(phone.traits(), CORRECTS);
        phone.types(" @");
        assert_eq!(phone.traits(), RAW);
        phone.types("src and/or");
        assert_eq!(phone.traits(), CORRECTS);
        phone.types("\n!gti status");
        assert_eq!(phone.traits(), RAW);
        phone.raw = true;
        phone.pi_has("anything", "");
        assert_eq!(phone.traits(), RAW, "Pi says so");
    }

    #[test]
    fn after_a_reconnect_horde_has_pis_prompt_again() {
        for fullscreen in [true, false] {
            let mut phone = Phone::new(5);
            phone.fullscreen = fullscreen;
            phone.types("draft");
            phone.wait();
            phone.horde.drops();
            for _ in 0..40 {
                phone.frame();
                assert_eq!((phone.traits(), phone.text()), (CORRECTS, "draft".into()));
            }
            phone.wait();
            assert_eq!((phone.traits(), phone.text()), (CORRECTS, "draft".into()));
        }
    }

    #[test]
    fn a_repaint_that_left_pis_messages_out_makes_horde_ask() {
        let mut phone = Phone::new(5);
        phone.types("draft");
        phone.wait();
        phone.before.push_str(" more");
        phone.horde.says(PI, Said::Repaint);
        phone.news.clear();
        phone.types("s");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, "drafts".into()));
        phone.wait();
        assert_eq!(phone.traits(), CORRECTS);
        assert_eq!(phone.text(), "draft mores");
        let text = News {
            traits: false,
            text: true,
        };
        assert_eq!(phone.news, [text]);
    }

    #[test]
    fn pi_is_asked_nothing_while_its_prompt_has_no_focus() {
        let mut phone = Phone::new(2);
        phone.focus = false;
        phone.pi_has("draft", "");
        let questions = phone.questions;
        phone.focus(SHELL);
        phone.wait();
        phone.focus(PI);
        phone.wait();
        phone.horde.says(PI, Said::Repaint);
        phone.wait();
        phone.focus(SHELL);
        phone.wait();
        phone.focus(PI);
        phone.wait();
        assert_eq!(phone.questions, questions);
        phone.focus = true;
        phone.pi_has("draft", "");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, "draft".into()));
    }

    #[test]
    fn the_shell_pi_leaves_gets_only_whats_typed() {
        let leaving = [
            ("z", ""),
            ("cz", ""),
            ("aez", ""),
            ("e", "/quit\n"),
            ("", "/quit\n"),
            ("", "hi\n/quit\n"),
            ("ccc", ""),
        ];
        for (lag, gap) in [(1, 0), (20, 7)] {
            for (ctrl, typed) in leaving {
                let mut phone = Phone::new(lag);
                phone.slow = gap;
                let draft = if typed.is_empty() { "draft" } else { "" };
                phone.pi_has(draft, "");
                ctrl.chars().for_each(|key| phone.ctrl(key));
                phone.types(typed);
                phone.types("ls\npwd\n");
                phone.wait();
                let case = format!("ctrl {ctrl:?}, {typed:?}, lag {lag}, gap {gap}");
                let left = phone.left.trim_start_matches('\u{3}');
                assert_eq!(left, "ls\rpwd\r", "{case}");
                assert_eq!(phone.traits(), OFF, "{case}");
                phone.suspended = false;
                phone.focus = true;
                phone.pi_has("draft", "");
                let shown = (phone.traits(), phone.text());
                assert_eq!(shown, (CORRECTS, "draft".into()), "{case}");
            }
        }
    }

    #[test]
    fn ctrl_z_right_after_a_menu_closes_leaves_the_shell_only_whats_typed() {
        for lag in [1, 20, 60] {
            let mut phone = Phone::new(lag);
            phone.focus = false;
            phone.pi_has("draft", "");
            phone.menu = true;
            phone.escape();
            phone.ctrl('z');
            phone.types("ls\n");
            phone.wait();
            assert_eq!(phone.left, "ls\r", "lag {lag}");
        }
    }

    #[test]
    fn after_a_stall_and_a_menu_the_text_is_back_at_once() {
        for keyed_in_the_stall in [false, true] {
            let mut phone = Phone::new(2);
            phone.stall(900);
            if keyed_in_the_stall {
                phone.ctrl('e');
            }
            (0..900).for_each(|_| phone.frame());
            phone.types("/settings\n");
            for _ in 0..5 {
                (0..60).for_each(|_| phone.frame());
                phone.types("\n");
            }
            assert!(phone.menu);
            phone.escape();
            let frames = phone.frames_until("draft");
            let most = if keyed_in_the_stall { 270 } else { 60 };
            assert!(frames < most, "{keyed_in_the_stall}: {frames} frames");
        }
    }

    #[test]
    fn after_a_stall_the_keys_typed_then_dont_hide_the_text_for_long() {
        let mut phone = Phone::new(2);
        phone.pi_has("draft", "");
        phone.stall(900);
        for _ in 0..20 {
            phone.ctrl('e');
            (0..60).for_each(|_| phone.frame());
        }
        let frames = phone.frames_until("draft");
        assert!(frames < 270, "{frames} frames");
    }

    #[test]
    fn ctrl_z_typed_in_a_stall_leaves_the_shell_only_whats_typed() {
        let mut phone = Phone::new(2);
        phone.pi_has("draft", "");
        phone.stall(300);
        phone.ctrl('z');
        phone.types("ls\n");
        (0..600).for_each(|_| phone.frame());
        assert_eq!(phone.left, "ls\r");
    }

    #[test]
    fn ctrl_z_a_while_after_another_key_on_a_very_slow_connection_leaks_nothing() {
        let mut phone = Phone::new(150);
        phone.pi_has("draft", "");
        phone.ctrl('a');
        phone.wait();
        phone.ctrl('a');
        (0..120).for_each(|_| phone.frame());
        phone.ctrl('z');
        phone.types("ls\n");
        phone.wait();
        assert_eq!(phone.left, "ls\r");
    }

    #[test]
    fn keys_held_down_leave_the_text_to_correct_once_they_stop() {
        for lag in [1, 20, 60] {
            let mut phone = Phone::new(lag);
            phone.pi_has("draft", "");
            (0..30).for_each(|_| phone.ctrl('a'));
            assert_eq!(phone.text(), "");
            let asked = |phone: &Phone| {
                let asks = |out: &&Out| matches!(out, Out::Automatic(_));
                phone.sent.iter().filter(asks).count()
            };
            let before = asked(&phone);
            let asks = (0..600).any(|_| {
                phone.frame();
                asked(&phone) != before
            });
            assert!(asks, "lag {lag}: never asks");
            phone.wait();
            assert_eq!(phone.text(), "draft", "lag {lag}");
        }
    }

    #[test]
    fn corrections_held_for_a_connection_that_comes_back_change_the_right_letters() {
        for lag in [2, 60] {
            let mut phone = Phone::new(lag);
            phone.types("fix teh");
            phone.wait();
            phone.stops_answering();
            phone.corrects("teh", "the");
            phone.types(" bug adn");
            phone.wait();
            assert_eq!(phone.before, "fix teh", "lag {lag}");
            phone.corrects("adn", "and");
            assert_eq!(phone.text(), "fix the bug and", "lag {lag}");
            phone.answers_again();
            phone.types(" teh");
            phone.corrects("teh", "the");
            phone.wait();
            assert_eq!(phone.before, "fix the bug and the", "lag {lag}");
            assert_eq!(phone.text(), phone.before, "lag {lag}");
            assert_eq!(phone.news, [], "lag {lag}");
        }
    }

    #[test]
    fn a_word_on_its_way_when_the_connection_stops_is_corrected() {
        for (goes_quiet, reconnects) in [(true, true), (true, false), (false, true)] {
            let mut phone = Phone::new(20);
            phone.pi_has("please say ", "");
            phone.news.clear();
            phone.types("te");
            let case = format!("goes quiet {goes_quiet}, reconnects {reconnects}");
            if reconnects {
                phone.up.clear();
            }
            if goes_quiet {
                phone.stops_answering();
            } else {
                phone.horde.holds_attaches(true);
                phone.reconnects();
                (0..3).for_each(|_| phone.frame());
            }
            phone.types("h");
            phone.corrects("teh", "the");
            phone.types(" nwo");
            phone.corrects("nwo", "now ");
            phone.wait();
            assert_eq!(phone.text(), "please say the now ", "{case}");
            match (goes_quiet, reconnects) {
                (true, true) => phone.reconnects(),
                (true, false) => phone.answers_again(),
                (false, _) => phone.horde.holds_attaches(false),
            }
            phone.wait();
            assert_eq!(phone.before, "please say the now ", "{case}");
            assert_eq!(phone.text(), phone.before, "{case}");
            assert_eq!(phone.news, [], "{case}");
        }
    }

    #[test]
    fn letters_held_through_a_reconnect_are_shown_once_pi_has_them() {
        for fullscreen in [true, false] {
            for ctrl in ["", "e", "ee"] {
                let mut phone = Phone::new(20);
                phone.fullscreen = fullscreen;
                phone.pi_has("draft", "");
                phone.types(" lost");
                phone.stops_answering();
                phone.up.clear();
                phone.types(" kept");
                ctrl.chars().for_each(|key| phone.ctrl(key));
                phone.wait();
                phone.reconnects();
                let case = format!("fullscreen {fullscreen}, ctrl {ctrl:?}");
                (0..3).for_each(|_| phone.frame());
                for _ in 0..600 {
                    phone.frame();
                    let text = phone.text();
                    let right = "draft lost kept".ends_with(&text);
                    assert!(right, "{case}: {text:?}");
                }
                assert_eq!(phone.before, "draft lost kept", "{case}");
                phone.types(" ");
                let shown = (phone.traits(), phone.text());
                assert_eq!(shown, (CORRECTS, "draft lost kept ".into()), "{case}");
                phone.types("teh");
                phone.corrects("teh", "the");
                phone.wait();
                assert_eq!(phone.before, "draft lost kept the", "{case}");
            }
        }
    }

    #[test]
    fn ctrl_z_held_for_the_connection_leaves_the_shell_only_whats_typed() {
        for lag in [2, 60] {
            for reconnects in [false, true] {
                for (before, held) in [("", "z"), ("", "aez"), ("a", "z"), ("a", "ez")] {
                    let mut phone = Phone::new(lag);
                    phone.pi_has("draft", "");
                    before.chars().for_each(|key| phone.ctrl(key));
                    phone.stops_answering();
                    held.chars().for_each(|key| phone.ctrl(key));
                    phone.types("ls\n");
                    phone.wait();
                    assert!(!phone.suspended);
                    if reconnects {
                        phone.reconnects();
                    } else {
                        phone.answers_again();
                    }
                    phone.types("pwd\n");
                    phone.wait();
                    let case = format!("lag {lag}, {reconnects}, {before:?} {held:?}");
                    assert_eq!(phone.left, "ls\rpwd\r", "{case}");
                }
            }
        }
    }

    #[test]
    fn a_question_held_for_a_pi_that_crashed_meanwhile_never_reaches_its_shell() {
        for reconnects in [false, true] {
            let mut phone = Phone::new(2);
            phone.pi_has("draft", "");
            phone.stops_answering();
            phone.ctrl('a');
            phone.types("ls\n");
            phone.suspended = true;
            phone.horde.runs(7);
            phone.wait();
            if reconnects {
                phone.reconnects();
            } else {
                phone.answers_again();
            }
            phone.wait();
            assert_eq!(phone.left, "\u{1}ls\r", "{reconnects}");
        }
    }

    #[test]
    fn letters_typed_while_pi_owes_an_answer_send_no_more_questions() {
        let mut phone = Phone::new(20);
        phone.pi_has("draft", "");
        let questions = phone.questions;
        phone.ctrl('a');
        phone.types(" and more ");
        assert_eq!(phone.questions, questions);
        phone.wait();
        assert_eq!(phone.questions, questions + 1);
        assert_eq!(phone.text(), "draft and more ");
    }

    #[test]
    fn a_question_lost_with_the_connection_doesnt_stop_the_next() {
        for fullscreen in [true, false] {
            let mut phone = Phone::new(20);
            phone.fullscreen = fullscreen;
            phone.pi_has("draft", "");
            phone.ctrl('a');
            phone.up.clear();
            phone.horde.drops();
            phone.wait();
            assert_eq!(phone.text(), "draft");
            phone.ctrl('a');
            phone.up.clear();
            phone.horde.says(PI, Said::Repaint);
            phone.wait();
            assert_eq!(phone.text(), "draft");
        }
    }

    #[test]
    fn after_a_tap_that_moves_pis_cursor_whats_typed_is_corrected() {
        let mut phone = Phone::new(20);
        phone.pi_has("fix bug", "");
        assert_eq!(phone.text(), "fix bug");
        phone.clicked = Some(("fix ".into(), "bug".into()));
        phone.taps();
        assert_eq!(phone.text(), "");
        phone.types("teh");
        assert_eq!(phone.text(), "teh");
        phone.corrects("teh", "the ");
        assert!(phone.clicked.is_some(), "before Pi hears the tap");
        phone.wait();
        assert_eq!((&*phone.before, &*phone.after), ("fix the ", "bug"));
        assert_eq!(phone.text(), "fix the bug");
    }

    #[test]
    fn a_keyboard_that_deletes_by_selecting_deletes_what_it_selected() {
        let mut phone = Phone::new(20);
        phone.types("teh ");
        for _ in 0..4 {
            phone.does(|field| {
                let end = field.selection().end;
                field.select(end - 1..end);
                field.delete()
            });
        }
        phone.types("the ");
        phone.does(|field| {
            field.select(0..3);
            field.insert("a")
        });
        phone.wait();
        assert_eq!(phone.before, "a ");
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_correction_undone_with_backspace_puts_back_what_was_typed() {
        let mut phone = Phone::new(20);
        phone.types("say teh");
        phone.corrects("teh", "the");
        phone.types(" ");
        for _ in 0..4 {
            phone.does(Field::delete);
        }
        phone.does(|field| field.insert("teh "));
        phone.wait();
        assert_eq!(
            (phone.before.as_str(), &*phone.text()),
            ("say teh ", "say teh ")
        );
        assert_eq!(phone.news, []);
    }

    #[test]
    fn in_the_middle_of_a_line_whats_after_the_cursor_stays() {
        let mut phone = Phone::new(20);
        phone.pi_has("say ", " now");
        phone.news.clear();
        phone.types("teh");
        assert_eq!(phone.text(), "say teh now");
        phone.corrects("teh", "the");
        phone.does(|field| field.replace(4..11, "gone"));
        phone.wait();
        assert_eq!((&*phone.before, &*phone.after), ("say the", " now"));
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_backspace_takes_a_whole_emoji() {
        let mut phone = Phone::new(20);
        phone.types("👩‍👩‍👧é teh");
        phone.corrects("teh", "the");
        for _ in 0..5 {
            phone.does(Field::delete);
        }
        assert_eq!(phone.text(), "👩‍👩‍👧");
        phone.does(Field::delete);
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), ("", ""));
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_line_longer_than_pi_sends_is_corrected_at_its_end() {
        let mut phone = Phone::new(20);
        for long in ["🎉word ".repeat(60), "🎉".repeat(200)] {
            for end in ["", "a", "ab"] {
                let long = format!("{long}{end} ");
                phone.pi_has(&long, "");
                phone.news.clear();
                phone.does(Field::delete);
                phone.types(" teh");
                phone.corrects("teh", "the");
                phone.wait();
                assert_eq!(phone.before, format!("{long}the"));
                assert_eq!(phone.news, []);
            }
        }
    }

    #[test]
    fn a_backspace_that_joins_lines_hides_the_text_until_pi_answers() {
        let mut phone = Phone::new(20);
        phone.pi_has("", "rest");
        phone.news.clear();
        phone.does(Field::delete);
        assert_eq!(phone.text(), "");
        let text = News {
            traits: false,
            text: true,
        };
        assert_eq!(phone.news, [text]);
    }

    #[test]
    fn text_an_input_method_is_composing_is_typed_once_its_done() {
        let mut phone = Phone::new(5);
        phone.types("a");
        phone.field.borrow_mut().mark("に");
        phone.field.borrow_mut().mark("にほ");
        assert_eq!(phone.text(), "aにほ");
        assert_eq!(phone.field.borrow().marked(), Some(1..3));
        assert_eq!(phone.field.borrow().selection(), 3..3);
        phone.does(|field| field.insert("日本"));
        phone.field.borrow_mut().mark("x");
        phone.does(Field::unmark);
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), ("a日本x", "a日本x"));
    }
}
