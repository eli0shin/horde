use rune::{Cx, El, col, el};

use crate::State;
use crate::mobile::{Mobile, Side, Strip};

pub fn view(s: &State, shell: impl FnOnce(&State, &mut Cx<State>) -> El, cx: &mut Cx<State>) -> El {
    let [top, right, bottom, left] = room(s, cx);
    let keyboard = keyboard_inset(s, cx);
    let mobile = s.mobile().filter(|_| bar_shown(s));
    let column = mobile
        .zip(strip(s))
        .and_then(|(mobile, strip)| key_column(s, mobile, strip, cx.keyboard_inset()));
    let apart = bar_apart(s, cx);
    let bar = mobile
        .filter(|_| column.is_none())
        .map(|mobile| keybar(s, mobile, keyboard > 0.0))
        .map(|bar| {
            let tray = col()
                .key("keybar-tray")
                .w_full()
                .fill(tray())
                .pb(if keyboard > 0.0 { 0.0 } else { bottom })
                .child(bar);
            match apart {
                Some(under) => tray.pin(Some(0.0), None, Some(0.0), Some(under)),
                None => tray,
            }
        });
    // Takes a finger that nothing over it takes.
    let behind =
        swipes(s, el().key("mobile-behind")).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    col()
        .key("mobile-root")
        .w_full()
        .h_full()
        .fill(s.chrome.chrome)
        .pt(top)
        .pl(left)
        .pr(right)
        .pb(match (keyboard > 0.0, &bar) {
            (true, _) => keyboard.max(bottom),
            (false, Some(_)) => 0.0,
            (false, None) => under(s, cx),
        })
        .child(behind)
        .child(
            el().key("mobile-content")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(shell(s, cx)),
        )
        .children(bar)
        .children(column)
}

/// Rune gives `el` a sideways finger before anything inside it, so never put this around what
/// scrolls or drags sideways, nor around a terminal, whose scroll may start at a slant.
pub fn swipes(s: &State, el: El) -> El {
    // A selection's handle is cut off at the terminal's edge, and a finger meant for it can land
    // just outside.
    let free = |mobile: &Mobile| {
        mobile.selection.is_none()
            && !s.chat_selecting()
            && s.sidebar.shown().is_none()
            && s.model.pictures().is_none()
    };
    if !s.mobile().is_some_and(free) {
        return el;
    }
    let (anywhere, _) = s.view_size();
    el.on_edge_drag(rune::SwipeEdge::Left, anywhere, |s: &mut State, d, tx| {
        s.mobile_swiped_right(d, tx);
    })
}

fn strip(s: &State) -> Option<Strip> {
    s.mobile().and_then(|mobile| mobile.strip)
}

/// How far from the shell's right edge the clock or a rounded corner reaches into the top bar's row.
pub fn beside_top_bar(s: &State) -> f32 {
    strip(s).map_or(0.0, |strip| strip.beside_top_bar(s.zoom()))
}

/// What the shell leaves free at the window's edges, `[top, right, bottom, left]`.
pub fn room(s: &State, cx: &Cx<State>) -> [f32; 4] {
    strip(s).map_or_else(
        || safe_area(s, cx),
        |strip| strip.room(cx.safe_area(), s.zoom()),
    )
}

/// What's left free under the shell with nothing else there.
pub fn under(s: &State, cx: &Cx<State>) -> f32 {
    let beside = matches!(strip(s), Some(Strip::Side { .. }));
    if keyboard_inset(s, cx) > 0.0 || (bar_shown(s) && !beside) {
        return 0.0;
    }
    strip(s).map_or(0.0, |strip| strip.under(s.zoom()))
}

/// Rune gives the window's points, whatever the zoom.
pub fn safe_area(s: &State, cx: &Cx<State>) -> [f32; 4] {
    cx.safe_area().map(|v| v / s.zoom())
}

fn keyboard_inset(s: &State, cx: &Cx<State>) -> f32 {
    cx.keyboard_inset() / s.zoom()
}

/// How far from the bottom the key bar stands with the terminal ending above it, not on it.
fn bar_apart(s: &State, cx: &Cx<State>) -> Option<f32> {
    let under = s.mobile()?.bar_at? / s.zoom();
    let fits = under + KEYBAR <= keyboard_inset(s, cx);
    (fits && !matches!(strip(s), Some(Strip::Side { .. }))).then_some(under)
}

pub(crate) fn bar_shown(s: &State) -> bool {
    let typed_into = || s.keyboard_surface().is_some() || s.chat_away().is_some();
    s.mobile().is_some_and(|mobile| !mobile.hardware_keyboard) && typed_into()
}

pub fn toast_insets(s: &State, cx: &Cx<State>) -> [f32; 3] {
    let header = if crate::shows_shell(s) {
        crate::view::shell::top_bar(s, cx).height
    } else {
        0.0
    };
    if s.mobile().is_none() {
        return [header, 0.0, 0.0];
    }
    let [top, right, _, _] = room(s, cx);
    [top + header, right, below(s, cx)]
}

pub fn below(s: &State, cx: &Cx<State>) -> f32 {
    let [_, _, bottom, _] = safe_area(s, cx);
    let under =
        bar_shown(s) && !matches!(strip(s), Some(Strip::Side { .. })) && bar_apart(s, cx).is_none();
    let bar = if under { KEYBAR } else { 0.0 };
    bottom.max(keyboard_inset(s, cx)) + bar
}

pub fn which_key_lift(s: &State, cx: &Cx<State>) -> (f32, f32, f32) {
    if s.mobile().is_none() {
        return (0.0, 0.0, 0.0);
    }
    let [top, _, _, _] = safe_area(s, cx);
    let [_, right, bottom] = toast_insets(s, cx);
    (top, right, bottom)
}

/// What a popup leaves uncovered so the key bar still takes taps, `[right, bottom, left]`.
pub fn keys_clear(s: &State, cx: &Cx<State>) -> [f32; 3] {
    if !bar_shown(s) {
        return [0.0; 3];
    }
    let [_, right, _, left] = room(s, cx);
    match strip(s) {
        Some(Strip::Side { side, .. }) => match side {
            Side::Right => [right, 0.0, 0.0],
            Side::Left => [0.0, 0.0, left],
        },
        _ => [0.0, below(s, cx), 0.0],
    }
}

pub const KEYBAR: f32 = 44.0;

fn tray() -> rune::Color {
    crate::view::sidebar::hex("#262628")
}
fn key_fill() -> rune::Color {
    crate::view::sidebar::hex("#505052")
}
fn blue() -> rune::Color {
    crate::view::sidebar::hex("#0A84FF")
}

struct Keys {
    /// The first is the bottom bar's leftmost and the column's bottom one.
    keys: Vec<El>,
    toggle: El,
}

/// `size` scales what's on the keys.
fn keys(
    s: &State,
    mobile: &Mobile,
    keyboard_shown: bool,
    size: f32,
    cap: impl Fn(El) -> El,
) -> Keys {
    use rune::{Key, text};

    use super::{Hold, Modifier};
    use crate::view::icons;
    let key = |k: &str, label: &str, hold: Hold| {
        let (fill, border) = match hold {
            Hold::Off => (key_fill(), key_fill()),
            Hold::Once(_) => (blue().alpha(0.35), blue()),
            Hold::Latched => (blue(), blue()),
        };
        cap(el().key(k.to_owned()))
            .center()
            .fill(fill)
            .border(1.5 * size, border)
            .label(label.to_owned())
    };
    let word = |k: &str, label: &str, hold: Hold| {
        key(k, label, hold).child(
            text(label.to_owned())
                .font(s.ui_font(14.0 * size, 500.0))
                .color(rune::Color::WHITE),
        )
    };
    let named = |k: &str, label: &str, which: Key| {
        word(k, label, Hold::Off).on_press(move |s: &mut State| s.mobile_key_bar_key(which.clone()))
    };
    let [ctrl, opt, cmd, prefix, shift] = Modifier::ALL.map(|m| {
        word(m.key(), m.label(), mobile.keybar.hold(m))
            .on_press_tx(move |s: &mut State, tx| s.mobile_tap_modifier(m, tx.clock()))
    });
    let icon = |k: &str, label: &str, glyph: &'static rune::Icon| {
        key(k, label, Hold::Off).child(crate::view::sidebar::glyph(
            glyph,
            20.0 * size,
            rune::Color::WHITE,
        ))
    };
    let up = mobile.keyboard && s.chat_writing_to().is_none() || keyboard_shown;
    let toggle = if up {
        icon("keybar-keyboard", "hide keyboard", &icons::CHEVRON_DOWN)
    } else {
        icon("keybar-keyboard", "show keyboard", &icons::KEYBOARD)
    };
    let mut keys = vec![
        named("keybar-esc", "esc", Key::Escape),
        ctrl,
        opt,
        cmd,
        prefix,
        named("keybar-tab", "tab", Key::Tab),
        shift,
        named("keybar-end", "end", Key::End),
        named("keybar-left", "←", Key::Left),
        named("keybar-up", "↑", Key::Up),
        named("keybar-down", "↓", Key::Down),
        named("keybar-right", "→", Key::Right),
        icon("keybar-paste", "paste", &icons::PASTE)
            .on_press_tx(|s: &mut State, tx| s.mobile_paste(tx.focused())),
    ];
    if !matches!(s.model.mode(), model::Mode::Popup(_)) {
        keys.push(
            icon("keybar-share", "send a photo or file", &icons::SHARE)
                .on_press(|s: &mut State| s.mobile_share()),
        );
    }
    Keys {
        keys,
        toggle: toggle
            .on_press_tx(move |s: &mut State, tx| s.mobile_keyboard_button(!up, tx.focused())),
    }
}

pub fn keybar(s: &State, mobile: &Mobile, keyboard_shown: bool) -> El {
    use rune::row;
    let cap = |key: El| key.h(KEYBAR - 8.0).min_w(40.0).px(9.0).radius(6.0);
    let k = keys(s, mobile, keyboard_shown, 1.0, cap);
    row()
        .key("keybar")
        .w_full()
        .h(KEYBAR)
        .items_center()
        .fill(tray())
        .preserve_focus_on_press(true)
        .child(
            el().key("keybar-keys")
                .grow(1.0)
                .min_w(0.0)
                .h(KEYBAR)
                .scroll_x()
                .child(
                    row()
                        .h(KEYBAR)
                        .px(6.0)
                        .gap(6.0)
                        .items_center()
                        .children(k.keys),
                ),
        )
        .child(swipes(
            s,
            row()
                .key("keybar-fixed")
                .h(KEYBAR)
                .px(6.0)
                .items_center()
                .child(k.toggle),
        ))
}

const ABOVE_KEYBOARD: f32 = 4.0;

/// The same size on screen at every zoom, as the strip it stands in is.
fn key_column(s: &State, mobile: &Mobile, strip: Strip, keyboard: f32) -> Option<El> {
    use super::strip::{COLUMN, KEY, KEYS, gap};
    let Strip::Side {
        side,
        edge,
        top,
        clear,
        bottom,
        ..
    } = strip
    else {
        return None;
    };
    let bottom = if keyboard > 0.0 {
        bottom.max(keyboard + ABOVE_KEYBOARD)
    } else {
        bottom
    };
    let (_, vh) = s.window_points();
    let gap = gap(vh - top - bottom, KEYS);
    let height = (vh - bottom).max(KEY);
    let size = 1.0 / s.zoom();
    let cap = |key: El| key.size(COLUMN * size, KEY * size).radius(8.0 * size);
    let k = keys(s, mobile, keyboard > 0.0, size, cap);
    let (left, right) = match side {
        Side::Left => (Some(edge * size), None),
        Side::Right => (None, Some(edge * size)),
    };
    Some(swipes(
        s,
        col()
            .key("keybar")
            .pin(left, None, right, Some(bottom * size))
            .w(COLUMN * size)
            .h(height * size)
            .gap(gap * size)
            .justify_end()
            .preserve_focus_on_press(true)
            .on_layout_tx(|_: &mut State, _, tx| tx.scroll_to_bottom_instant("keybar-keys"))
            .child(
                col()
                    .key("keybar-keys")
                    .w_full()
                    .min_h(0.0)
                    .max_h((height - KEY - gap).max(0.0) * size)
                    .gap(gap * size)
                    .pt((top + clear) * size)
                    .scroll(rune::ScrollSpec::stick_bottom())
                    .children(k.keys.into_iter().rev()),
            )
            .child(k.toggle),
    ))
}

pub fn selection(s: &State, pane: &str, w: f32) -> Option<El> {
    use super::Edit;
    let mobile = s.mobile()?;
    if mobile.selection.as_deref() != Some(pane) {
        return None;
    }
    let ends = s.mobile_selection_ends(pane);
    let held = s.mobile_held(pane);
    let pane = pane.to_owned();
    let drag = move |s: &mut State, which, d: &rune::Drag, tx: &mut rune::Tx| {
        s.mobile_handle_drag(&pane, which, d, tx)
    };
    let edit = |s: &mut State, edit, tx: &mut rune::Tx| s.mobile_edit(edit, tx);
    Some(edit_layer(
        s,
        ends,
        held,
        w,
        drag,
        &[
            ("mobile-edit-copy", "Copy", Edit::Copy),
            ("mobile-edit-paste", "Paste", Edit::Paste),
            ("mobile-edit-all", "Select All", Edit::SelectAll),
            ("mobile-edit-more", "More…", Edit::More),
        ],
        edit,
    ))
}

/// The text at the end a finger is dragging, which iOS's magnifier follows.
pub const HELD_END: &str = "mobile-held-end";

pub fn edit_layer(
    s: &State,
    ends: Option<super::Ends>,
    held: Option<super::Handle>,
    w: f32,
    drag: impl Fn(&mut State, super::Handle, &rune::Drag, &mut rune::Tx) + Clone + 'static,
    items: &[(&str, &str, super::Edit)],
    edit: impl Fn(&mut State, super::Edit, &mut rune::Tx) + Clone + 'static,
) -> El {
    use rune::{row, text};

    use super::Handle;
    const KNOB: f32 = 10.0;
    const HIT: f32 = 36.0;
    let held = held.filter(|_| s.mobile().is_some_and(|mobile| mobile.finger));
    let handle = |which: Handle, (x, y): (f32, f32), h: f32| {
        let drag = drag.clone();
        let name = if which == Handle::Start {
            "start"
        } else {
            "end"
        };
        let knob = el().size(KNOB, KNOB).radius(KNOB / 2.0).fill(blue());
        let bar = el()
            .key(format!("mobile-handle-{name}-bar"))
            .size(2.0, h)
            .fill(blue())
            .children((held == Some(which)).then(|| el().key(HELD_END).w_full().h_full()));
        let (top, column) = match which {
            Handle::Start => (y - KNOB, rune::col().items_center().child(knob).child(bar)),
            Handle::End => (y, rune::col().items_center().child(bar).child(knob)),
        };
        el().key(format!("mobile-handle-{name}"))
            .absolute(x - HIT / 2.0, top)
            .size(HIT, h + KNOB)
            .center()
            .touch_drags_at_once()
            .on_drag(move |s: &mut State, d, tx| drag(s, which, d, tx))
            .child(column)
    };
    const ITEM_PAD: f32 = 14.0;
    const SEP: f32 = 1.0;
    const EDGE: f32 = 4.0;
    let font = s.ui_font(15.0, 400.0);
    let end_pad = rune::text::advance(" ", font);
    let words: f32 = items
        .iter()
        .map(|(_, label, _)| rune::text::advance(label, font).ceil())
        .sum();
    let bare = words + SEP * items.len().saturating_sub(1) as f32 + 2.0 * end_pad;
    let sides = 2.0 * items.len() as f32;
    let item_pad = ((w - 2.0 * EDGE - bare) / sides).clamp(0.0, ITEM_PAD);
    let menu_w = bare + sides * item_pad;
    let menu_fill = crate::view::sidebar::hex("#3A3A3C");
    let line = crate::view::sidebar::hex("#545458");
    let item = |key: &str, label: &str, which: super::Edit| {
        let edit = edit.clone();
        el().key(key.to_owned())
            .h(38.0)
            .px(item_pad)
            .center()
            .label(label.to_owned())
            .on_press_tx(move |s: &mut State, tx| edit(s, which, tx))
            .child(text(label.to_owned()).font(font).color(rune::Color::WHITE))
    };
    let sep = || el().size(SEP, 22.0).fill(line);
    let (menu_x, menu_y) = match ends {
        Some(e) => {
            let mid = (e.start.0 + e.end.0) / 2.0;
            let above = e.start.1 - KNOB - 46.0;
            let y = if above >= 0.0 {
                above
            } else {
                e.end.1 + e.height + KNOB + 8.0
            };
            (mid - menu_w / 2.0, y)
        }
        None => ((w - menu_w) / 2.0, 8.0),
    };
    let mut menu = row()
        .key("mobile-edit-menu")
        .absolute(
            menu_x.clamp(EDGE, (w - menu_w - EDGE).max(EDGE)),
            menu_y.max(EDGE),
        )
        .w(menu_w)
        .h(38.0)
        .justify_center()
        .items_center()
        .radius(9.0)
        .fill(menu_fill)
        .shadow(4.0, 16.0, rune::Color::BLACK.alpha(0.4))
        .on_press(|_: &mut State| {});
    for (i, (key, label, which)) in items.iter().enumerate() {
        if i > 0 {
            menu = menu.child(sep());
        }
        menu = menu.child(item(key, label, *which));
    }
    let mut layer = el()
        .key("mobile-selection")
        .w_full()
        .h_full()
        .absolute(0.0, 0.0);
    if let Some(e) = ends {
        layer = layer
            .child(handle(Handle::Start, e.start, e.height))
            .child(handle(Handle::End, e.end, e.height));
    }
    layer.child(menu)
}

pub fn sidebar_button(s: &State) -> El {
    use rune::col;
    let blue = s.chrome.working;
    let line = |w: f32| el().size(w, 2.0).radius(1.0).fill(blue);
    swipes(s, el().key("mobile-sidebar-button"))
        .min_w(44.0)
        .h_full()
        .center()
        .label("Agents sidebar")
        .on_press_tx(|s: &mut State, tx| {
            let shown = s.sidebar.shown().is_some();
            s.mobile_sidebar(!shown, tx);
        })
        .child(
            col()
                .gap(3.5)
                .child(line(16.0))
                .child(line(12.0))
                .child(line(8.0)),
        )
}

pub fn drawer_width(s: &State, w: f32) -> f32 {
    let (vw, _) = s.view_size();
    w.min((vw - 56.0).max(200.0))
}

pub const SWIPE: f32 = 40.0;

pub fn drawer(s: &State, w: f32, cx: &mut Cx<State>) -> El {
    use rune::row;
    let w = drawer_width(s, w);
    let close = |s: &mut State, tx: &mut rune::Tx| s.mobile_sidebar(false, tx);
    let under = -crate::view::chat::reach(s, cx);
    row()
        .key("mobile-drawer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(under))
        .child(
            // Rune hands a touch the sidebar doesn't take to whatever is behind it.
            el().key("mobile-drawer-behind")
                .absolute(0.0, 0.0)
                .w(w)
                .h_full()
                .on_background_press(|_: &mut State| {})
                .preserve_focus_on_press(true),
        )
        .child(crate::view::sidebar::view(s, w, cx))
        .child(
            el().key("mobile-drawer-beside")
                .grow(1.0)
                .h_full()
                .fill(rune::Color::BLACK.alpha(0.3))
                .on_press_tx(close)
                .touch_drags_at_once()
                .on_drag(move |s: &mut State, d, tx| {
                    let tap = d.dx.abs() < 8.0 && d.dy.abs() < 8.0;
                    if d.phase == rune::Phase::Up && !d.cancelled() && (tap || d.dx < -SWIPE) {
                        close(s, tx);
                    }
                }),
        )
}

pub fn sidebar_header(
    s: &State,
    bar: crate::view::top_bar::TopBar,
    machines: El,
    sorter: El,
) -> El {
    use rune::{icon, row};

    use crate::view::icons::{GEAR, GRID};
    let c = &s.chrome;
    let (vw, _) = s.view_size();
    let target = |b: El| b.min_w(44.0).h_full().justify_center().items_center();
    let button = |key: &str, glyph: &'static rune::Icon, label: &str| {
        target(el())
            .key(key.to_owned())
            .label(label.to_owned())
            .child(icon(glyph, 15.0).color(c.dim))
    };
    row()
        .key("brand")
        .w_full()
        .h(bar.height)
        .pl(6.0)
        .pr(2.0_f32.max(beside_top_bar(s) - (vw - drawer_width(s, s.sidebar.width))))
        .items_center()
        .child(target(machines))
        .child(target(sorter))
        .child(el().grow(1.0))
        .child(
            button("mobile-spaces-button", &GRID, "Spaces").on_press_tx(|s: &mut State, tx| {
                s.act(model::Action::Open(model::Popup::SpacePicker), tx)
            }),
        )
        .child(
            button("mobile-settings-button", &GEAR, "Settings")
                .on_press(|s: &mut State| s.mobile_request(super::Request::OpenSettings)),
        )
}

/// Clear of the clock, which the shell's own top may share a line with, and of rounded corners.
pub fn popup_top(s: &State, cx: &Cx<State>) -> f32 {
    safe_area(s, cx)[0].max(room(s, cx)[0])
}

pub fn window_place(s: &State, cx: &Cx<State>) -> Option<crate::view::overlay::Place> {
    use crate::view::overlay::Place;
    let mobile = s.mobile()?;
    let [_, _, bottom, _] = safe_area(s, cx);
    let [_, right, _, left] = room(s, cx);
    let top = popup_top(s, cx);
    let keyboard = keyboard_inset(s, cx);
    let (vw, vh) = s.view_size();
    Some(match mobile.device {
        super::Device::Pad => Place::Dialog {
            width: 560.0,
            height: Some(0.7),
        },
        super::Device::Phone => Place::Fill {
            x: left,
            y: top,
            width: (vw - left - right).max(200.0),
            height: (vh - top - bottom.max(keyboard)).max(120.0),
        },
    })
}

pub fn close_button(s: &State) -> El {
    use rune::text;
    el().key("popup-done")
        .min_w(44.0)
        .h(32.0)
        .px(8.0)
        .center()
        .label("Done")
        .on_press_tx(|s: &mut State, tx| s.act(model::Action::Popup(model::PopupAction::Close), tx))
        .child(
            text("Done")
                .font(s.ui_font(14.0, 600.0))
                .color(s.chrome.working),
        )
}
