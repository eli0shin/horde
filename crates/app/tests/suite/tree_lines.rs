use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::support::child;

const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 2.0, 2.5];
const LINE: f64 = 1.5;
const RADIUS: f64 = 6.0;

struct Snap {
    scale: f64,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    tree: Value,
}

impl Snap {
    fn take(scale: f32) -> Snap {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tree-lines");
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join(format!("{scale}.png"));
        let tree = dir.join(format!("{scale}.json"));
        let output = child::output(
            Command::new(env!("CARGO_BIN_EXE_horde"))
                .env_remove("HORDE_SETTINGS")
                .arg("--snap")
                .arg(&png)
                .arg("--tree")
                .arg(&tree)
                .args([
                    "--scene",
                    "shell-agents-tree",
                    "--scale",
                    &scale.to_string(),
                ]),
        );
        assert!(output.status.success(), "{output:?}");
        let tree: Value = serde_json::from_slice(&std::fs::read(&tree).unwrap()).unwrap();
        let file = std::fs::File::open(&png).unwrap();
        let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba, "the snap is RGBA");
        let (width, height) = (info.width as usize, info.height as usize);
        Snap {
            scale: tree["scale"].as_f64().unwrap(),
            width,
            height,
            rgba: buf[..width * height * 4].to_vec(),
            tree,
        }
    }

    fn rect(&self, path_end: &str) -> [f64; 4] {
        let e = self.tree["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| {
                e["path"]
                    .as_str()
                    .is_some_and(|p| p.ends_with(&format!("/{path_end}")))
            })
            .unwrap_or_else(|| panic!("no {path_end}"));
        let r = e["rect"].as_array().unwrap();
        [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap())
    }

    fn px(&self, points: f64) -> usize {
        (points * self.scale).round() as usize
    }

    fn line_at(&self, x: usize, y: usize) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let p = &self.rgba[(y * self.width + x) * 4..][..3];
        let (lo, hi) = (*p.iter().min().unwrap(), *p.iter().max().unwrap());
        lo >= 0x70 && hi - lo <= 0x18
    }

    fn left_edge(&self, around: f64, y: usize) -> Option<usize> {
        let (from, to) = (self.px(around - 4.0), self.px(around + 4.0));
        (from..=to).find(|&x| self.line_at(x, y))
    }
}

struct Icon {
    x: f64,
    left: f64,
    mid: f64,
    bottom: f64,
}

fn icon(snap: &Snap, row: &str) -> Icon {
    let slot = if row.starts_with("ag-") {
        format!("{row}/body/line1/icon")
    } else {
        format!("{row}/icon")
    };
    let [x, _, w, _] = snap.rect(&slot);
    let [_, top, _, height] = snap.rect(&format!("{slot}/icon"));
    Icon {
        x: x + w / 2.0,
        left: x,
        mid: top + height / 2.0,
        bottom: top + height,
    }
}

fn bottom(snap: &Snap, path: &str) -> f64 {
    let [_, y, _, h] = snap.rect(path);
    y + h
}

fn trunk(snap: &Snap, parent: &str, from: f64, children: &[&str], after: f64) {
    let scale = snap.scale;
    let column = icon(snap, parent).x;
    let last = icon(snap, children[children.len() - 1]);
    let want = snap.px(column - LINE / 2.0);
    let (y0, y1) = (snap.px(from) + 1, snap.px(last.mid - RADIUS) - 1);
    assert!(y0 < y1, "{parent} at {scale}: no trunk to check");
    for y in y0..=y1 {
        let edge = snap.left_edge(column, y);
        assert!(
            edge.is_some_and(|x| x.abs_diff(want) <= 1),
            "{parent}'s trunk at {scale}x, device row {y}: line starts at {edge:?}, not {want} \
             under its icon (rows {y0}..={y1})"
        );
    }
    let edges: Vec<usize> = (y0..=y1)
        .filter_map(|y| snap.left_edge(column, y))
        .collect();
    assert!(
        edges.iter().all(|&x| x == edges[0]),
        "{parent}'s trunk at {scale}x moves between columns {:?}",
        edges.iter().min()..=edges.iter().max()
    );
    for child in children {
        let kid = icon(snap, child);
        let arm_x = snap.px((column + kid.left) / 2.0);
        let y = snap.px(kid.mid);
        assert!(
            (y.saturating_sub(2)..=y + 2).any(|y| snap.line_at(arm_x, y)),
            "{child}'s arm at {scale}x doesn't reach out from {parent}'s trunk"
        );
    }
    let (from, to) = (snap.px(column - LINE), snap.px(column + LINE));
    for y in snap.px(last.mid + LINE + 2.0)..snap.px(after) {
        assert!(
            !(from..=to).any(|x| snap.line_at(x, y)),
            "{parent}'s trunk at {scale}x runs on past its last child (device row {y})"
        );
    }
}

#[test]
fn every_parent_has_one_unbroken_trunk_under_its_icon() {
    for scale in SCALES {
        let snap = Snap::take(scale);
        let gap = 4.0;
        trunk(
            &snap,
            "ag-t12",
            bottom(&snap, "ag-t12/body/line2"),
            &["sub-t30", "ag-t13", "ag-t14"],
            bottom(&snap, "sub-t34"),
        );
        trunk(
            &snap,
            "ag-t13",
            icon(&snap, "ag-t13").bottom + gap,
            &["sub-t31", "sub-t33"],
            bottom(&snap, "sub-t33"),
        );
        trunk(
            &snap,
            "sub-t31",
            bottom(&snap, "sub-t31"),
            &["sub-t32"],
            bottom(&snap, "sub-t32"),
        );
        trunk(
            &snap,
            "ag-t14",
            icon(&snap, "ag-t14").bottom + gap,
            &["sub-t34"],
            bottom(&snap, "sub-t34"),
        );
    }
}
