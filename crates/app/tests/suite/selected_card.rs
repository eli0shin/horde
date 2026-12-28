use std::path::Path;

use serde_json::{Value, json};

use crate::snap::Snap;

const SCALES: [f32; 4] = [1.0, 1.333, 1.5, 2.0];
const ZOOMS: [i32; 3] = [-2, 0, 1];
const RADIUS: f64 = 8.0;

#[derive(Debug, PartialEq)]
enum Top {
    Shows,
    CutOff,
}

impl Snap {
    fn outline_at(&self, x: usize, y: usize) -> bool {
        let p = &self.rgba[(y * self.width + x) * 4..][..3];
        p[2].saturating_sub(p[0]) >= 0x30
    }
}

fn take(name: &str, scale: f32, zoom: i32, mut events: Vec<Value>) -> Snap {
    let key = if zoom < 0 { "-" } else { "=" };
    let mut script: Vec<Value> = (0..zoom.abs())
        .map(|i| json!({ "t": 0.05 * f64::from(i + 1), "type": "key", "name": key, "cmd": true }))
        .collect();
    script.append(&mut events);
    script.push(json!({ "t": 0.9, "type": "move", "x": 1100, "y": 200 }));
    let name = format!("selected-card-{name}-zoom{zoom}");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{scale}-script.json"));
    std::fs::write(&path, Value::from(script).to_string()).unwrap();
    let args = ["--size", "1200x300", "--script", path.to_str().unwrap()];
    Snap::take(&name, "shell-agents-chief", scale, &args)
}

fn check(snap: &Snap, card: &str, top: Top) {
    let at = snap.scale;
    let [x, y, w, h] = snap.rect(card);
    let [_, list, _, list_h] = snap.rect("ag-list");
    let (list, list_end) = (snap.px(list), snap.px(list + list_h));
    let (left, right) = (snap.px(x), snap.px(x + w) - 1);
    let (first, end) = (snap.px(y.max(0.0)).max(list), snap.px(y + h));
    let thick = at.floor().max(1.0) as usize;
    let columns = snap.px(x + w / 2.0)..snap.px(x + w - RADIUS - 2.0);
    let line = |y: usize| y < snap.height && columns.clone().all(|x| snap.outline_at(x, y));
    let whole = |y: usize| y >= list && y + thick <= list_end && (y..y + thick).all(line);

    let shows = if first == list {
        whole(first)
    } else {
        (first - 1..=first + 1).any(whole)
    };
    assert_eq!(
        if shows { Top::Shows } else { Top::CutOff },
        top,
        "{card} at {at}: the top line on device row {first}"
    );
    assert!(
        (end - thick - 1..=end - thick + 1).any(whole),
        "{card} at {at}: no whole bottom line by row {end}, the list ends at {list_end}"
    );
    let from = match top {
        Top::Shows => snap.px(y + RADIUS + 2.0),
        Top::CutOff => first,
    };
    for row in from..snap.px(y + h - RADIUS - 2.0) {
        assert!(
            snap.outline_at(left, row) && snap.outline_at(right, row),
            "{card} at {at}: no side lines on row {row}"
        );
    }
    assert!(
        !(list - 3..list).any(|row| snap.outline_at(left, row) || line(row)),
        "{card} at {at}: outlined above the list, which starts at row {list}"
    );
}

fn at_every_scale_and_zoom(name: &str, card: &str, top: fn() -> Top, events: fn() -> Vec<Value>) {
    for scale in SCALES {
        for zoom in ZOOMS {
            check(&take(name, scale, zoom, events()), card, top());
        }
    }
}

#[test]
fn the_first_card_shows_all_four_sides_when_selected() {
    at_every_scale_and_zoom("first", "ag-t15", || Top::Shows, Vec::new);
}

#[test]
fn the_last_card_shows_all_four_sides_when_selected() {
    at_every_scale_and_zoom(
        "last",
        "ag-t14",
        || Top::Shows,
        || {
            vec![
                json!({ "t": 0.3, "type": "wheel", "key": "ag-list", "dy": -2000 }),
                json!({ "t": 0.4, "type": "tap", "key": "ag-t12" }),
                json!({ "t": 0.55, "type": "wheel", "key": "ag-list", "dy": -2000 }),
                json!({ "t": 0.65, "type": "tap", "key": "ag-t14" }),
            ]
        },
    );
}

#[test]
fn a_selected_card_scrolled_partly_away_is_cut_off_at_the_lists_edge() {
    at_every_scale_and_zoom(
        "scrolled",
        "ag-t15",
        || Top::CutOff,
        || vec![json!({ "t": 0.3, "type": "wheel", "key": "ag-list", "dy": -20 })],
    );
}
