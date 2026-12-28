use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::support::child;

pub struct Snap {
    pub scale: f64,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub tree: Value,
}

impl Snap {
    pub fn take(name: &str, scene: &str, scale: f32, args: &[&str]) -> Snap {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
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
                .args(["--scene", scene, "--scale", &scale.to_string()])
                .args(args),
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

    pub fn rect(&self, path_end: &str) -> [f64; 4] {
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

    pub fn px(&self, points: f64) -> usize {
        (points * self.scale).round() as usize
    }
}
