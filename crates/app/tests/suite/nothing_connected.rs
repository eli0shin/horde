use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::link::{Fake, Offline};
use herdr_frontend::shared::{SIDEBAR_MIN, SIDEBAR_PX};
use herdr_frontend::state::Status;
use herdr_frontend::{State, app};
use rune::{ElementInfo, Env, Runtime, WheelEvent};

use crate::reconnecting::{POSES, element, frames, unconnected};

const MACHINE: &str = "elioshinskys-macbook-pro-14-inch-2026";
const REFUSED: &str = "ssh eli@elioshinskys-macbook-pro-14-inch-2026.tail-scale-network.ts.net:2222: \
                       the machine refused the app's key: add it to ~/.ssh/authorized_keys there";
const WINDOWS_AND_SIDEBARS: [((f32, f32), f32); 3] = [
    ((1200.0, 800.0), SIDEBAR_PX),
    ((700.0, 500.0), SIDEBAR_PX),
    ((480.0, 360.0), SIDEBAR_MIN),
];
const ZOOMS: [i32; 3] = [-3, 0, 4];
const LEAST: f32 = 16.0;
const CORNER: f32 = 62.0;

fn no_spaces() -> Fake {
    Fake::new(serde_json::json!({"spaces": []}), Vec::new())
}

fn screens() -> Vec<(String, (f32, f32), Runtime<State>)> {
    let mut screens = Vec::new();
    for steps in ZOOMS {
        for pose in &POSES {
            let mut rt = unconnected(pose, MACHINE);
            rt.update(|s, _| s.zoom_by(steps));
            frames(&mut rt);
            screens.push((format!("{} {steps}", pose.name), pose.size, rt));
        }
        for (size, sidebar) in WINDOWS_AND_SIDEBARS {
            let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
            rt.state.with_settings(Settings::fixture());
            rt.state.sidebar.width = sidebar;
            rt.state.connect(Box::new(Offline));
            rt.update(|s, _| s.zoom_by(steps));
            frames(&mut rt);
            screens.push((format!("{size:?} {steps}"), size, rt));
        }
    }
    screens
}

fn placed(rt: &Runtime<State>, key: &str, what: &str) -> ElementInfo {
    element(rt, key).unwrap_or_else(|| panic!("{what}: no {key}"))
}

fn text_edges(e: &ElementInfo) -> [f32; 4] {
    let [x, y, w, h] = e.rect;
    let [left, top, right, bottom] = e.inset;
    [x + left, y + top, x + w - right, y + h - bottom]
}

fn edges([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    [x, y, x + w, y + h]
}

fn wraps_inside(
    rt: &Runtime<State>,
    size: (f32, f32),
    key: &str,
    around: &str,
    what: &str,
) -> [f32; 4] {
    let message = placed(rt, key, what);
    let text = text_edges(&message);
    let room = edges(placed(rt, around, what).rect);
    let [w, h] = message.text_size.unwrap();
    assert!(
        w <= text[2] - text[0] + 0.5 && h <= text[3] - text[1] + 0.5,
        "{what}: {w} x {h} of text in {text:?}"
    );
    assert!(!message.text_cut, "{what}: all of it");
    let window = size.0 / rt.state.zoom();
    assert!(
        room[0] >= -0.6 && room[2] <= window + 0.6,
        "{what}: {around} {room:?} in {window}"
    );
    let [left, right] = [text[0] - room[0], room[2] - text[2]];
    assert!(
        left >= LEAST - 0.1 && (left - right).abs() < 0.6,
        "{what}: {text:?} in {room:?}"
    );
    text
}

fn clear_of_the_corners(rt: &Runtime<State>, size: (f32, f32), text: [f32; 4], what: &str) {
    if rt.state.mobile().is_none() {
        return;
    }
    let [left, top, right, bottom] = text.map(|v| v * rt.state.zoom());
    for (x, y) in [
        (left, top),
        (size.0 - right, top),
        (left, size.1 - bottom),
        (size.0 - right, size.1 - bottom),
    ] {
        let [dx, dy] = [x, y].map(|v| (CORNER - v).max(0.0));
        assert!(dx.hypot(dy) <= CORNER, "{what}: {text:?} in {size:?}");
    }
}

#[test]
fn the_terminal_areas_message_wraps_in_the_middle_of_it() {
    for (name, size, mut rt) in screens() {
        for (status, says) in [
            (Status::Offline, "Not connected".to_owned()),
            (Status::Connecting, "Connecting to herdr-core…".to_owned()),
            (
                Status::Down(REFUSED.into()),
                format!("herdr-core unavailable: {REFUSED}"),
            ),
            (Status::Connected, "No spaces".to_owned()),
        ] {
            if status == Status::Offline && rt.state.mobile().is_none() {
                continue; // The desktop app is connecting from the start.
            }
            let what = format!("{name} {status:?}");
            if status == Status::Connected {
                rt.state.connect(Box::new(no_spaces()));
                rt.state.settle();
            } else {
                rt.state.status = status;
            }
            frames(&mut rt);
            assert_eq!(placed(&rt, "status", &what).text, Some(says), "{what}");
            let text = wraps_inside(&rt, size, "status", "main", &what);
            let main = edges(placed(&rt, "main", &what).rect);
            let [above, below] = [text[1] - main[1], main[3] - text[3]];
            assert!(above >= LEAST, "{what}: {text:?} in {main:?}");
            let scrolls = text[3] - text[1] > main[3] - main[1] - 2.0 * LEAST;
            if scrolls {
                continue;
            }
            assert!((above - below).abs() < 1.1, "{what}: {text:?} in {main:?}");
            clear_of_the_corners(&rt, size, text, &what);
        }
    }
}

#[test]
fn an_error_taller_than_the_terminal_area_scrolls() {
    for (name, size, mut rt) in screens() {
        if rt.state.mobile().is_some() {
            rt.update(|s, tx| s.mobile_sidebar(false, tx));
        }
        rt.state.status = Status::Down([REFUSED; 40].join("\n"));
        frames(&mut rt);
        let main = edges(placed(&rt, "main", &name).rect);
        assert!(
            main[3] <= size.1 / rt.state.zoom() + 0.6,
            "{name}: {main:?} in {size:?}"
        );
        let scroll = placed(&rt, "status-scroll", &name);
        let view = edges(scroll.rect);
        assert!(scroll.scroll_axes[1], "{name}");
        assert!(
            view[1] >= main[1] - 0.6 && view[3] <= main[3] + 0.6,
            "{name}: {view:?} in {main:?}"
        );
        let text = text_edges(&placed(&rt, "status", &name));
        assert!(
            text[1] - main[1] >= LEAST,
            "{name}: it starts at the top, {text:?} in {main:?}"
        );

        let at = (view[0] + 20.0, view[1] + 20.0);
        let mut notch = |dy: f32| {
            rt.wheel_event(WheelEvent::new(0.0, dy).notch(true).at(at.0, at.1));
            rt.frame(1.0 / 60.0);
            let first = text_edges(&placed(&rt, "status", &name));
            frames(&mut rt);
            let settled = text_edges(&placed(&rt, "status", &name));
            assert_eq!(first, settled, "{name}: in one frame");
            settled
        };
        assert!(notch(-20.0)[1] < text[1], "{name}: it scrolls");
        let end = main[3] - notch(-100_000.0)[3];
        assert!(
            (LEAST..40.0).contains(&end),
            "{name}: {end} under the last line"
        );
    }
}

#[test]
fn the_sidebars_message_wraps_under_its_header() {
    for (name, size, mut rt) in screens() {
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        for status in [
            Status::Offline,
            Status::Connecting,
            Status::Down(REFUSED.into()),
            Status::Connected,
        ] {
            if status == Status::Offline && rt.state.mobile().is_none() {
                continue; // The desktop app is connecting from the start.
            }
            let what = format!("{name} {status:?}");
            if status == Status::Connected {
                rt.state.connect(Box::new(no_spaces()));
                rt.state.settle();
            } else {
                rt.state.status = status;
            }
            frames(&mut rt);
            under_the_header(&rt, size, &what);
        }
    }
}

#[test]
fn the_sidebars_message_about_hidden_machines_wraps_too() {
    for (name, size, mut rt) in screens() {
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        rt.state.connect(Box::new(fixtures::agents_core()));
        rt.state.settle();
        let machines = rt.state.list.machines.keys().cloned().collect();
        rt.state.set_hidden_machines(machines);
        rt.state.settle();
        frames(&mut rt);
        let shown = placed(&rt, "agents-empty", &name).text.unwrap();
        assert!(shown.starts_with("Every agent is on a hidden"), "{shown}");
        under_the_header(&rt, size, &name);
    }
}

fn under_the_header(rt: &Runtime<State>, size: (f32, f32), what: &str) {
    let text = wraps_inside(rt, size, "agents-empty", "sidebar", what);
    let header = edges(placed(rt, "brand", what).rect);
    assert!(text[1] >= header[3], "{what}: {text:?} under {header:?}");
    clear_of_the_corners(rt, size, text, what);
}
