use std::ptr;
use std::time::{Duration, Instant};

use copy_mode::Pos;
use ghostty_vt_sys::*;

use super::copy::{Tracked, screen_point};
use super::{Scroll, Vt, ok, set};
use crate::input::{SelectAction, SelectEvent};
use crate::snapshot::SelectionEnd;

pub const AUTOSCROLL_EVERY: Duration = Duration::from_millis(15);

pub(super) struct Selector {
    gesture: GhosttySelectionGesture,
    press: GhosttySelectionGestureEvent,
    drag: GhosttySelectionGestureEvent,
    release: GhosttySelectionGestureEvent,
    tick: GhosttySelectionGestureEvent,
    extending: bool,
    last: Option<SelectEvent>,
    tick_at: Option<Instant>,
    last_row: Option<LastRow>,
    /// How far [`Vt::move_ends`] has taken each end from the middle of its cell.
    carried: [(f32, f32); 2],
    /// How far each has gone along its line since it last went up or down.
    along: [f32; 2],
    /// The edge of its line that each is still by since it came in: -1 the top, 1 the bottom.
    entered_by: [f32; 2],
}

/// How far into a line an end is still by the edge it came in by, and how far past that edge it then
/// takes to go back. In lines.
const RETURN: f32 = 0.2;

/// Two cells of the selection's last row, the last of its rows to go.
struct LastRow([Tracked; 2]);

impl LastRow {
    fn is_gone(&self) -> bool {
        let top_left = |mark: &Tracked| mark.get(GHOSTTY_POINT_TAG_SCREEN) == Some(Pos::new(0, 0));
        // A screen without scrollback moves what's on a row it scrolls away to the top left, and
        // doesn't say so.
        !self.0.iter().any(Tracked::is_there) || self.0.iter().all(top_left)
    }
}

impl Selector {
    pub(super) fn new() -> Selector {
        unsafe {
            let mut gesture: GhosttySelectionGesture = ptr::null_mut();
            ok(
                ghostty_selection_gesture_new(ptr::null(), &mut gesture),
                "ghostty_selection_gesture_new",
            );
            let event = |kind| {
                let mut event: GhosttySelectionGestureEvent = ptr::null_mut();
                ok(
                    ghostty_selection_gesture_event_new(ptr::null(), &mut event, kind),
                    "ghostty_selection_gesture_event_new",
                );
                event
            };
            Selector {
                gesture,
                press: event(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS),
                drag: event(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG),
                release: event(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE),
                tick: event(GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK),
                extending: false,
                last: None,
                tick_at: None,
                last_row: None,
                carried: Default::default(),
                along: Default::default(),
                entered_by: Default::default(),
            }
        }
    }

    pub(super) unsafe fn free(&mut self, term: GhosttyTerminal) {
        unsafe {
            ghostty_selection_gesture_event_free(self.tick);
            ghostty_selection_gesture_event_free(self.release);
            ghostty_selection_gesture_event_free(self.drag);
            ghostty_selection_gesture_event_free(self.press);
            ghostty_selection_gesture_free(self.gesture, term);
        }
    }
}

impl Vt {
    pub fn select(&mut self, event: &SelectEvent, now: Instant) {
        let Some((col, row)) = self.cell_at(event.x, event.y) else {
            return;
        };
        match event.action {
            SelectAction::Press if event.extend && self.has_selection() => {
                self.selector.extending = true;
                self.move_selection_end(col, row);
            }
            SelectAction::Drag if self.selector.extending => self.move_selection_end(col, row),
            SelectAction::Press => {
                self.selector.extending = false;
                self.selector.last = None;
                self.selector.tick_at = None;
                let behavior = match event.clicks {
                    0 | 1 => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_CELL,
                    2 => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_WORD,
                    _ => GHOSTTY_SELECTION_GESTURE_BEHAVIOR_LINE,
                };
                let behaviors = GhosttySelectionGestureBehaviors {
                    single_click: behavior,
                    double_click: behavior,
                    triple_click: behavior,
                };
                let e = self.selector.press;
                let selected = unsafe {
                    self.set_ref(e, col, row);
                    self.set_position(e, event);
                    ghostty_selection_gesture_event_set(
                        e,
                        GHOSTTY_SELECTION_GESTURE_EVENT_OPT_BEHAVIORS,
                        (&raw const behaviors).cast(),
                    );
                    self.apply(e)
                };
                if !selected {
                    self.clear_selection();
                }
            }
            SelectAction::Drag => {
                let e = self.selector.drag;
                unsafe {
                    self.set_ref(e, col, row);
                    self.set_position(e, event);
                    self.set_geometry(e);
                    self.apply(e);
                }
                self.selector.last = Some(*event);
                self.follow_autoscroll(now);
            }
            SelectAction::Release => {
                self.selector.extending = false;
                self.selector.last = None;
                self.selector.tick_at = None;
                let e = self.selector.release;
                unsafe {
                    self.set_ref(e, col, row);
                    self.apply(e);
                }
            }
        }
    }

    /// Gets the selection ready for [`Vt::move_ends`], the first of its ends being its start.
    pub fn grab_ends(&mut self) {
        self.selector.extending = false;
        self.selector.last = None;
        self.selector.tick_at = None;
        self.selector.carried = Default::default();
        self.selector.along = Default::default();
        self.selector.entered_by = Default::default();
        let Some(selection) = self.selection() else {
            return;
        };
        let mut ordered = GhosttySelection::default();
        let result = unsafe {
            ghostty_terminal_selection_ordered(
                self.term,
                &selection,
                GHOSTTY_SELECTION_ORDER_FORWARD,
                &mut ordered,
            )
        };
        if result == GHOSTTY_SUCCESS {
            self.install_selection(&ordered);
        }
    }

    /// Moves each end of the selection by pixels, from where it is now. Neither turns into the other
    /// as they cross. What goes past an edge is forgotten, so an end turns back at once.
    pub fn move_ends(&mut self, by: [(f32, f32); 2]) {
        self.drop_lost_selection();
        for (which, by) in by.into_iter().enumerate() {
            if by != (0.0, 0.0) {
                self.move_end(which, by);
            }
        }
    }

    fn move_end(&mut self, which: usize, by: (f32, f32)) {
        let size = self.effects().size;
        let (cell, line) = (size.cell_width as f32, size.cell_height as f32);
        let Some(selection) = self.selection().filter(|_| cell > 0.0 && line > 0.0) else {
            return;
        };
        let Some(at) = self.pos_of(&[selection.start, selection.end][which]) else {
            return;
        };
        let bar = self.scrollbar();
        let (top, rows) = (bar.offset as usize, usize::from(size.rows.max(1)));
        let seen = (top..top + rows).contains(&at.row);
        let along = &mut self.selector.along[which];
        *along = if by.1 == 0.0 { *along + by.0 } else { 0.0 };
        let entered_by = &mut self.selector.entered_by[which];
        let carried = &mut self.selector.carried[which];
        carried.0 += by.0;
        carried.1 += by.1;
        // What's left of an earlier move up or down doesn't count toward the next.
        if along.abs() >= line / 2.0 {
            (carried.1, *entered_by) = (0.0, 0.0);
        }
        if !seen {
            // The view goes to an end that's out of sight, so a thumb at rest mustn't move it.
            carried.0 = 0.0;
            if carried.1.abs() < line {
                return;
            }
        }
        // A thumb often stops just past a line's edge, where the least drift back would cross it.
        let returns = carried.1 * *entered_by > 0.0 && carried.1.abs() < (0.5 + RETURN) * line;
        let row = if returns {
            at.row
        } else {
            step(&mut carried.1, line, at.row, bar.total as usize)
        };
        if row != at.row {
            *entered_by = if row < at.row { 1.0 } else { -1.0 };
        }
        if 0.5 - carried.1 / line * *entered_by >= RETURN {
            *entered_by = 0.0;
        }
        let to = Pos::new(
            row,
            step(
                &mut carried.0,
                cell,
                at.col,
                usize::from(size.columns.max(1)),
            ),
        );
        if to == at {
            return;
        }
        if to.row < top {
            self.scroll(Scroll::Row(to.row));
        } else if to.row >= top + rows {
            self.scroll(Scroll::Row(to.row + 1 - rows));
        }
        let mut moved = GhosttyGridRef::default();
        let found = unsafe { ghostty_terminal_grid_ref(self.term, screen_point(to), &mut moved) };
        let Some(mut selection) = self.selection().filter(|_| found == GHOSTTY_SUCCESS) else {
            return;
        };
        if which == 0 {
            selection.start = moved;
        } else {
            selection.end = moved;
        }
        self.install_selection(&selection);
    }

    fn pos_of(&self, r: &GhosttyGridRef) -> Option<Pos> {
        let mut at = GhosttyPointCoordinate::default();
        let result = unsafe {
            ghostty_terminal_point_from_grid_ref(self.term, r, GHOSTTY_POINT_TAG_SCREEN, &mut at)
        };
        (result == GHOSTTY_SUCCESS).then(|| Pos::new(at.y as usize, usize::from(at.x)))
    }

    /// Clears the selection once none of its text is left.
    pub(super) fn drop_lost_selection(&mut self) {
        if self
            .selector
            .last_row
            .as_ref()
            .is_some_and(LastRow::is_gone)
        {
            self.clear_selection();
        }
    }

    fn install_selection(&mut self, selection: &GhosttySelection) {
        unsafe {
            set(
                self.term,
                GHOSTTY_TERMINAL_OPT_SELECTION,
                ptr::from_ref(selection).cast(),
            )
        };
        self.selector.last_row = self.last_row(selection);
    }

    fn last_row(&self, selection: &GhosttySelection) -> Option<LastRow> {
        let ends = [&selection.start, &selection.end].map(|end| self.pos_of(end));
        let row = ends[0]?.row.max(ends[1]?.row);
        let mark = |col| Tracked::new(self.term, Pos::new(row, col));
        Some(LastRow([mark(0)?, mark(1)?]))
    }

    pub fn autoscroll_deadline(&self) -> Option<Instant> {
        self.selector.tick_at
    }

    pub fn autoscroll(&mut self, now: Instant) -> bool {
        let (Some(due), Some(last)) = (self.selector.tick_at, self.selector.last) else {
            return false;
        };
        if now < due {
            return false;
        }
        let Some((col, row)) = self.cell_at(last.x, last.y) else {
            self.selector.tick_at = None;
            return false;
        };
        let e = self.selector.tick;
        let coordinate = GhosttyPointCoordinate {
            x: col,
            y: u32::from(row),
        };
        let ticked = unsafe {
            ghostty_selection_gesture_event_set(
                e,
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT,
                (&raw const coordinate).cast(),
            );
            self.set_position(e, &last);
            self.set_geometry(e);
            self.apply(e)
        };
        if ticked {
            self.selector.tick_at = None;
            self.follow_autoscroll(now);
        } else {
            self.selector.tick_at = None;
        }
        ticked
    }

    pub fn has_selection(&self) -> bool {
        self.selection().is_some()
    }

    pub fn select_all(&mut self) {
        let mut selection = GhosttySelection::default();
        let result = unsafe { ghostty_terminal_select_all(self.term, &mut selection) };
        if result == GHOSTTY_SUCCESS {
            self.install_selection(&selection);
        }
    }

    pub fn clear_selection(&mut self) {
        self.selector.last_row = None;
        unsafe { set(self.term, GHOSTTY_TERMINAL_OPT_SELECTION, ptr::null()) };
    }

    pub fn selection_text(&self) -> Option<String> {
        let selection = self.selection()?;
        let yes = true;
        unsafe {
            let mut formatter: GhosttyFormatter = ptr::null_mut();
            ok(
                ghostty_formatter_terminal_new(ptr::null(), &mut formatter, self.term),
                "ghostty_formatter_terminal_new",
            );
            ok(
                ghostty_formatter_set(
                    formatter,
                    GHOSTTY_FORMATTER_OPT_SELECTION,
                    (&raw const selection).cast(),
                ),
                "FORMATTER_OPT_SELECTION",
            );
            ok(
                ghostty_formatter_set(
                    formatter,
                    GHOSTTY_FORMATTER_OPT_UNWRAP,
                    (&raw const yes).cast(),
                ),
                "FORMATTER_OPT_UNWRAP",
            );
            ok(
                ghostty_formatter_set(
                    formatter,
                    GHOSTTY_FORMATTER_OPT_TRIM,
                    (&raw const yes).cast(),
                ),
                "FORMATTER_OPT_TRIM",
            );
            let (mut out, mut len) = (ptr::null_mut::<u8>(), 0usize);
            let result = ghostty_formatter_format_alloc(formatter, ptr::null(), &mut out, &mut len);
            ghostty_formatter_free(formatter);
            ok(result, "ghostty_formatter_format_alloc");
            let text = if out.is_null() || len == 0 {
                String::new()
            } else {
                String::from_utf8_lossy(std::slice::from_raw_parts(out, len)).into_owned()
            };
            ghostty_free(ptr::null(), out, len);
            (!text.is_empty()).then_some(text)
        }
    }

    fn selection(&self) -> Option<GhosttySelection> {
        let mut selection = GhosttySelection::default();
        let result = unsafe {
            ghostty_terminal_get(
                self.term,
                GHOSTTY_TERMINAL_DATA_SELECTION,
                (&raw mut selection).cast(),
            )
        };
        match result {
            GHOSTTY_SUCCESS => Some(selection),
            GHOSTTY_NO_VALUE => None,
            other => panic!("TERMINAL_DATA_SELECTION returned {other}"),
        }
    }

    pub(super) fn moving_end(&self) -> Option<SelectionEnd> {
        self.selector.last?;
        let mut span = self.selection()?;
        let anchored = unsafe {
            ghostty_selection_gesture_get(
                self.selector.gesture,
                self.term,
                GHOSTTY_SELECTION_GESTURE_DATA_ANCHOR,
                (&raw mut span.start).cast(),
            )
        };
        if anchored != GHOSTTY_SUCCESS {
            return None;
        }
        let same = |a: GhosttyGridRef, b: GhosttyGridRef| (a.node, a.x, a.y) == (b.node, b.x, b.y);
        if same(span.start, span.end) {
            return None;
        }
        let mut order = GHOSTTY_SELECTION_ORDER_FORWARD;
        unsafe {
            ok(
                ghostty_terminal_selection_order(self.term, &span, &mut order),
                "ghostty_terminal_selection_order",
            );
        }
        Some(if order == GHOSTTY_SELECTION_ORDER_FORWARD {
            SelectionEnd::Last
        } else {
            SelectionEnd::First
        })
    }

    pub(super) fn cell_at(&self, x: f32, y: f32) -> Option<(u16, u16)> {
        let size = self.effects().size;
        if size.cell_width == 0 || size.cell_height == 0 {
            return None;
        }
        let along = |px: f32, cell: u32, cells: u16| {
            let n = (px.max(0.0) / cell as f32).floor() as u32;
            n.min(u32::from(cells.max(1)) - 1) as u16
        };
        Some((
            along(x, size.cell_width, size.columns),
            along(y, size.cell_height, size.rows),
        ))
    }

    pub(super) fn grid_ref(&self, col: u16, row: u16) -> Option<GhosttyGridRef> {
        let point = GhosttyPoint {
            tag: GHOSTTY_POINT_TAG_VIEWPORT,
            value: GhosttyPointValue {
                coordinate: GhosttyPointCoordinate {
                    x: col,
                    y: u32::from(row),
                },
            },
        };
        let mut out = GhosttyGridRef::default();
        (unsafe { ghostty_terminal_grid_ref(self.term, point, &mut out) } == GHOSTTY_SUCCESS)
            .then_some(out)
    }

    fn move_selection_end(&mut self, col: u16, row: u16) {
        let (Some(mut selection), Some(end)) = (self.selection(), self.grid_ref(col, row)) else {
            return;
        };
        selection.end = end;
        self.install_selection(&selection);
    }

    unsafe fn apply(&mut self, e: GhosttySelectionGestureEvent) -> bool {
        let mut selection = GhosttySelection::default();
        let result = unsafe {
            ghostty_selection_gesture_event(self.selector.gesture, self.term, e, &mut selection)
        };
        let selects = result == GHOSTTY_SUCCESS;
        if selects {
            self.install_selection(&selection);
        }
        selects
    }

    unsafe fn set_ref(&self, e: GhosttySelectionGestureEvent, col: u16, row: u16) {
        let r = self.grid_ref(col, row);
        let value = r.as_ref().map_or(ptr::null(), |r| ptr::from_ref(r).cast());
        unsafe {
            ghostty_selection_gesture_event_set(e, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF, value)
        };
    }

    unsafe fn set_position(&self, e: GhosttySelectionGestureEvent, event: &SelectEvent) {
        let position = GhosttySurfacePosition {
            x: f64::from(event.x),
            y: f64::from(event.y),
        };
        let rectangle = event.rectangle;
        unsafe {
            ghostty_selection_gesture_event_set(
                e,
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION,
                (&raw const position).cast(),
            );
            if e != self.selector.press {
                ghostty_selection_gesture_event_set(
                    e,
                    GHOSTTY_SELECTION_GESTURE_EVENT_OPT_RECTANGLE,
                    (&raw const rectangle).cast(),
                );
            }
        }
    }

    unsafe fn set_geometry(&self, e: GhosttySelectionGestureEvent) {
        let size = self.effects().size;
        let geometry = GhosttySelectionGestureGeometry {
            columns: u32::from(size.columns.max(1)),
            cell_width: size.cell_width.max(1),
            padding_left: 0,
            screen_height: (u32::from(size.rows.max(1)) * size.cell_height).max(1),
        };
        unsafe {
            ghostty_selection_gesture_event_set(
                e,
                GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY,
                (&raw const geometry).cast(),
            )
        };
    }

    fn follow_autoscroll(&mut self, now: Instant) {
        let mut direction = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE;
        let result = unsafe {
            ghostty_selection_gesture_get(
                self.selector.gesture,
                self.term,
                GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL,
                (&raw mut direction).cast(),
            )
        };
        let scrolling =
            result == GHOSTTY_SUCCESS && direction != GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE;
        self.selector.tick_at = match (scrolling, self.selector.tick_at) {
            (false, _) => None,
            (true, Some(due)) => Some(due),
            (true, None) => Some(now + AUTOSCROLL_EVERY),
        };
    }
}

/// How far along `count` cells an end at `at` gets with what it has `carried` from its middle, less
/// the whole cells it goes.
fn step(carried: &mut f32, cell: f32, at: usize, count: usize) -> usize {
    let last = count.max(1) as i64 - 1;
    let cells = (*carried / cell).round();
    let to = at as i64 + cells as i64;
    *carried -= cells * cell;
    if to <= 0 {
        *carried = if to < 0 { 0.0 } else { carried.max(0.0) };
    }
    if to >= last {
        *carried = if to > last { 0.0 } else { carried.min(0.0) };
    }
    to.clamp(0, last) as usize
}
