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
    /// Whether it went more sideways than up or down over that stretch.
    along: bool,
    cell: (f32, f32),
    /// The most characters in a row.
    width: u16,
}

impl Drag {
    pub fn new(at: (f32, f32), cell: (f32, f32), width: u16) -> Option<Drag> {
        (cell.0 > 0.0 && cell.1 > 0.0).then(|| Drag {
            from: at,
            path: [at].into(),
            along: false,
            cell,
            width,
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
        let rows = rows(&characters, self.width.into());
        let row = rows.iter().rposition(|row| row.start <= cursor);
        let row = row.unwrap_or_default();
        let col = cursor - rows[row].start;

        // A thumb swings in an arc, so what it drifts up or down on its way along isn't meant.
        if self.goes_along(at) {
            self.from.1 = at.1;
        }
        let gone = |from: f32, at: f32, cell: f32| ((at - from) / cell).round() as isize;
        let down = row as isize + gone(self.from.1, at.1, self.cell.1);
        let along = col as isize + gone(self.from.0, at.0, self.cell.0);
        let new_row = down.clamp(0, rows.len() as isize - 1) as usize;
        let most = along.clamp(0, self.width as isize) as usize;
        let new_col = most.min(last(&rows, new_row));

        if down != new_row as isize {
            self.from.1 = at.1;
        } else {
            self.from.1 += (new_row as f32 - row as f32) * self.cell.1;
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
    fn goes_along(&mut self, at: (f32, f32)) -> bool {
        self.path.push_back(at);
        let far = |from: &(f32, f32)| (at.0 - from.0).hypot(at.1 - from.1) >= self.cell.1 / 2.0;
        if let Some(last) = self.path.iter().rposition(far) {
            self.path.drain(..last);
            let from = self.path[0];
            self.along = (at.0 - from.0).abs() >= (at.1 - from.1).abs();
        }
        self.along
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
