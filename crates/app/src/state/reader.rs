use std::ops::Range as Bytes;

use model::copy_mode::{Buffer, Command, Object, Pos, Range, Row, Session, Visual};
use model::questions::{Context, Key};
use model::{Event, QuestionCopy};
use rune_kit::markdown::Rendered;

use super::State;
use crate::mobile::{Edit, Handle};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Context(usize),
    Question,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    part: Part,
    start: usize,
    text: String,
    first: bool,
}

pub struct Page {
    context: String,
    rendered: Rendered,
    lines: Vec<Line>,
    cols: usize,
    view: (usize, usize),
}

impl Page {
    pub fn new(context: Option<&str>, question: Option<&str>) -> Page {
        let context = context.unwrap_or_default().to_owned();
        let rendered = Rendered::new(&context);
        let mut lines = Vec::new();
        let mut add = |part: Part, text: &str| {
            let mut start = 0;
            for (i, line) in text.split('\n').enumerate() {
                lines.push(Line {
                    part,
                    start,
                    text: line.to_owned(),
                    first: i == 0,
                });
                start += line.len() + 1;
            }
        };
        for (i, block) in rendered.texts().enumerate() {
            add(Part::Context(i), block);
        }
        if let Some(question) = question {
            add(Part::Question, question);
        }
        let cols = lines
            .iter()
            .map(|l| l.text.chars().count())
            .max()
            .unwrap_or(0)
            + 1;
        let height = lines.len();
        Page {
            context,
            rendered,
            lines,
            cols,
            view: (0, height),
        }
    }

    pub fn laid_out(mut self, laid: &Laid, scrolled: f32, style: rune::TextStyle) -> Page {
        if let Some(view) = self.view_in(laid, scrolled, style) {
            self.view = view;
        }
        self
    }

    fn row_spans(&self, laid: &Laid, style: rune::TextStyle) -> Option<Vec<(f32, f32)>> {
        let mut lines = std::collections::HashMap::new();
        let mut spans = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            let Part::Context(_) = line.part else {
                break;
            };
            let spot = laid.spots.iter().find(|s| s.part == line.part)?;
            let laid = lines.entry(line.part).or_insert_with(|| {
                rune::text::measure_lines(&self.text_of(line.part), style, Some(spot.rect[2] + 0.5))
            });
            let height = spot.rect[3] / laid.len().max(1) as f32;
            let at =
                |byte: usize| laid.iter().rposition(|(r, _)| r.start <= byte).unwrap_or(0) as f32;
            let first = spot.rect[1] + at(line.start) * height;
            let last = spot.rect[1] + (at(line.start + line.text.len()) + 1.0) * height;
            spans.push((first, last));
        }
        Some(spans)
    }

    fn view_in(
        &self,
        laid: &Laid,
        scrolled: f32,
        style: rune::TextStyle,
    ) -> Option<(usize, usize)> {
        let viewport = laid.viewport?;
        let (top, bottom) = (viewport[1] + scrolled, viewport[1] + scrolled + viewport[3]);
        let spans = self.row_spans(laid, style)?;
        let first = spans
            .iter()
            .position(|&(_, end)| end > top + 0.5)
            .unwrap_or(spans.len());
        let shown = spans[first..]
            .iter()
            .take_while(|&&(_, end)| end <= bottom + 0.5)
            .count()
            .max(1);
        let height = if first + shown >= spans.len() {
            self.lines.len() - first
        } else {
            shown
        };
        Some((first, height))
    }

    pub fn scroll_for(&self, laid: &Laid, row: usize, style: rune::TextStyle) -> Option<f32> {
        let viewport = laid.viewport?;
        let spans = self.row_spans(laid, style)?;
        let (start, _) = spans.get(row)?;
        Some(start - viewport[1])
    }

    pub fn last_shown(&self) -> usize {
        let (top, height) = self.view;
        (top + height).min(self.lines.len()).saturating_sub(1)
    }

    pub fn row_count(&self) -> usize {
        self.lines.len()
    }

    pub fn row_text(&self, row: usize) -> &str {
        self.lines.get(row).map_or("", |l| l.text.as_str())
    }

    pub fn part_of(&self, row: usize) -> Option<Part> {
        self.lines.get(row).map(|l| l.part)
    }

    fn cols_of(&self, y: usize, range: &Range) -> Option<(usize, usize)> {
        let len = self.lines.get(y)?.text.chars().count();
        let (from, to) = match range.kind {
            Visual::Chars => (
                if y == range.start.row {
                    range.start.col
                } else {
                    0
                },
                if y == range.end.row {
                    range.end.col + 1
                } else {
                    len
                },
            ),
            Visual::Lines => (0, len),
            Visual::Block => {
                let (a, b) = (range.start.col, range.end.col);
                (a.min(b), a.max(b) + 1)
            }
        };
        Some((from.min(len), to.min(len)))
    }

    fn bytes(&self, y: usize, (from, to): (usize, usize)) -> Bytes<usize> {
        let text = &self.lines[y].text;
        let at = |col: usize| text.char_indices().nth(col).map_or(text.len(), |(b, _)| b);
        at(from)..at(to)
    }

    fn rows_of(range: &Range) -> std::ops::RangeInclusive<usize> {
        range.start.row.min(range.end.row)..=range.start.row.max(range.end.row)
    }

    pub fn text(&self, range: Range) -> String {
        let mut out = String::new();
        for y in Self::rows_of(&range) {
            let Some(cols) = self.cols_of(y, &range) else {
                break;
            };
            if y != range.start.row.min(range.end.row) {
                out.push_str(if self.lines[y].first { "\n\n" } else { "\n" });
            }
            out.push_str(self.lines[y].text[self.bytes(y, cols)].trim_end());
        }
        out
    }

    pub fn spans(&self, range: Range) -> Vec<(Part, Bytes<usize>)> {
        Self::rows_of(&range)
            .filter_map(|y| {
                let cols = self.cols_of(y, &range)?;
                let bytes = self.bytes(y, cols);
                let line = &self.lines[y];
                (!bytes.is_empty())
                    .then(|| (line.part, line.start + bytes.start..line.start + bytes.end))
            })
            .collect()
    }

    pub fn cell(&self, at: Pos) -> Option<(Part, Bytes<usize>)> {
        let line = self.lines.get(at.row)?;
        let bytes = self.bytes(at.row, (at.col, at.col + 1));
        (!bytes.is_empty()).then(|| (line.part, line.start + bytes.start..line.start + bytes.end))
    }

    pub fn source(&self, block: usize, bytes: Bytes<usize>) -> Vec<Bytes<usize>> {
        self.rendered.source_ranges(&self.context, block, bytes)
    }

    pub fn parts(&self) -> Vec<(Part, Bytes<usize>)> {
        let mut parts: Vec<(Part, Bytes<usize>)> = Vec::new();
        for line in &self.lines {
            let end = line.start + line.text.len();
            match parts.last_mut() {
                Some((part, bytes)) if *part == line.part => bytes.end = end,
                _ => parts.push((line.part, line.start..end)),
            }
        }
        parts
    }

    pub fn end(&self) -> Pos {
        let row = self.lines.len().saturating_sub(1);
        Pos::new(row, self.row_text(row).chars().count().saturating_sub(1))
    }

    pub fn text_of(&self, part: Part) -> String {
        let lines: Vec<&str> = self
            .lines
            .iter()
            .filter(|l| l.part == part)
            .map(|l| l.text.as_str())
            .collect();
        lines.join("\n")
    }

    pub fn word(&mut self, at: Pos) -> (Pos, Pos) {
        let mut session = Session::new(at);
        session.run(
            &Command::Select {
                object: Object::Word { big: false },
                inner: true,
                count: 1,
            },
            self,
        );
        (session.anchor.unwrap_or(at), session.cursor)
    }

    pub fn byte_under(
        &self,
        spots: &[Spot],
        style: rune::TextStyle,
        (x, y): (f32, f32),
    ) -> Option<(Part, usize)> {
        let spot = spots.iter().find(|s| {
            let [left, top, w, h] = s.rect;
            (left..left + w).contains(&x) && (top..top + h).contains(&y)
        })?;
        let text = self.text_of(spot.part);
        let lines = rune::text::measure_lines(&text, style, Some(spot.rect[2] + 0.5));
        let row = (y - spot.rect[1]) * lines.len() as f32 / spot.rect[3];
        let (line, _) = lines.get(row as usize)?;
        let dx = x - spot.rect[0];
        let (at, _) = text[line.clone()].char_indices().find(|&(i, c)| {
            let end = line.start + i + c.len_utf8();
            dx < rune::text::advance(&text[line.start..end], style)
        })?;
        Some((spot.part, line.start + at))
    }

    pub fn hit(&self, spots: &[Spot], style: rune::TextStyle, (x, y): (f32, f32)) -> Option<Pos> {
        let away = |r: &[f32; 4]| {
            let dy = (r[1] - y).max(y - (r[1] + r[3])).max(0.0);
            let dx = (r[0] - x).max(x - (r[0] + r[2])).max(0.0);
            dy * 1000.0 + dx
        };
        let spot = spots
            .iter()
            .filter(|s| s.rect[2] > 0.0 && s.rect[3] > 0.0)
            .min_by(|a, b| away(&a.rect).total_cmp(&away(&b.rect)))?;
        let text = self.text_of(spot.part);
        let lines = rune::text::measure_lines(&text, style, Some(spot.rect[2] + 0.5));
        let last = lines.len().checked_sub(1)?;
        let row = ((y - spot.rect[1]) * lines.len() as f32 / spot.rect[3]).floor();
        let (line, _) = &lines[(row.max(0.0) as usize).min(last)];
        let dx = x - spot.rect[0];
        let mut byte = line.start;
        for (i, c) in text[line.clone()].char_indices() {
            let at = line.start + i;
            let left = rune::text::advance(&text[line.start..at], style);
            let right = rune::text::advance(&text[line.start..at + c.len_utf8()], style);
            if dx < (left + right) / 2.0 {
                break;
            }
            byte = at + c.len_utf8();
        }
        let at = self.at(spot.part, byte)?;
        let last = self.row_text(at.row).chars().count().saturating_sub(1);
        Some(Pos::new(at.row, at.col.min(last)))
    }

    pub fn at(&self, part: Part, byte: usize) -> Option<Pos> {
        let row = self
            .lines
            .iter()
            .rposition(|l| l.part == part && l.start <= byte)?;
        let line = &self.lines[row];
        let within = (byte - line.start).min(line.text.len());
        let col = line.text[..within].chars().count();
        Some(Pos::new(row, col))
    }
}

impl Buffer for Page {
    fn rows(&self) -> usize {
        self.lines.len().max(1)
    }

    fn cols(&self) -> usize {
        self.cols
    }

    fn row(&mut self, y: usize) -> Row {
        let text = self.lines.get(y).map_or("", |l| l.text.as_str());
        Row::from_text(text, self.cols, false)
    }

    fn view(&self) -> (usize, usize) {
        self.view
    }

    fn matches(&mut self, query: &str) -> Vec<(Pos, Pos)> {
        let needle: Vec<char> = query.chars().map(|c| c.to_ascii_lowercase()).collect();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for (y, line) in self.lines.iter().enumerate() {
            let cells: Vec<char> = line.text.chars().map(|c| c.to_ascii_lowercase()).collect();
            for x in 0..cells.len() {
                if cells[x..].starts_with(&needle) {
                    hits.push((Pos::new(y, x), Pos::new(y, x + needle.len() - 1)));
                }
            }
        }
        hits
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub viewport: Option<[f32; 4]>,
    pub spots: Vec<Spot>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub part: Part,
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    pub key: Key,
    pub anchor: Pos,
    pub focus: Pos,
    grab: Option<(Handle, (f32, f32))>,
}

impl Touch {
    pub fn range(&self) -> Range {
        Range {
            start: self.anchor.min(self.focus),
            end: self.anchor.max(self.focus),
            kind: Visual::Chars,
        }
    }

    pub fn held(&self) -> Option<Handle> {
        self.grab.map(|(which, _)| which)
    }
}

pub struct Copying {
    pub key: Key,
    pub session: Session,
}

impl State {
    pub fn reader_page(&self) -> Option<(Key, Page)> {
        let questions = self.model.questions();
        let asking = questions.shown()?;
        let context = match questions.context(&asking.key) {
            Context::Text(text) => Some(text),
            Context::Loading | Context::Missing(_) => None,
        };
        let withdrawn = questions.withdrawn().is_some();
        let question = withdrawn.then_some(asking.question.as_str());
        let page = Page::new(context.as_deref(), question);
        Some((asking.key.clone(), page))
    }

    pub(super) fn question_copy(&mut self, step: QuestionCopy) {
        let Some((key, page)) = self.reader_page() else {
            return;
        };
        let scrolled = self
            .wheel
            .offset(crate::view::questions::CONTEXT, crate::view::wheel::Axis::Y)
            .unwrap_or(0.0);
        let style = self.face(self.scale).style();
        let mut page = page.laid_out(&self.reader_laid.borrow(), scrolled, style);
        let fresh = |page: &Page| Copying {
            key: key.clone(),
            session: Session::new(Pos::new(page.last_shown(), 0)),
        };
        let command = match step {
            QuestionCopy::Start => {
                self.reader_copy = Some(fresh(&page));
                self.ui.copy_cursor = true;
                self.redraw = true;
                return;
            }
            QuestionCopy::Run(command) => command,
        };
        let mut copying = match self.reader_copy.take() {
            Some(copying) if copying.key == key => copying,
            _ => fresh(&page),
        };
        let top = page.view().0;
        let out = copying.session.run(&command, &mut page);
        let moved = copying.session.top != top;
        let to = moved
            .then(|| page.scroll_for(&self.reader_laid.borrow(), copying.session.top, style))
            .flatten();
        let text = out.yank.map(|range| page.text(range));
        let yanked = match text {
            Some(text) if !text.is_empty() => {
                self.ui.copy = Some(text);
                true
            }
            _ => false,
        };
        self.reader_copy = Some(copying);
        match to {
            Some(offset) => self.ui.context_to = Some(offset),
            None => self.ui.copy_cursor = true,
        }
        self.redraw = true;
        if yanked {
            self.step(self.now, Event::QuestionYanked);
        }
    }

    pub fn reader_selected(&mut self, change: &rune::SelectionChange, tx: &mut rune::Tx) {
        if !self.copy_selected(change, tx) {
            tx.live_only();
        }
    }

    /// Copies what was just selected, when that's how he has it.
    pub(super) fn copy_selected(
        &mut self,
        change: &rune::SelectionChange,
        tx: &mut rune::Tx,
    ) -> bool {
        let text = change
            .selection()
            .map(|s| s.text().to_owned())
            .filter(|t| !t.is_empty());
        let copies = !change.dragging() && self.config.settings.copy_on_select;
        let Some(text) = text.filter(|_| copies) else {
            return false;
        };
        self.ui.copy = Some(text);
        self.apply_ui(tx);
        true
    }

    pub(super) fn copy_reader_selection(&mut self, ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
        let reading =
            self.model.mode().popup().is_some_and(|p| {
                p.popup() == Some(model::Popup::Questions) && p.copying().is_none()
            });
        let field = match reading {
            true => Some(&self.answer),
            false => self.chat_writing_to().and_then(|key| self.chat_box(&key)),
        };
        if field.is_none_or(|field| field.anchor != field.focus) {
            return false;
        }
        let copies = self.terminal_key(ev, tx) == Some(model::TerminalAction::Copy);
        let Some(text) = tx
            .text_selection()
            .map(|t| t.text().to_owned())
            .filter(|t| copies && !t.is_empty())
        else {
            return false;
        };
        self.ui.copy = Some(text);
        self.apply_ui(tx);
        true
    }

    /// What a key does in a terminal.
    pub(super) fn terminal_key(
        &self,
        ev: &rune::KeyEvent,
        tx: &rune::Tx,
    ) -> Option<model::TerminalAction> {
        let press = crate::chord::press(ev, tx.key_base())?;
        let keymap = self.model.keymap();
        match keymap.lookup_in(model::Context::normal(true), &[press]) {
            model::Lookup::Action(model::Action::Terminal(action)) => Some(action.clone()),
            _ => None,
        }
    }

    pub fn reader_touch(&self) -> Option<&Touch> {
        let touch = self.reader_touch.as_ref()?;
        let shown = self.model.questions().shown()?;
        (touch.key == shown.key).then_some(touch)
    }

    pub(super) fn reader_spots(&self, spots: &[Spot]) -> Vec<Spot> {
        let scrolled = self
            .wheel
            .offset(crate::view::questions::CONTEXT, crate::view::wheel::Axis::Y)
            .unwrap_or(0.0);
        spots
            .iter()
            .map(|s| match s.part {
                Part::Context(_) => Spot {
                    rect: [s.rect[0], s.rect[1] - scrolled, s.rect[2], s.rect[3]],
                    ..*s
                },
                Part::Question => *s,
            })
            .collect()
    }

    pub fn reader_long_press(&mut self, spots: &[Spot], p: rune::PointerEvent, tx: &mut rune::Tx) {
        let copying = self.model.mode().copy_vim().is_some();
        if copying || !self.mobile.as_ref().is_some_and(|mobile| mobile.finger) {
            return;
        }
        let Some((key, mut page)) = self.reader_page() else {
            return;
        };
        let style = self.face(self.scale).style();
        let Some(at) = page.hit(&self.reader_spots(spots), style, (p.window_x, p.window_y)) else {
            return;
        };
        let (anchor, focus) = page.word(at);
        self.reader_touch = Some(Touch {
            key,
            anchor,
            focus,
            grab: None,
        });
        tx.clear_text_selection();
        self.redraw = true;
    }

    pub fn reader_handle_drag(
        &mut self,
        spots: &[Spot],
        which: Handle,
        tip: (f32, f32),
        d: &rune::Drag,
    ) {
        let grab = self.reader_touch.as_mut().and_then(|touch| match d.phase {
            rune::Phase::Down | rune::Phase::Move => touch.grab,
            _ => touch.grab.take(),
        });
        let Some((key, page)) = self.reader_page() else {
            return;
        };
        let style = self.face(self.scale).style();
        let spots = self.reader_spots(spots);
        let Some(touch) = self.reader_touch.as_mut().filter(|t| t.key == key) else {
            return;
        };
        let from = match (d.phase, grab) {
            (rune::Phase::Down, _) => {
                touch.grab = Some((which, tip));
                tip
            }
            (_, Some((_, from))) => from,
            (_, None) => return,
        };
        let finger = (from.0 + d.dx, from.1 + d.dy);
        if let Some(at) = page.hit(&spots, style, finger) {
            let range = touch.range();
            let (fixed, moved) = match which {
                Handle::Start => (range.end, at.min(range.end)),
                Handle::End => (range.start, at.max(range.start)),
            };
            touch.anchor = fixed;
            touch.focus = moved;
        }
        self.redraw = true;
    }

    pub fn reader_edit(&mut self, edit: Edit, tx: &mut rune::Tx) {
        let Some((key, page)) = self.reader_page() else {
            return;
        };
        match edit {
            Edit::Copy => {
                if let Some(touch) = self.reader_touch.take().filter(|t| t.key == key) {
                    self.ui.copy = Some(page.text(touch.range()));
                }
            }
            Edit::SelectAll => {
                if let Some(touch) = self.reader_touch.as_mut() {
                    touch.anchor = Pos::new(0, 0);
                    touch.focus = page.end();
                }
            }
            Edit::Paste | Edit::More => {}
        }
        self.redraw = true;
        self.apply_ui(tx);
    }

    pub fn reader_tap(&mut self) -> bool {
        let selected = self.reader_touch.take().is_some();
        self.redraw |= selected;
        selected
    }

    pub(super) fn settle_reader_copy(&mut self) {
        let copying = self
            .model
            .mode()
            .popup()
            .is_some_and(|p| p.copying().is_some());
        if !copying {
            self.reader_copy = None;
        }
        let reading = self
            .model
            .mode()
            .popup()
            .is_some_and(|p| p.popup() == Some(model::Popup::Questions));
        if !reading || copying {
            self.reader_touch = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTEXT: &str = "Worker 047 found that **#21** needs a rebase.\n\n- CI is green\n- the cut is tomorrow\n\n```\nfn main() {}\nfn more() {}\n```";

    fn page() -> Page {
        Page::new(Some(CONTEXT), Some("Merge #21 first?"))
    }

    fn rows(page: &Page) -> Vec<&str> {
        (0..page.row_count()).map(|y| page.row_text(y)).collect()
    }

    #[test]
    fn the_page_is_the_contexts_drawn_lines_then_a_withdrawn_question() {
        let page = page();
        assert_eq!(
            rows(&page),
            [
                "Worker 047 found that #21 needs a rebase.",
                "CI is green",
                "the cut is tomorrow",
                "fn main() {}",
                "fn more() {}",
                "Merge #21 first?",
            ]
        );
        assert_eq!(page.last_shown(), 5);
        assert_eq!(page.part_of(5), Some(Part::Question));
        let open = Page::new(Some(CONTEXT), None);
        assert_eq!(open.row_count(), 5, "an open question isn't on the page");
        assert_eq!(open.last_shown(), 4);
        assert_eq!(open.part_of(4), Some(Part::Context(3)));
    }

    #[test]
    fn copying_takes_the_text_as_drawn_with_blank_lines_between_blocks() {
        let page = page();
        let chars = |start: Pos, end: Pos| Range {
            start,
            end,
            kind: Visual::Chars,
        };
        assert_eq!(
            page.text(chars(Pos::new(0, 22), Pos::new(0, 24))),
            "#21",
            "no ** markers"
        );
        assert_eq!(
            page.text(chars(Pos::new(3, 3), Pos::new(4, 6))),
            "main() {}\nfn more",
            "a code block's lines"
        );
        assert_eq!(
            page.text(chars(Pos::new(2, 4), Pos::new(5, 4))),
            "cut is tomorrow\n\nfn main() {}\nfn more() {}\n\nMerge"
        );
        let lines = Range {
            start: Pos::new(5, 3),
            end: Pos::new(5, 3),
            kind: Visual::Lines,
        };
        assert_eq!(page.text(lines), "Merge #21 first?");
    }

    #[test]
    fn a_selection_maps_back_to_the_markdown_source_and_the_question() {
        let page = page();
        let range = Range {
            start: Pos::new(0, 22),
            end: Pos::new(5, 4),
            kind: Visual::Chars,
        };
        let spans = page.spans(range);
        assert_eq!(spans.first(), Some(&(Part::Context(0), 22..41)));
        assert_eq!(spans.last(), Some(&(Part::Question, 0..5)));
        let (Part::Context(block), bytes) = spans[0].clone() else {
            panic!()
        };
        let source: Vec<&str> = page
            .source(block, bytes)
            .into_iter()
            .map(|r| &CONTEXT[r])
            .collect();
        assert_eq!(source.concat(), "#21 needs a rebase.");
        assert_eq!(page.cell(Pos::new(5, 0)), Some((Part::Question, 0..1)));
        assert_eq!(page.at(Part::Question, 6), Some(Pos::new(5, 6)));
        assert_eq!(page.at(Part::Context(3), 13), Some(Pos::new(4, 0)));
    }

    #[test]
    fn the_view_starts_at_the_first_row_the_scrolled_context_shows() {
        let page = Page::new(Some("one\n\ntwo\n\nthree\n\nfour"), Some("Ship?"));
        let style = rune::TextStyle::new(10.0, 400.0).lh(10.0);
        let spot = |block: usize| Spot {
            part: Part::Context(block),
            rect: [0.0, 100.0 + 20.0 * block as f32, 500.0, 10.0],
        };
        let laid = Laid {
            viewport: Some([0.0, 100.0, 500.0, 30.0]),
            spots: (0..4).map(spot).collect(),
        };
        assert_eq!(page.view_in(&laid, 0.0, style), Some((0, 2)));
        assert_eq!(page.view_in(&laid, 20.0, style), Some((1, 2)));
        assert_eq!(
            page.view_in(&laid, 50.0, style),
            Some((3, 2)),
            "the last block's in view, and the question under it"
        );
        assert_eq!(page.view_in(&Laid::default(), 0.0, style), None);
        assert_eq!(page.scroll_for(&laid, 2, style), Some(40.0));
        let page = page.laid_out(&laid, 20.0, style);
        assert_eq!(page.last_shown(), 2, "the last row it shows");
    }

    #[test]
    fn search_finds_every_match_on_the_page() {
        let mut page = page();
        assert_eq!(
            page.matches("#21"),
            [
                (Pos::new(0, 22), Pos::new(0, 24)),
                (Pos::new(5, 6), Pos::new(5, 8))
            ]
        );
    }
}
