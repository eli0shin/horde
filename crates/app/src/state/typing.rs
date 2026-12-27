use std::collections::VecDeque;

use terminal::Prompt;
use unicode_segmentation::UnicodeSegmentation;

/// Pi sends 256 UTF-16 units of each side of the cursor, less half of a character cut in two.
const CUT: usize = 255;
/// The least of a line's end that says it's the same line.
const ENOUGH: usize = 32;

/// The line Pi's cursor is on: what Pi last said of it, and what's been typed since.
pub struct Known {
    pub confirmed: Line,
    pub unconfirmed: VecDeque<Edit>,
    pub line: Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Type(char),
    Backspace,
    Return,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub before: String,
    pub after: String,
    /// The line may go on to the left of `before`.
    pub cut: bool,
}

impl Line {
    fn of(prompt: &Prompt) -> Line {
        Line {
            before: prompt.before.clone(),
            after: prompt.after.clone(),
            cut: units(&prompt.before) >= CUT,
        }
    }

    pub fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Type(c) => self.before.push(c),
            Edit::Backspace => {
                let last = self.before.grapheme_indices(true).next_back();
                self.before.truncate(last.map_or(0, |(at, _)| at));
            }
            Edit::Return => *self = Line::default(),
        }
    }

    fn is(&self, prompt: &Prompt) -> bool {
        let (ours, theirs) = (self.before.as_str(), prompt.before.as_str());
        let same = ours == theirs
            || units(theirs) >= CUT && ours.ends_with(theirs)
            || self.cut && units(ours) >= ENOUGH && theirs.ends_with(ours);
        same && self.after == prompt.after
    }

    /// Pi says so too, a moment later.
    pub fn raw(&self) -> bool {
        let line = self.before.trim_start();
        let command =
            line.starts_with('!') || line.starts_with('/') && !line.contains(char::is_whitespace);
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
        let mut line = self.confirmed.clone();
        let mut edits = self.unconfirmed.iter();
        let mut done = 0;
        while !line.is(prompt) {
            line.edit(*edits.next()?);
            done += 1;
        }
        self.confirmed = line;
        Some(self.unconfirmed.drain(..done).collect())
    }
}

pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}
