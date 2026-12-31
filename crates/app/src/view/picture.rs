use rune::{Color, Cursor, Drag, El, col, el, text};
use rune_kit::Canvas;

use crate::State;
use crate::state::pictures::Shown;

pub const KEY: &str = "picture";
pub const IMAGE: &str = "picture-image";

const MARGIN: f32 = 24.0;
const LARGEST: f32 = 8.0;

pub fn view(s: &State) -> Option<El> {
    let mobile = s.mobile().is_some();
    let margin = if mobile { 0.0 } else { MARGIN };
    let pane = match s.picture()? {
        Shown::Picture { image, size } => {
            let (w, h) = s.view_size();
            let size = size.map(|side| side as f32);
            let fit = fit(size, [w, h].map(|side| side - 2.0 * margin));
            s.viewer.fit.set(fit);
            let image = el().key(IMAGE).pixels(image.pixels());
            let canvas = Canvas::new(|s: &mut State| &mut s.viewer.zoom, size, image)
                .key(KEY)
                .label("Picture")
                .padding(margin)
                .min_scale(fit)
                .max_scale(LARGEST)
                .build(&s.viewer.zoom, [w, h]);
            let canvas = match mobile {
                true => canvas.on_magnify(|s: &mut State, e, tx| {
                    s.picture_pinched(e, tx);
                    true
                }),
                false => canvas,
            };
            if s.viewer.dragging() {
                canvas.cursor(Cursor::Grabbing)
            } else {
                canvas
            }
        }
        Shown::Failed(why) => note(s, format!("Can't open the picture: {why}")),
        Shown::Loading { slow: true } => note(s, "Loading the picture…".into()),
        Shown::Loading { slow: false } => empty(),
    };
    let pane = pane
        .no_focus_ring()
        .on_drag(|s: &mut State, d: &mut Drag, tx| s.picture_dragged(d, tx));
    let pane = match mobile {
        true => pane.touch_drags_at_once(),
        false => pane,
    };
    Some(
        col()
            .key("picture-over")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.85))
            .on_secondary_press(|s: &mut State, _, tx| s.picture_secondary_pressed(tx))
            // The canvas turns down two fingers' first event, which moves nothing.
            .on_wheel(|s: &mut State, e, tx| {
                if e.touch {
                    s.viewer.zoom.pan_by([e.dx, e.dy], tx);
                }
                e.touch
            })
            .child(pane),
    )
}

/// The scale a picture opens at: all of it in `room`, never larger than its own pixels.
fn fit(size: [f32; 2], room: [f32; 2]) -> f32 {
    let room = room.map(|side| side.max(1.0));
    (room[0] / size[0]).min(room[1] / size[1]).min(1.0)
}

fn empty() -> El {
    el().key(KEY)
        .label("Picture")
        .w_full()
        .grow(1.0)
        .focusable(true)
}

fn note(s: &State, words: String) -> El {
    empty().center().child(
        text(words)
            .key("picture-note")
            .font(s.ui_font(13.0, 400.0))
            .color(Color::WHITE.alpha(0.7)),
    )
}
