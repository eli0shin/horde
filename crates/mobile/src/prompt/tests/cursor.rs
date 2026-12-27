use super::app::App;
use super::*;

/// Where `pane` draws the cell at `col` and `row`.
fn cell(phone: &App, pane: &str, col: u16, row: u16) -> [f32; 4] {
    let within = format!("pane-{pane}/");
    let elements = phone.horde.rt.elements();
    let screen = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains(&within))
        .unwrap_or_else(|| panic!("no terminal in {pane}"));
    let (w, h) = phone
        .horde
        .rt
        .state
        .face(phone.horde.rt.env.scale)
        .cell_pt();
    let [x, y, ..] = screen.rect;
    [x + f32::from(col) * w, y + f32::from(row) * h, w, h]
}

#[track_caller]
fn is_told(phone: &App, pane: &str, col: u16, row: u16) {
    let told = caret(&phone.horde.rt).expect("the keyboard is told where the cursor is");
    let cell = cell(phone, pane, col, row);
    let near = told.iter().zip(cell).all(|(a, b)| (a - b).abs() < 0.51);
    assert!(near, "told {told:?}, drawn at {cell:?}");
}

fn drawing(lag: usize) -> App {
    let mut phone = App::new(lag);
    phone.draws = true;
    phone.pi_has("hi", "");
    phone
}

#[test]
fn the_keyboard_is_told_where_the_cursor_is_as_it_moves() {
    let mut phone = drawing(2);
    is_told(&phone, "pn-1", 2, 3);
    phone.types(" yo");
    phone.wait();
    is_told(&phone, "pn-1", 5, 3);
    phone.pi_has("h", "i yo");
    is_told(&phone, "pn-1", 1, 3);
}

#[test]
fn the_cursor_is_where_a_letter_pi_hasnt_drawn_yet_leaves_it() {
    let mut phone = drawing(2);
    phone.lag = 60;
    phone.types("s");
    is_told(&phone, "pn-1", 3, 3);
}

#[test]
fn the_keyboard_is_told_where_the_cursor_is_at_every_zoom() {
    let mut phone = drawing(2);
    for steps in [3, -5] {
        phone.horde.rt.state.zoom_by(steps);
        phone.wait();
        phone.pi_has("hi", "");
        is_told(&phone, "pn-1", 2, 3);
    }
}

#[test]
fn switching_sessions_tells_the_keyboard_the_cursor_of_the_one_in_use() {
    let mut phone = drawing(2);
    phone.horde.fake.output(SHELL, b"\x1b[5;8H");
    phone.wait();
    is_told(&phone, "pn-1", 2, 3);
    phone.focus(SHELL);
    phone.wait();
    is_told(&phone, "pn-2", 7, 4);
    phone.focus(OTHER);
    phone.wait();
    is_told(&phone, "pn-3", 0, 0);
    phone.horde.fake.output(OTHER, b"\x1b[7;12H");
    phone.wait();
    is_told(&phone, "pn-3", 11, 6);
    phone.focus(PI);
    phone.wait();
    is_told(&phone, "pn-1", 2, 3);
}

#[test]
fn the_keyboard_still_knows_where_the_cursor_is_after_ctrl_g() {
    let mut phone = drawing(2);
    phone.ctrl('g');
    let mode = phone.horde.rt.state.model.mode();
    assert!(matches!(mode, model::Mode::Prefix { .. }), "{mode:?}");
    is_told(&phone, "pn-1", 2, 3);
}
