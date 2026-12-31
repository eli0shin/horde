use std::collections::VecDeque;

use terminal::Prompt;
use unicode_segmentation::UnicodeSegmentation;

/// Pi sends 256 UTF-16 units of each side of the cursor, less half of a character cut in two.
const CUT: usize = 255;
/// The least of a line's end that says it's the same line.
const ENOUGH: usize = 32;
/// The same for the lines above and below the cursor's, of which it sends 512.
const LINES_CUT: usize = 511;

/// The text around Pi's cursor: what Pi last said of it, and what's been typed since.
pub(super) struct Known {
    pub confirmed: Line,
    pub unconfirmed: VecDeque<Edit>,
    pub line: Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Type(char),
    Backspace,
    Return,
    Left,
    Right,
}

/// The text around the cursor. That's all the lines of Pi's prompt, or only the cursor's from a Pi
/// that sends no other.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub before: String,
    pub after: String,
    /// The text may go on to the left of `before`.
    pub cut: bool,
    /// It may go on to the right of `after`.
    pub cut_after: bool,
}

impl Edit {
    pub fn key(self) -> Vec<u8> {
        match self {
            // A bare line feed or Return could send the prompt.
            Edit::Type('\n') => b"\x1b[13;2~".to_vec(),
            Edit::Type(c) => c.to_string().into_bytes(),
            Edit::Backspace => b"\x7f".to_vec(),
            Edit::Return => b"\r".to_vec(),
            Edit::Left => b"\x1b[D".to_vec(),
            Edit::Right => b"\x1b[C".to_vec(),
        }
    }
}

impl Line {
    pub(super) fn of(prompt: &Prompt) -> Line {
        let cut = |line: &str, lines: &str| {
            lines.is_empty() && units(line) >= CUT || units(lines) >= LINES_CUT
        };
        Line {
            before: [&*prompt.above, &prompt.before].concat(),
            after: [&*prompt.after, &prompt.below].concat(),
            cut: cut(&prompt.before, &prompt.above),
            cut_after: cut(&prompt.after, &prompt.below),
        }
    }

    /// Only the line the cursor is on.
    pub(super) fn cursors(&self) -> Line {
        let before = self.before.rsplit('\n').next().unwrap_or_default();
        let after = self.after.split('\n').next().unwrap_or_default();
        Line {
            cut: self.cut && before.len() == self.before.len(),
            cut_after: self.cut_after && after.len() == self.after.len(),
            before: before.to_owned(),
            after: after.to_owned(),
        }
    }

    /// Whether `edit` stays in what's known of the line. Past that, only Pi knows what it does.
    pub fn takes(&self, edit: Edit) -> bool {
        match edit {
            Edit::Type(_) | Edit::Return => true,
            Edit::Backspace | Edit::Left => !self.before.is_empty(),
            Edit::Right => !self.after.is_empty(),
        }
    }

    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Type(c) => self.before.push(c),
            Edit::Backspace => self.before.truncate(self.last()),
            Edit::Return => *self = Line::default(),
            Edit::Left => {
                let passed = self.before.split_off(self.last());
                self.after.insert_str(0, &passed);
            }
            Edit::Right => {
                let next = self.after.graphemes(true).next().map_or(0, str::len);
                self.before.extend(self.after.drain(..next));
            }
        }
    }

    /// Where the character before the cursor starts.
    fn last(&self) -> usize {
        let last = self.before.grapheme_indices(true).next_back();
        last.map_or(0, |(at, _)| at)
    }

    fn is(&self, pis: &Line) -> bool {
        let (ours, theirs) = (self.before.as_str(), pis.before.as_str());
        let same = ours == theirs
            || pis.cut && ours.ends_with(theirs)
            || self.cut && units(ours) >= ENOUGH && theirs.ends_with(ours);
        let (ours, theirs) = (self.after.as_str(), pis.after.as_str());
        let same_after = ours == theirs
            || pis.cut_after && ours.starts_with(theirs)
            || self.cut_after && units(ours) >= ENOUGH && theirs.starts_with(ours);
        same && same_after
    }

    /// Takes more of the text from `theirs`, which is the same one, on a side where less than half
    /// as much is left. Whether there was any.
    fn refill(&mut self, theirs: Line) -> bool {
        let low = |ours: &str, theirs: &str| 2 * units(ours) < units(theirs);
        let before = low(&self.before, &theirs.before);
        if before {
            (self.before, self.cut) = (theirs.before, theirs.cut);
        }
        let after = low(&self.after, &theirs.after);
        if after {
            (self.after, self.cut_after) = (theirs.after, theirs.cut_after);
        }
        before || after
    }

    /// Pi says so too, a moment later.
    pub fn raw(&self) -> bool {
        self.raw_word() || self.shell()
    }

    /// Whether Pi runs all of it as a shell command.
    pub(super) fn shell(&self) -> bool {
        let line = match self.before.trim_start() {
            "" => self.after.trim_start(),
            line => line,
        };
        line.starts_with('!') && !self.cut
    }

    /// Whether it ends in a command or a file, which a space ends.
    pub(super) fn raw_word(&self) -> bool {
        let line = self.before.trim_start();
        let command = line.starts_with('/') && !line.contains(char::is_whitespace);
        let word = line.rsplit(char::is_whitespace).next().unwrap_or(line);
        let file = word.trim_start_matches(['(', '[', '{', '<', '`']);
        command && !self.cut || file.starts_with('@')
    }
}

impl Known {
    pub fn new(prompt: &Prompt) -> Known {
        let line = Line::of(prompt);
        Known {
            confirmed: line.clone(),
            unconfirmed: VecDeque::new(),
            line,
        }
    }

    pub fn edit(&mut self, edit: Edit) {
        self.line.edit(edit);
        self.unconfirmed.push_back(edit);
    }

    /// What Pi has now that it didn't before, or `None` when its text isn't what was typed.
    pub fn confirm(&mut self, prompt: &Prompt) -> Option<Vec<Edit>> {
        let pis = Line::of(prompt);
        let mut line = self.confirmed.clone();
        let mut edits = self.unconfirmed.iter();
        let mut done = 0;
        while !line.is(&pis) {
            line.edit(*edits.next()?);
            done += 1;
        }
        let confirmed = self.unconfirmed.drain(..done).collect();
        if line.refill(pis) {
            self.line = line.clone();
            for &edit in &self.unconfirmed {
                self.line.edit(edit);
            }
        }
        self.confirmed = line;
        Some(confirmed)
    }

    /// How many of the first `sent` Pi has: the most its text allows, so that nothing goes twice.
    pub fn arrived(&self, prompt: &Prompt, sent: usize) -> Option<(usize, Line)> {
        let pis = Line::of(prompt);
        let mut line = self.confirmed.clone();
        let mut arrived = line.is(&pis).then(|| (0, line.clone()));
        for (i, &edit) in self.unconfirmed.iter().take(sent).enumerate() {
            line.edit(edit);
            if line.is(&pis) {
                arrived = Some((i + 1, line.clone()));
            }
        }
        arrived
    }

    /// The end of the line the first `sent` make, from the start of the word that the edits after
    /// them delete into. Once those move the cursor it's among letters Pi had before, and what it
    /// passed must not be typed again.
    pub fn deleted_into(&self, sent: usize) -> Option<String> {
        let mut line = self.confirmed.clone();
        let mut edits = self.unconfirmed.iter().copied();
        edits.by_ref().take(sent).for_each(|edit| line.edit(edit));
        let whole = line.before.clone();
        let mut kept = whole.len();
        let stays = |edit: &Edit| matches!(edit, Edit::Type(_) | Edit::Backspace);
        for edit in edits.take_while(stays) {
            line.edit(edit);
            kept = kept.min(line.before.len());
        }
        let word = whole[..kept].rfind(char::is_whitespace);
        let word = word.map_or(0, |at| {
            at + whole[at..].chars().next().map_or(0, char::len_utf8)
        });
        (kept < whole.len()).then(|| whole[word..].to_owned())
    }
}

/// What Horde typed itself, one key after another. It's right before the cursor whatever else
/// Pi's prompt has.
#[derive(Default)]
pub(super) struct Own {
    typed: Line,
    /// It follows part of a word that may not be there.
    broken: bool,
    /// What was typed before the Return or the new line it follows.
    above: Option<String>,
    returned: bool,
}

impl Own {
    pub fn after(word_may_be_gone: bool) -> Own {
        Own {
            broken: word_may_be_gone,
            ..Own::default()
        }
    }

    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Return => {
                *self = Own {
                    returned: true,
                    ..self.new_line()
                }
            }
            Edit::Type(c) if !c.is_whitespace() && self.line().is_none() => {}
            Edit::Left | Edit::Right if !self.typed.takes(edit) => *self = Own::default(),
            edit => self.typed.edit(edit),
        }
    }

    pub fn line(&self) -> Option<&Line> {
        let hidden = self.broken && self.typed.before.is_empty();
        (!hidden).then_some(&self.typed)
    }

    pub fn new_line(&self) -> Own {
        Own {
            above: Some(self.typed.before.clone()),
            ..Own::default()
        }
    }

    pub fn follows_a_return(&self) -> bool {
        self.returned
    }

    /// Whether `prompt` may be from before the Return or the new line.
    pub fn is_late(&self, prompt: &Prompt) -> bool {
        self.above.as_ref().is_some_and(|above| {
            let mut starts = above
                .char_indices()
                .map(|(at, c)| &above[..at + c.len_utf8()]);
            starts.any(|start| prompt.before.ends_with(start))
        })
    }

    pub fn has_a_space(&self) -> bool {
        self.typed.before.contains(char::is_whitespace)
    }

    /// Whether `prompt` has all of it.
    pub fn is_in(&self, prompt: &Prompt) -> bool {
        let (ours, theirs) = (self.typed.before.as_str(), prompt.before.as_str());
        let before = theirs.ends_with(ours) || units(theirs) >= CUT && ours.ends_with(theirs);
        before && prompt.after.starts_with(&self.typed.after)
    }

    /// Whether `edit` leaves it.
    pub fn leaves(&self, edit: Edit) -> bool {
        matches!(edit, Edit::Left | Edit::Right) && !self.typed.takes(edit)
    }

    pub fn is_empty(&self) -> bool {
        self.typed.before.is_empty() && self.typed.after.is_empty()
    }

    pub fn ends_a_word(&self) -> bool {
        self.typed.before.ends_with(char::is_whitespace)
    }
}

pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}
