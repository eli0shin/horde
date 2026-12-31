use std::cell::Cell;
use std::collections::BTreeMap;

use model::{Action, AppCommand, PopupAction};
use rune::{Drag, Image, MagnifyEvent, Phase, Tx};
use rune_kit::ZoomPan;

use super::State;
use super::send::SHOW_AFTER;
use crate::mobile::view::SWIPE;

/// How far a press moves before it drags the picture.
const DRAG: f32 = 3.0;

/// A double-click on a picture in Pi ends on the overlay the first click opened.
const DOUBLE_CLICK: f64 = 0.5;

const STEP: f32 = std::f32::consts::SQRT_2;

#[derive(Default)]
pub struct Viewer {
    pub zoom: ZoomPan,
    /// The scale at which all of it shows.
    pub fit: Cell<f32>,
    images: BTreeMap<String, Image>,
    shown: Option<(u64, u64)>,
    opened: f64,
    since: f64,
    settled: bool,
    slow: bool,
    drag: Option<Dragged>,
}

#[derive(Clone, Copy, Default)]
struct Dragged {
    by: (f32, f32),
    moved: bool,
}

pub enum Shown<'a> {
    Picture { image: &'a Image, size: [u32; 2] },
    Failed(String),
    Loading { slow: bool },
}

impl Viewer {
    pub fn dragging(&self) -> bool {
        self.drag.is_some_and(|d| d.moved)
    }

    fn zoomed(&self) -> bool {
        !self.zoom.fitted() && self.zoom.scale() > self.fit.get() * 1.01
    }
}

impl State {
    pub fn picture(&self) -> Option<Shown<'_>> {
        let pictures = self.model.pictures()?;
        let loading = Shown::Loading {
            slow: self.viewer.slow,
        };
        Some(match pictures.picture() {
            None => loading,
            Some(Err(why)) => Shown::Failed(why.to_owned()),
            Some(Ok(_)) => match self.viewer.images.get(pictures.shown()) {
                None => loading,
                Some(image) => match (image.size(), image.error()) {
                    (Some(size), _) => Shown::Picture { image, size },
                    (None, Some(why)) => Shown::Failed(why.to_string()),
                    (None, None) => loading,
                },
            },
        })
    }

    pub(super) fn show_picture(&mut self) {
        let Some(pictures) = self.model.pictures() else {
            if self.viewer.shown.is_some() {
                self.viewer = Viewer::default();
            }
            return;
        };
        let shown = pictures.view();
        if let Some(cache) = &self.images {
            let held = &mut self.viewer.images;
            let loaded: BTreeMap<_, _> = pictures.loaded().collect();
            held.retain(|path, _| loaded.contains_key(path.as_str()));
            for (path, bytes) in loaded {
                if !held.contains_key(path) {
                    held.insert(path.to_owned(), cache.load(bytes.clone()));
                }
            }
        }
        if self.synchronous
            && let Some(image) = self.viewer.images.get(pictures.shown())
        {
            let _ = image.wait();
        }
        if self.viewer.shown.is_none() {
            self.viewer.opened = self.now;
        }
        if self.viewer.shown.as_ref() != Some(&shown) {
            self.viewer.shown = Some(shown);
            self.viewer.zoom = ZoomPan::new();
            self.viewer.drag = None;
            self.viewer.since = self.now;
            self.viewer.settled = false;
            self.viewer.slow = false;
            self.redraw = true;
        }
        let settled = !matches!(self.picture(), Some(Shown::Loading { .. }));
        if settled != self.viewer.settled {
            self.viewer.settled = settled;
            self.redraw = true;
        }
        if !settled && !self.viewer.slow {
            let due = self.viewer.since + SHOW_AFTER;
            if self.now >= due {
                self.viewer.slow = true;
                self.redraw = true;
            } else {
                self.wake_at(due);
            }
        }
    }

    /// Whether the picture took a command that zooms the window otherwise.
    pub(super) fn zoom_picture(&mut self, command: AppCommand) -> bool {
        if self.model.pictures().is_none() {
            return false;
        }
        let zooms = matches!(
            command,
            AppCommand::ZoomIn | AppCommand::ZoomOut | AppCommand::ZoomReset
        );
        if zooms {
            self.ui.picture_zoom = Some(command);
            self.redraw = true;
        }
        zooms
    }

    pub(super) fn apply_picture_zoom(&mut self, tx: &mut Tx) {
        let command = self.ui.picture_zoom.take();
        if !matches!(self.picture(), Some(Shown::Picture { .. })) {
            return;
        }
        match command {
            Some(AppCommand::ZoomIn) => self.viewer.zoom.zoom_by(STEP, tx),
            Some(AppCommand::ZoomOut) => self.viewer.zoom.zoom_by(1.0 / STEP, tx),
            Some(_) => self.viewer.zoom.fit(tx),
            None => {}
        }
        // A view a hand left at the fitted scale would keep that scale on another screen.
        let viewer = &mut self.viewer;
        if !viewer.zoom.fitted() && viewer.zoom.scale() <= viewer.fit.get() {
            viewer.zoom.fit(tx);
        }
    }

    pub fn picture_dragged(&mut self, d: &Drag, tx: &mut Tx) {
        let finger = self.by_finger();
        match d.phase {
            Phase::Down => {
                tx.focus(crate::view::picture::KEY, false);
                self.viewer.drag = Some(Dragged::default());
            }
            Phase::Move => {
                let Some(drag) = self.viewer.drag else {
                    return;
                };
                if !drag.moved && d.dx.hypot(d.dy) < DRAG {
                    return;
                }
                self.viewer.drag = Some(Dragged {
                    by: (d.dx, d.dy),
                    moved: true,
                });
                if finger && !self.viewer.zoomed() {
                    self.swipe_pictures(d, tx);
                } else {
                    let by = [d.dx - drag.by.0, d.dy - drag.by.1];
                    self.viewer.zoom.pan_by(by, tx);
                }
            }
            Phase::Up => {
                let drag = self.viewer.drag.take();
                let clicked = drag.is_some_and(|d| !d.moved) && !d.cancelled() && !finger;
                let opened = self.now < self.viewer.opened + DOUBLE_CLICK;
                if clicked && !opened && !self.on_picture(d.x, d.y) {
                    self.close_picture(tx);
                }
            }
        }
    }

    /// One picture a swipe, as soon as it's a swipe.
    fn swipe_pictures(&mut self, d: &Drag, tx: &mut Tx) {
        if d.dx.abs() * self.zoom() < SWIPE || d.dx.abs() < 2.0 * d.dy.abs() {
            return;
        }
        self.viewer.drag = None;
        let to = match d.dx < 0.0 {
            true => PopupAction::Down,
            false => PopupAction::Up,
        };
        self.act(Action::Popup(to), tx);
    }

    /// Keeps what's between the fingers there.
    pub fn picture_pinched(&mut self, e: MagnifyEvent, tx: &mut Tx) {
        let scale = self.viewer.zoom.scale() * (1.0 + e.delta).max(0.01);
        self.viewer.zoom.zoom_at(scale, [e.x, e.y], tx);
    }

    /// Android and iOS turn a finger held still into a secondary press.
    pub fn picture_secondary_pressed(&mut self, tx: &mut Tx) {
        if !self.by_finger() {
            self.close_picture(tx);
        }
    }

    pub fn close_picture(&mut self, tx: &mut Tx) {
        if self.model.pictures().is_some() {
            self.act(Action::Popup(PopupAction::Close), tx);
        }
    }

    fn by_finger(&self) -> bool {
        self.mobile().is_some_and(|mobile| mobile.finger)
    }

    fn on_picture(&self, x: f32, y: f32) -> bool {
        if !matches!(self.picture(), Some(Shown::Picture { .. })) {
            return false;
        }
        let [left, top, w, h] = self.viewer.zoom.content_rect();
        (left..=left + w).contains(&x) && (top..=top + h).contains(&y)
    }
}
