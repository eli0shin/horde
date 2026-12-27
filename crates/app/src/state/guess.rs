use std::collections::VecDeque;

use rune::{Key, KeyEvent};
use terminal::{Cell, CellFlags, Prompt, Row, Snapshot, Width};

use super::typing::{Edit, Known, Line};
use super::{Answer, State};

/// The shortest round trip that letters are drawn ahead of.
const SLOW: f64 = 0.06;
/// The longest a letter stays drawn before Pi is asked whether it has it.
const DOUBTFUL: f64 = 2.0;
/// How many of the lines Pi had before to look for on its screen.
const BEHIND: usize = 16;

/// The letters typed into one Pi that its screen doesn't show yet.
#[derive(Default)]
pub(super) struct Guesses {
    /// `None` while Pi's text isn't what was expected.
    known: Option<Known>,
    /// Only Pi knows what the last key did. What was typed before it still counts.
    stopped: bool,
    /// When each of the unconfirmed was typed.
    typed_at: VecDeque<f64>,
    /// What Pi said before, which its screen may still show, each with what came between it and the next.
    behind: VecDeque<(Line, Vec<Edit>)>,
    /// Everything typed since the last question, unless a key that isn't an [`Edit`] was.
    since: Option<Vec<(Edit, f64)>>,
    keyed: u64,
    trip: f64,
    drawing: bool,
}

impl Guesses {
    pub(super) fn lose(&mut self) {
        self.known = None;
        self.stopped = false;
        self.typed_at.clear();
        self.behind.clear();
    }

    fn stray(&mut self, keyed: u64) {
        if self.keyed != keyed {
            self.keyed = keyed;
            self.since = None;
            self.stopped = self.known.is_some();
        }
    }

    fn typed(&mut self, edits: &[Edit], now: f64) {
        for &edit in edits {
            if let Some(since) = &mut self.since {
                since.push((edit, now));
            }
            self.edit(edit, now);
        }
    }

    fn edit(&mut self, edit: Edit, now: f64) {
        let Some(known) = self.known.as_mut().filter(|_| !self.stopped) else {
            return;
        };
        if edit == Edit::Backspace && known.line.before.is_empty() {
            self.stopped = true;
        } else {
            known.edit(edit);
            self.typed_at.push_back(now);
        }
    }

    pub(super) fn asked(&mut self, keyed: u64) {
        self.stray(keyed);
        self.since = Some(Vec::new());
    }

    /// Pi's text no longer counts, nor does anything on its way to it.
    pub(super) fn forget(&mut self) {
        self.since = None;
        self.lose();
    }

    /// `trip` is how long the last question took, when this answers it.
    pub(super) fn hear(&mut self, prompt: &Prompt, trip: Option<f64>, keyed: u64, now: f64) {
        self.stray(keyed);
        self.trip = trip.unwrap_or(self.trip);
        if let Some(known) = &mut self.known {
            let was = known.confirmed.clone();
            match known.confirm(prompt) {
                Some(edits) if edits.is_empty() => {}
                Some(edits) => {
                    let typed_at = self.typed_at.drain(..edits.len()).next_back();
                    self.trip = typed_at.map_or(self.trip, |at| now - at);
                    self.behind.push_back((was, edits));
                    if self.behind.len() > BEHIND {
                        self.behind.pop_front();
                    }
                }
                None => self.lose(),
            }
        }
        let since = self.since.as_ref().filter(|_| trip.is_some());
        if let Some(since) = since
            && (self.known.is_none() || self.stopped || self.typed_at.len() != since.len())
        {
            let since = since.clone();
            self.start(prompt);
            for (edit, at) in since {
                self.edit(edit, at);
            }
        }
    }

    /// Pi has everything typed, and `prompt` is what came of it.
    fn start(&mut self, prompt: &Prompt) {
        self.stopped = false;
        self.typed_at.clear();
        self.known = Some(Known::new(prompt));
    }

    /// The oldest unconfirmed letter's time. A Return may change nothing for Pi to confirm.
    fn waiting_since(&self) -> Option<f64> {
        let edits = self.known.iter().flat_map(|known| &known.unconfirmed);
        let mut waiting = edits.zip(&self.typed_at);
        let (_, &at) = waiting.find(|(edit, _)| **edit != Edit::Return)?;
        Some(at)
    }

    /// Turned on and off only where nobody can see it: a letter that's drawn stays.
    fn weigh(&mut self, now: f64) {
        let waited = self.waiting_since().map_or(0.0, |at| now - at);
        if self.trip.max(waited) > SLOW {
            self.drawing = true;
        } else if self.typed_at.is_empty() && self.behind.is_empty() {
            self.drawing = false;
        }
    }

    /// The prompt's row with what its screen doesn't have yet, and the cursor's column in it.
    fn row(&mut self, snapshot: &Snapshot) -> Option<(u16, Row, u16)> {
        let place = Place::of(snapshot)?;
        let (fit, line, edits) = self.left_to_draw(&place)?;
        let (cells, col) = place.draw(fit, line, &edits)?;
        let row = Row {
            cells,
            matches: Vec::new(),
            link: None,
            ..place.row.clone()
        };
        Some((place.y, row, col))
    }

    /// Which of the lines Pi has had is on its screen, and what was typed since.
    fn left_to_draw(&mut self, place: &Place) -> Option<(Fit, Line, Vec<Edit>)> {
        let known = self.known.as_ref()?;
        if let Some(fit) = place.fits(&known.confirmed) {
            self.behind.clear();
            let edits = known.unconfirmed.iter().copied().collect();
            return Some((fit, known.confirmed.clone(), edits));
        }
        let shown = self.behind.iter().enumerate().rev();
        let mut fits = shown.filter_map(|(i, (line, _))| Some((i, place.fits(line)?)));
        if let Some((i, fit)) = fits.next() {
            self.behind.drain(..i);
            let since = self.behind.iter().flat_map(|(_, edits)| edits);
            let edits = since.chain(&known.unconfirmed).copied().collect();
            return Some((fit, self.behind[0].0.clone(), edits));
        }
        let mut line = known.confirmed.clone();
        let mut edits = known.unconfirmed.iter().copied();
        while let Some(edit) = edits.next() {
            line.edit(edit);
            if let Some(fit) = place.fits(&line) {
                return Some((fit, line, edits.collect()));
            }
        }
        None
    }
}

/// The row of Pi's block cursor.
struct Place<'a> {
    row: &'a Row,
    above: String,
    y: u16,
    col: usize,
    before: String,
    after: String,
}

#[derive(Clone, Copy)]
struct Fit {
    padding: usize,
    /// The line starts on a row above.
    wrapped: bool,
}

impl<'a> Place<'a> {
    fn of(snapshot: &'a Snapshot) -> Option<Place<'a>> {
        let cursor = &snapshot.cursor;
        let (col, y) = cursor.position?;
        if cursor.visible || cursor.wide_tail || snapshot.copy.is_some() {
            return None;
        }
        let row: &Row = snapshot.screen.get(usize::from(y))?;
        let col = usize::from(col);
        if !row.cells.get(col)?.flags.contains(CellFlags::INVERSE) {
            return None;
        }
        let above = usize::from(y).checked_sub(1);
        let above = above.map_or(String::new(), |y| snapshot.line(y));
        Some(Place {
            row,
            above: above.trim().to_owned(),
            y,
            col,
            before: terminal::text_of(&row.cells[..col]),
            after: terminal::text_of(&row.cells[col..]).trim_end().to_owned(),
        })
    }

    fn fits(&self, line: &Line) -> Option<Fit> {
        if self.after != line.after.trim_end() {
            return None;
        }
        let text = self.before.trim_start_matches(' ');
        let indent = self.before.len() - text.len();
        let whole = (0..=indent).find(|&padding| self.before[padding..] == line.before);
        if let Some(padding) = whole {
            let wrapped = line.cut;
            return Some(Fit { padding, wrapped });
        }
        let start = line
            .before
            .strip_suffix(text)
            .filter(|_| !text.is_empty())?;
        let follows = !self.above.is_empty() && start.trim_end().ends_with(&self.above);
        follows.then_some(Fit {
            padding: indent,
            wrapped: true,
        })
    }

    /// Stops at the first edit that only Pi can place: it may wrap the line, open a menu or send it.
    fn draw(&self, fit: Fit, mut line: Line, edits: &[Edit]) -> Option<(Vec<Cell>, u16)> {
        let mut cells = self.row.cells[..self.col].to_vec();
        let rest = &self.row.cells[self.col..];
        let cursor = &rest[0];
        let blank = Cell {
            text: "".into(),
            width: Width::Narrow,
            flags: cursor.flags.without(CellFlags::INVERSE),
            ..cursor.clone()
        };
        let shown = rest.iter().rposition(|cell| !is_space(cell));
        let after = shown.map_or(0, |last| last + 1);
        let after = after.max(line.after.chars().count());
        let room = self.row.cells.len() - fit.padding.max(1);
        // Pi wraps by words, so a shorter first word may go back to the row above.
        let first_word = |cells: &[Cell]| fit.wrapped && !cells[fit.padding..].iter().any(is_space);
        for &edit in edits {
            line.edit(edit);
            if line.raw() {
                break;
            }
            match edit {
                Edit::Type(c) if one_cell(c) => {
                    let splits = c == ' ' && after > 0 && first_word(&cells);
                    if splits || cells.len() + 1 + after > room {
                        break;
                    }
                    cells.push(Cell {
                        text: (&*c.encode_utf8(&mut [0; 4])).into(),
                        ..blank.clone()
                    });
                }
                Edit::Backspace if cells.len() > fit.padding => {
                    let left = cells.len() - 1;
                    let mut text = cells[left].text.as_str().chars();
                    let one = text.next().is_none_or(one_cell) && text.next().is_none();
                    if !one || first_word(&cells[..left]) {
                        break;
                    }
                    cells.truncate(left);
                }
                _ => break,
            }
        }
        let col = cells.len();
        cells.extend_from_slice(rest);
        cells.resize(self.row.cells.len(), blank);
        (cells != self.row.cells).then_some((cells, col as u16))
    }
}

fn is_space(cell: &Cell) -> bool {
    cell.width == Width::Narrow && matches!(cell.text.as_str(), "" | " ")
}

/// Whether every terminal gives `c` one cell of its own, whatever is before it.
fn one_cell(c: char) -> bool {
    matches!(c, ' '..='~' | '\u{a1}'..='\u{ac}' | '\u{ae}'..='\u{24f}')
}

/// What a key does to Pi's text, or `None` when only Pi knows.
pub(super) fn edits(ev: &KeyEvent) -> Option<Vec<Edit>> {
    if ev.mods.ctrl || ev.mods.alt {
        return None;
    }
    match &ev.key {
        Key::Text(text) => text_edits(text),
        Key::Backspace => Some(vec![Edit::Backspace]),
        Key::Enter => Some(vec![Edit::Return]),
        _ => None,
    }
}

pub(super) fn text_edits(text: &str) -> Option<Vec<Edit>> {
    let edit = |c: char| (!c.is_control()).then_some(Edit::Type(c));
    text.chars().map(edit).collect()
}

impl State {
    /// Counts what goes to the terminal at `address`, and draws it there if it's Pi's.
    pub(super) fn keyed_into(&mut self, address: &str, edits: Option<Vec<Edit>>) {
        let before = self.prompts.keyed;
        self.prompts.keyed += 1;
        if self.mobile.is_none() {
            return;
        }
        let Some(viewer) = self.viewers.get_mut(address) else {
            return;
        };
        if let Some(edits) = edits.filter(|_| viewer.takes_input()) {
            viewer.guesses.stray(before);
            viewer.guesses.keyed = self.prompts.keyed;
            viewer.guesses.typed(&edits, self.now);
        }
    }

    pub(super) fn draw_guesses(&mut self) -> bool {
        if self.mobile.is_none() {
            return false;
        }
        let mut changed = false;
        for address in self.model.visible_terminals() {
            let prompting = self.prompting(&address);
            let in_use = self.in_use() == Some(address.as_str());
            let (now, keyed) = (self.now, self.prompts.keyed);
            let Some(viewer) = self.viewers.get(&address) else {
                continue;
            };
            let holding = self.holding(viewer);
            let answer = viewer.asking.answer(keyed, now, holding);
            let viewer = self.viewers.get_mut(&address).expect("found above");
            let prompt = viewer.prompt.as_ref().filter(|p| prompting && p.focus);
            let guesses = &mut viewer.guesses;
            guesses.stray(keyed);
            guesses.weigh(now);
            if let Some(prompt) = prompt
                && in_use
                && guesses.drawing
                && (guesses.known.is_none() || guesses.stopped)
            {
                match answer {
                    Answer::Current => guesses.start(prompt),
                    Answer::Stale => viewer.asking.owe(),
                    Answer::Awaited => {}
                }
            }
            let waiting = guesses.waiting_since().filter(|_| in_use && !holding);
            let due = waiting.map(|at| at + if guesses.drawing { DOUBTFUL } else { SLOW });
            if due.is_some_and(|due| now >= due) {
                viewer.asking.owe();
            }
            let row = match (&viewer.pane, prompt) {
                (Some(pane), Some(prompt)) if guesses.drawing && !prompt.raw => {
                    guesses.row(&pane.snapshot)
                }
                _ => None,
            };
            if let Some(pane) = &mut viewer.pane {
                changed |= pane.guess(row);
            }
            if let Some(due) = due.filter(|&due| now < due) {
                self.wake_at(due);
            }
        }
        changed
    }
}
