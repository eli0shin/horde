use std::collections::BTreeMap;

use model::{Action, AppCommand, PopupAction};
use rune::{Drag, Image, Phase, Tx};
use rune_kit::ZoomPan;

use super::State;
use super::send::SHOW_AFTER;

/// How far a press moves before it drags the picture.
const DRAG: f32 = 3.0;

/// A double-click on a picture in Pi ends on the overlay the first click opened.
const DOUBLE_CLICK: f64 = 0.5;

const STEP: f32 = std::f32::consts::SQRT_2;

#[derive(Default)]
pub struct Viewer {
    pub zoom: ZoomPan,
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
    }

    pub fn picture_dragged(&mut self, d: &Drag, tx: &mut Tx) {
        match d.phase {
            Phase::Down => {
                tx.focus(crate::view::picture::KEY, false);
                self.viewer.drag = Some(Dragged::default());
            }
            Phase::Move => {
                let Some(drag) = &mut self.viewer.drag else {
                    return;
                };
                if !drag.moved && d.dx.hypot(d.dy) < DRAG {
                    return;
                }
                let by = [d.dx - drag.by.0, d.dy - drag.by.1];
                *drag = Dragged {
                    by: (d.dx, d.dy),
                    moved: true,
                };
                self.viewer.zoom.pan_by(by, tx);
            }
            Phase::Up => {
                let drag = self.viewer.drag.take();
                let clicked = drag.is_some_and(|d| !d.moved) && !d.cancelled();
                let opened = self.now < self.viewer.opened + DOUBLE_CLICK;
                if clicked && !opened && !self.on_picture(d.x, d.y) {
                    self.act(Action::Popup(PopupAction::Close), tx);
                }
            }
        }
    }

    fn on_picture(&self, x: f32, y: f32) -> bool {
        if !matches!(self.picture(), Some(Shown::Picture { .. })) {
            return false;
        }
        let [left, top, w, h] = self.viewer.zoom.content_rect();
        (left..=left + w).contains(&x) && (top..=top + h).contains(&y)
    }
}
