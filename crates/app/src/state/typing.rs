use std::collections::VecDeque;

use terminal::Prompt;
use unicode_segmentation::UnicodeSegmentation;

/// Pi sends 256 UTF-16 units of each side of the cursor, less half of a character cut in two.
const CUT: usize = 255;
/// The least of a line's end that says it's the same line.
const ENOUGH: usize = 32;

/// The line Pi's cursor is on: what Pi last said of it, and what's been typed since.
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
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub before: String,
    pub after: String,
    /// The line may go on to the left of `before`.
    pub cut: bool,
}

impl Edit {
    pub fn key(self) -> Vec<u8> {
        match self {
            Edit::Type(c) => c.to_string().into_bytes(),
            Edit::Backspace => b"\x7f".to_vec(),
            Edit::Return => b"\r".to_vec(),
        }
    }
}

impl Line {
    pub(super) fn of(prompt: &Prompt) -> Line {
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
        self.raw_word() || self.shell()
    }

    /// Whether Pi runs all of it as a shell command.
    pub(super) fn shell(&self) -> bool {
        self.before.trim_start().starts_with('!') && !self.cut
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

    /// How many of the first `sent` Pi has: the most its text allows, so that nothing goes twice.
    pub fn arrived(&self, prompt: &Prompt, sent: usize) -> Option<(usize, Line)> {
        let mut line = self.confirmed.clone();
        let mut arrived = line.is(prompt).then(|| (0, line.clone()));
        for (i, &edit) in self.unconfirmed.iter().take(sent).enumerate() {
            line.edit(edit);
            if line.is(prompt) {
                arrived = Some((i + 1, line.clone()));
            }
        }
        arrived
    }

    /// The end of the line the first `sent` make, from the start of the word that the edits after
    /// them delete into.
    pub fn deleted_into(&self, sent: usize) -> Option<String> {
        let mut line = self.confirmed.clone();
        let mut edits = self.unconfirmed.iter().copied();
        edits.by_ref().take(sent).for_each(|edit| line.edit(edit));
        let whole = line.before.clone();
        let mut kept = whole.len();
        for edit in edits.take_while(|&edit| edit != Edit::Return) {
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
        theirs.ends_with(ours) || units(theirs) >= CUT && ours.ends_with(theirs)
    }

    pub fn is_empty(&self) -> bool {
        self.typed.before.is_empty()
    }

    pub fn ends_a_word(&self) -> bool {
        self.typed.before.ends_with(char::is_whitespace)
    }
}

pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}
