use model::{Action, PopupAction};
use rune::{Color, Cursor, Drag, El, col, el, text};
use rune_kit::Canvas;

use crate::State;
use crate::state::pictures::Shown;

pub const KEY: &str = "picture";
pub const IMAGE: &str = "picture-image";

const MARGIN: f32 = 24.0;
const LARGEST: f32 = 8.0;

pub fn view(s: &State) -> Option<El> {
    let shown = match s.picture()? {
        Shown::Picture { image, size } => {
            let (w, h) = s.view_size();
            let size = size.map(|side| side as f32);
            let fit = fit(size, [w, h]);
            let image = el().key(IMAGE).pixels(image.pixels());
            let canvas = Canvas::new(|s: &mut State| &mut s.viewer.zoom, size, image)
                .key(KEY)
                .label("Picture")
                .padding(MARGIN)
                .min_scale(fit)
                .max_scale(LARGEST)
                .build(&s.viewer.zoom, [w, h]);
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
    let shown = shown
        .no_focus_ring()
        .on_drag(|s: &mut State, d: &mut Drag, tx| s.picture_dragged(d, tx));
    Some(
        col()
            .key("picture-over")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.85))
            .on_secondary_press(|s: &mut State, _, tx| s.act(Action::Popup(PopupAction::Close), tx))
            .child(shown),
    )
}

/// The scale a picture opens at: all of it in the window, never larger than its own pixels.
fn fit(size: [f32; 2], window: [f32; 2]) -> f32 {
    let room = window.map(|side| (side - 2.0 * MARGIN).max(1.0));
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
