use std::collections::VecDeque;
use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use herdr_frontend::state::typing::units;

/// A finger that drags the cursor from the space bar. iOS says how far it has gone, not past which
/// characters.
#[derive(Clone, Debug)]
pub struct Drag {
    /// Where the finger was, or would have been, with the cursor where it is.
    from: (f32, f32),
    /// Its last stretch, about half a row's height long.
    path: VecDeque<(f32, f32)>,
    way: Way,
    /// The edge of its row that the finger is still by since it came in: -1 the top, 1 the bottom.
    entered_by: f32,
    cell: (f32, f32),
    rows: Rows,
}

/// Where the rows of a text box are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rows {
    /// The most characters in one, where every letter is as wide.
    Of(u16),
    /// Where each starts, in UTF-16 units.
    At(Vec<usize>),
}

impl From<u16> for Rows {
    fn from(width: u16) -> Rows {
        Rows::Of(width)
    }
}

impl Rows {
    fn of(&self, characters: &[&str]) -> Vec<Range<usize>> {
        let starts = match self {
            Rows::Of(width) => return rows(characters, (*width).into()),
            Rows::At(starts) => starts,
        };
        let mut passed = 0;
        let (mut out, mut start) = (Vec::new(), 0);
        for (i, c) in characters.iter().enumerate() {
            if i > start && starts.contains(&passed) {
                let end = if characters[i - 1] == "\n" { i - 1 } else { i };
                out.push(start..end);
                start = i;
            }
            passed += units(c);
        }
        let ends_a_line = characters.last() == Some(&"\n") && characters.len() > start;
        let end = characters.len() - usize::from(ends_a_line);
        out.push(start..end);
        if ends_a_line {
            out.push(characters.len()..characters.len());
        }
        out
    }

    fn widest(&self, rows: &[Range<usize>]) -> usize {
        match self {
            Rows::Of(width) => (*width).into(),
            Rows::At(_) => rows.iter().map(Range::len).max().unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Vertical,
    /// Vertical until a moment ago.
    Turning,
    Along,
}

/// How far into a row the finger is still by the edge it came in by, and how far past that edge it
/// then takes to go back. In rows.
const RETURN: f32 = 0.2;

impl Drag {
    pub fn new(at: (f32, f32), cell: (f32, f32), rows: Rows) -> Option<Drag> {
        (cell.0 > 0.0 && cell.1 > 0.0).then(|| Drag {
            from: at,
            path: [at].into(),
            way: Way::Vertical,
            entered_by: 0.0,
            cell,
            rows,
        })
    }

    /// Where in `text` the cursor goes from `cursor`. At an edge the finger drags on nothing, so
    /// turning back moves the cursor at once.
    pub fn to(&mut self, at: (f32, f32), text: &str, cursor: usize) -> usize {
        let characters: Vec<&str> = text.graphemes(true).collect();
        let mut passed = 0;
        let before = characters.iter().take_while(|c| {
            passed += units(c);
            passed <= cursor
        });
        let cursor = before.count();
        let rows = self.rows.of(&characters);
        let row = rows.iter().rposition(|row| row.start <= cursor);
        let row = row.unwrap_or_default();
        let col = cursor - rows[row].start;

        // A thumb swings in an arc, so what it drifts up or down on its way along isn't meant.
        // One going up or down often stops just by an edge of the row, and the least drift as it
        // turns along would cross it.
        self.way = self.goes(at);
        if self.way == Way::Along {
            (self.from.1, self.entered_by) = (at.1, 0.0);
        }
        let past = (at.1 - self.from.1) / self.cell.1;
        let back = past * self.entered_by > 0.0;
        let enough = if back { 0.5 + RETURN } else { 0.5 };
        let crosses = self.way != Way::Turning && past.abs() >= enough;
        let down = row as isize + if crosses { past.round() as isize } else { 0 };
        let gone = |from: f32, at: f32, cell: f32| ((at - from) / cell).round() as isize;
        let along = col as isize + gone(self.from.0, at.0, self.cell.0);
        let new_row = down.clamp(0, rows.len() as isize - 1) as usize;
        let most = along.clamp(0, self.rows.widest(&rows) as isize) as usize;
        let new_col = most.min(last(&rows, new_row));

        if down != new_row as isize {
            self.from.1 = at.1;
        } else {
            self.from.1 += (new_row as f32 - row as f32) * self.cell.1;
        }
        if new_row != row {
            self.entered_by = if new_row < row { 1.0 } else { -1.0 };
        }
        if 0.5 - (at.1 - self.from.1) / self.cell.1 * self.entered_by >= RETURN {
            self.entered_by = 0.0;
        }
        if along != most as isize {
            self.from.0 = at.0 - (most - new_col) as f32 * self.cell.0;
        } else {
            self.from.0 += (new_col as f32 - col as f32) * self.cell.0;
        }
        let to = rows[new_row].start + new_col;
        characters[..to].iter().map(|c| units(c)).sum()
    }

    /// Until the finger is half a row from where it was, it goes on as before: turning back, it's
    /// near where it came from, which says nothing of its way.
    fn goes(&mut self, at: (f32, f32)) -> Way {
        self.path.push_back(at);
        let row = self.cell.1;
        let last = |path: &VecDeque<(f32, f32)>, rows: f32| {
            let far = |from: &(f32, f32)| (at.0 - from.0).hypot(at.1 - from.1) >= rows * row;
            path.iter().rposition(far)
        };
        let along = |from: (f32, f32)| (at.0 - from.0).abs() >= (at.1 - from.1).abs();
        if let Some(from) = last(&self.path, 0.5) {
            self.path.drain(..from);
            if along(self.path[0]) {
                return Way::Along;
            }
        } else if self.way == Way::Along {
            return Way::Along;
        }
        let mut lately = [0.15, 0.05]
            .iter()
            .filter_map(|&rows| last(&self.path, rows));
        if lately.any(|from| along(self.path[from])) {
            Way::Turning
        } else {
            Way::Vertical
        }
    }
}

/// The rows of a text box that starts a word that doesn't fit on the next one.
fn rows(characters: &[&str], width: usize) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let (mut start, mut word) = (0, 0);
    for (i, &c) in characters.iter().enumerate() {
        if c == "\n" {
            rows.push(start..i);
            (start, word) = (i + 1, i + 1);
        } else if c == " " {
            word = i + 1;
        } else if i - start >= width {
            let next = if word > start { word } else { i };
            rows.push(start..next);
            (start, word) = (next, next);
        }
    }
    rows.push(start..characters.len());
    rows
}

/// The last column the cursor takes in a row. Past the end of one that wraps, it's in the next.
fn last(rows: &[Range<usize>], row: usize) -> usize {
    let wraps = rows.get(row + 1).is_some_and(|n| n.start == rows[row].end);
    rows[row].len() - usize::from(wraps)
}
