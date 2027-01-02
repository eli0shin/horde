use std::sync::Arc;

use terminal::{Config, Row, Snapshot, Theme, Vt};

use crate::config::settings::Settings;
use crate::view::terminal::font::{Face, Font};

pub struct Fixture {
    pub name: &'static str,
    pub bytes: &'static [u8],
}

pub const COLS: u16 = 80;
pub const ROWS: u16 = 30;

pub const COLORS: Fixture = Fixture {
    name: "colors",
    bytes: include_bytes!("../fixtures/colors.bin"),
};

pub const BOXES: Fixture = Fixture {
    name: "boxes",
    bytes: include_bytes!("../fixtures/boxes.bin"),
};

pub const NVIM_SPLITS: Fixture = Fixture {
    name: "nvim-splits",
    bytes: include_bytes!("../fixtures/nvim-splits.bin"),
};

pub const NVIM_CHECKLIST: Fixture = Fixture {
    name: "nvim-checklist",
    bytes: include_bytes!("../fixtures/nvim-checklist.bin"),
};

pub const IMAGES: Fixture = Fixture {
    name: "images",
    bytes: include_bytes!("../../terminal/tests/streams/kitty-icat.bin"),
};

pub const ALL: [&Fixture; 5] = [&COLORS, &BOXES, &NVIM_SPLITS, &NVIM_CHECKLIST, &IMAGES];

impl Fixture {
    pub fn snapshot(&self, theme: &Theme) -> Snapshot {
        replay(self.bytes, COLS, ROWS, theme)
    }

    pub fn snapshot_in(&self, theme: &Theme, face: &Face) -> Snapshot {
        replay_in(self.bytes, COLS, ROWS, theme, face)
    }
}

pub fn replay(bytes: &[u8], cols: u16, rows: u16, theme: &Theme) -> Snapshot {
    replay_at(bytes, cols, rows, theme, (0, 0))
}

pub fn replay_in(bytes: &[u8], cols: u16, rows: u16, theme: &Theme, face: &Face) -> Snapshot {
    let cell = (face.metrics.cell_width, face.metrics.cell_height);
    replay_at(bytes, cols, rows, theme, cell)
}

fn replay_at(bytes: &[u8], cols: u16, rows: u16, theme: &Theme, cell: (u32, u32)) -> Snapshot {
    let mut vt = Vt::new(&Config {
        cols,
        rows,
        cell_width: cell.0,
        cell_height: cell.1,
        theme: theme.clone(),
        ..Config::default()
    });
    vt.write(bytes);
    vt.snapshot()
}

pub fn scrolled_in(cols: u16, rows: u16, theme: &Theme, face: &Face, up: f32) -> Snapshot {
    let mut vt = Vt::new(&Config {
        cols,
        rows,
        cell_width: face.metrics.cell_width,
        cell_height: face.metrics.cell_height,
        theme: theme.clone(),
        ..Config::default()
    });
    let lines: String = (1..=200)
        .map(|i| format!("\x1b[3{}mline {i}\x1b[0m of the scrollback\r\n", 1 + i % 7))
        .collect();
    vt.write(lines.as_bytes());
    vt.scroll_rows(up, 1);
    vt.snapshot()
}

pub fn screen_file() -> Option<(Vec<u8>, u16, u16)> {
    let path = std::env::var_os("HORDE_SCREEN")?;
    let bytes = std::fs::read(path).ok()?;
    let grid = std::env::var("HORDE_GRID").unwrap_or_default();
    let (cols, rows) = grid
        .split_once('x')
        .and_then(|(c, r)| Some((c.parse().ok()?, r.parse().ok()?)))
        .unwrap_or((COLS, ROWS));
    Some((bytes, cols, rows))
}

pub fn screen_settings() -> Result<Option<Settings>, String> {
    let Some(path) = std::env::var_os("HORDE_SETTINGS").filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e}", std::path::Path::new(&path).display()))?;
    let (settings, problems) = Settings::parse(&text)?;
    match problems.is_empty() {
        true => Ok(Some(settings)),
        false => Err(problems.join("; ")),
    }
}

pub fn screen_font() -> Result<Font, String> {
    let Some(settings) = screen_settings()? else {
        return Ok(Font::jetbrains_mono(crate::TERMINAL_POINTS));
    };
    let config = crate::config::Config::with_fonts(settings);
    let s = &config.settings;
    let family = config
        .font
        .as_ref()
        .ok_or_else(|| config.problems.join("; "))?;
    let font = Font::from_family(family, s.font_size).map_err(|e| e.to_string())?;
    Ok(font.adjusted(s.terminal_line_height, s.terminal_cell_width))
}

pub fn select(
    snapshot: &mut Snapshot,
    rows: std::ops::RangeInclusive<usize>,
    start: u16,
    end: u16,
) {
    for y in rows {
        if let Some(row) = snapshot.screen.get_mut(y) {
            *row = Arc::new(Row {
                selection: Some((start, end)),
                ..(**row).clone()
            });
        }
    }
}

pub fn pane(id: &str, terminal: &str) -> serde_json::Value {
    serde_json::json!({"id": id, "type": "block", "content": {"terminal": terminal}})
}

pub fn split(id: &str, axis: &str, children: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({"id": id, "type": axis, "children": children})
}

pub fn tab(id: &str, name: &str, root: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"id": id, "name": name, "root": root})
}

pub fn terminal(address: &str, cols: u16, rows: u16) -> herdr_proto::Terminal {
    herdr_proto::Terminal {
        address: address.into(),
        cwd: "/tmp".into(),
        keep: true,
        cols,
        rows,
        ..Default::default()
    }
}

pub fn demo_core() -> crate::link::Fake {
    let work = tab(
        "tb-work",
        "work",
        split(
            "tb-work",
            "row",
            vec![
                pane("pn-1", "t1"),
                split(
                    "c-1",
                    "column",
                    vec![pane("pn-2", "t2"), pane("pn-3", "t3")],
                ),
            ],
        ),
    );
    let logs = tab(
        "tb-logs",
        "logs",
        split("tb-logs", "row", vec![pane("pn-4", "t4")]),
    );
    let doc = serde_json::json!({"spaces": [{
        "id": "sp-1",
        "name": "herdr-frontend",
        "folder": "/tmp",
        "tabs": [work, logs],
    }]});
    let terminals = [("t1", "nvim"), ("t2", "zsh"), ("t3", "zsh"), ("t4", "zsh")]
        .into_iter()
        .map(|(a, program)| herdr_proto::Terminal {
            argv: vec![program.into()],
            ..terminal(a, COLS, ROWS)
        })
        .collect();
    let fake = crate::link::Fake::new(doc, terminals);
    {
        let mut core = fake.core();
        for (address, fixture) in [("t1", &NVIM_SPLITS), ("t2", &COLORS), ("t3", &BOXES)] {
            core.screens.insert(address.into(), fixture.bytes.to_vec());
        }
        core.screens.insert("t4".into(), b"$ ".to_vec());
    }
    fake
}

pub fn tab_strip_core() -> crate::link::Fake {
    let work = tab(
        "tb-work",
        "work",
        split(
            "tb-work",
            "row",
            vec![pane("pn-1", "t1"), pane("pn-2", "t2")],
        ),
    );
    let one = |id: &str, name: &str, pane_id: &str, address: &str| {
        tab(id, name, split(id, "row", vec![pane(pane_id, address)]))
    };
    let doc = serde_json::json!({"spaces": [{
        "id": "sp-1",
        "name": "herdr-frontend",
        "folder": "/tmp",
        "tabs": [
            work,
            one("tb-pi", "", "pn-3", "t3"),
            one("tb-agent", "", "pn-4", "t4"),
            one("tb-shell", "", "pn-5", "t5"),
            one("tb-long", "a tab whose name is longer than the strip lets a pill be", "pn-6", "t6"),
        ],
    }]});
    let mut terminals: Vec<herdr_proto::Terminal> =
        [("t1", "nvim"), ("t2", "zsh"), ("t5", "zsh"), ("t6", "zsh")]
            .into_iter()
            .map(|(a, program)| herdr_proto::Terminal {
                argv: vec![program.into()],
                ..terminal(a, COLS, ROWS)
            })
            .collect();
    terminals.push(herdr_proto::Terminal {
        argv: vec!["pi".into()],
        title: "π - tab strip - herdr-frontend".into(),
        cwd: "/code/herdr-frontend".into(),
        ..terminal("t3", COLS, ROWS)
    });
    terminals.push(herdr_proto::Terminal {
        argv: vec!["claude".into()],
        status: Some(herdr_proto::Status {
            state: herdr_proto::StatusState::Working,
            app: "claude".into(),
            ..Default::default()
        }),
        ..terminal("t4", COLS, ROWS)
    });
    let fake = crate::link::Fake::new(doc, terminals);
    {
        let mut core = fake.core();
        core.screens.insert("t1".into(), NVIM_SPLITS.bytes.to_vec());
        for address in ["t2", "t3", "t4", "t5", "t6"] {
            core.screens.insert(address.into(), b"$ ".to_vec());
        }
    }
    fake
}

pub fn many_tabs_core() -> crate::link::Fake {
    let ids: Vec<String> = (1..=20).map(|i| format!("{i:02}")).collect();
    let tabs: Vec<serde_json::Value> = ids
        .iter()
        .map(|i| {
            let id = format!("tb-{i}");
            tab(
                &id,
                &format!("tab {i}"),
                split(&id, "row", vec![pane(&format!("pn-{i}"), &format!("t{i}"))]),
            )
        })
        .collect();
    let doc = serde_json::json!({"spaces": [{
        "id": "sp-1", "name": "many", "folder": "/tmp", "tabs": tabs,
    }]});
    let terminals = ids
        .iter()
        .map(|i| herdr_proto::Terminal {
            argv: vec!["zsh".into()],
            ..terminal(&format!("t{i}"), COLS, ROWS)
        })
        .collect();
    let fake = crate::link::Fake::new(doc, terminals);
    {
        let mut core = fake.core();
        for i in &ids {
            core.screens.insert(format!("t{i}"), b"$ ".to_vec());
        }
    }
    fake
}

pub fn agent(
    address: &str,
    app: &str,
    state: herdr_proto::StatusState,
    title: &str,
) -> herdr_proto::Terminal {
    herdr_proto::Terminal {
        title: title.into(),
        status: Some(herdr_proto::Status {
            state,
            app: app.into(),
            ..Default::default()
        }),
        ..terminal(address, COLS, ROWS)
    }
}

pub fn pi(
    address: &str,
    state: herdr_proto::StatusState,
    title: &str,
    watch: serde_json::Value,
) -> herdr_proto::Terminal {
    let mut t = agent(address, "pi", state, title);
    t.labels
        .insert(model::agents::WATCH_LABEL.into(), watch.to_string());
    t
}

pub fn asking(
    orchestrator: &herdr_proto::Terminal,
    questions: &[(&str, &str)],
) -> herdr_proto::Terminal {
    let now = crate::state::wall_ms();
    let questions: Vec<serde_json::Value> = questions
        .iter()
        .map(|(id, question)| {
            let n: u64 = id.trim_start_matches('q').parse().unwrap_or(1);
            let asked_ms = now.saturating_sub(60_000 * (20 - n.min(19)));
            serde_json::json!({"id": id, "question": question, "asked_ms": asked_ms})
        })
        .collect();
    let mut t = orchestrator.clone();
    let label = t
        .labels
        .entry(model::agents::WATCH_LABEL.into())
        .or_insert_with(|| "{}".into());
    let mut watch: serde_json::Value = serde_json::from_str(label).expect("a watch label");
    watch["questions"] = questions.into();
    *label = watch.to_string();
    t
}

pub fn question_contexts(fake: &crate::link::Fake, contexts: &[(&str, &str, &str)]) {
    let list: Vec<serde_json::Value> = contexts
        .iter()
        .map(|(orchestration, id, context)| {
            serde_json::json!({
                "orchestration": orchestration,
                "id": id,
                "question": "",
                "context": context,
                "asked_ms": 1,
            })
        })
        .collect();
    exec_answers(
        fake,
        &["pi-questions", "list"],
        0,
        &serde_json::Value::from(list).to_string(),
    );
}

pub fn exec_answers(fake: &crate::link::Fake, argv: &[&str], code: i32, stdout: &str) {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(stdout);
    let result = herdr_proto::methods::ExecResult {
        code: Some(code),
        stdout: if code == 0 {
            b64.clone()
        } else {
            String::new()
        },
        stderr: if code == 0 { String::new() } else { b64 },
        ..Default::default()
    };
    fake.core()
        .exec_by
        .insert(argv.iter().map(|a| (*a).to_owned()).collect(), Ok(result));
}

/// A made-up chart, drawn from its size and `hue` alone.
pub fn chart(width: u32, height: u32, hue: [u8; 3]) -> Vec<u8> {
    let bars = 12;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let bar = x * bars / width;
            let top = height * (2 + (bar * 7 + 3) % 9) / 13;
            let gap = (x * bars) % width < width / 6;
            let line = y % (height / 8).max(1) < 2 || x % (width / 8).max(1) < 2;
            let ink = match (height - y < top && !gap, line) {
                (true, _) => hue,
                (false, true) => [70, 74, 90],
                (false, false) => [30, 32, 44],
            };
            rgba.extend([ink[0], ink[1], ink[2], 255]);
        }
    }
    png(width, height, &rgba)
}

/// A picture that a PNG can't make small.
pub fn noise(width: u32, height: u32) -> Vec<u8> {
    let mut seed = 1u32;
    let rgba: Vec<u8> = (0..width * height)
        .flat_map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [_, r, g, b] = seed.to_le_bytes();
            [r, g, b, 255]
        })
        .collect();
    png(width, height, &rgba)
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(rgba))
        .expect("a PNG in memory");
    bytes
}

/// Asks the window that owns `address` to open `pictures` at `at`, as Pi does.
pub fn open_pictures(
    fake: &crate::link::Fake,
    address: &str,
    nonce: &str,
    at: usize,
    pictures: &[(&str, Vec<u8>)],
) {
    let machine = herdr_shared::machine_of(address).map(str::to_owned);
    let list = format!("/tmp/pi-pictures/{nonce}.json");
    let paths: Vec<&str> = pictures.iter().map(|(path, _)| *path).collect();
    let mut t = {
        let mut core = fake.core();
        for (path, bytes) in pictures {
            core.files
                .insert((machine.clone(), (*path).to_owned()), bytes.clone());
        }
        let named = serde_json::json!({"pictures": paths, "at": at}).to_string();
        core.files
            .insert((machine, list.clone()), named.into_bytes());
        core.terminals[address].clone()
    };
    t.labels.insert(
        herdr_shared::labels::OPEN_PICTURE.into(),
        format!("{nonce} {list}"),
    );
    fake.update(t);
}

pub fn agents_core() -> crate::link::Fake {
    use herdr_proto::StatusState::*;
    let one = |tab_id: &str, name: &str, pane_id: &str, address: &str| {
        tab(
            tab_id,
            name,
            split(tab_id, "row", vec![pane(pane_id, address)]),
        )
    };
    let work = tab(
        "tb-work",
        "work",
        split("tb-work", "row", vec![pane("pn-1", "t1")]),
    );
    let doc = serde_json::json!({"spaces": [
        {"id": "sp-1", "name": "herdr-frontend", "folder": "/tmp", "tabs": [
            work,
            one("tb-a1", "", "pn-10", "t10"),
            one("tb-a2", "review", "pn-11", "t11"),
        ]},
        {"id": "sp-2", "name": "dotfiles", "folder": "/tmp", "tabs": [
            one("tb-o", "orchestrate", "pn-12", "t12"),
            one("tb-w1", "", "pn-13", "t13"),
            one("tb-w2", "fonts", "pn-14", "t14"),
        ]},
        {"id": "sp-3", "name": "notes", "folder": "/tmp", "tabs": [
            one("tb-n", "", "pn-15", "t15"),
        ]},
    ]});
    let sub = |address: &str, parent: &str, name: &str, state, created| herdr_proto::Terminal {
        parent: Some(parent.into()),
        name: Some(name.into()),
        created_ms: created,
        ..agent(address, "claude", state, "")
    };
    let mut done = pi(
        "t14",
        Idle,
        "π - font weights - dotfiles",
        serde_json::json!({"role": "worker", "orchestration": "o1"}),
    );
    done.turn = 2;
    done.labels.insert("herdr.seen".into(), "1".into());
    let mut pinned = agent("t15", "claude", Idle, "✳ Meeting notes");
    pinned.labels.insert("herdr.pinned".into(), "1".into());
    let terminals = vec![
        herdr_proto::Terminal {
            argv: vec!["nvim".into()],
            ..terminal("t1", COLS, ROWS)
        },
        agent("t10", "claude", Working, "✳ Port the agents sidebar"),
        agent("t11", "codex", Blocked, "codex"),
        pi(
            "t12",
            Idle,
            "π - orchestrate - dotfiles",
            serde_json::json!({"role": "orchestrator", "orchestration": "o1", "ticket": "HF-23", "prs": ["#21"]}),
        ),
        pi(
            "t13",
            Working,
            "π - sidebar rows - dotfiles",
            serde_json::json!({"role": "worker", "orchestration": "o1", "prs": ["#22", "#23"]}),
        ),
        done,
        pinned,
        sub("t20", "t10", "explore", Working, 1),
        sub("t21", "t10", "tests", Idle, 2),
        sub("t22", "t21", "fixtures", Blocked, 3),
    ];
    let fake = crate::link::Fake::new(doc, terminals);
    {
        let mut core = fake.core();
        core.screens.insert("t1".into(), NVIM_SPLITS.bytes.to_vec());
        for t in ["t10", "t11", "t12", "t13", "t14"] {
            core.screens.insert(t.into(), b"$ ".to_vec());
        }
        core.screens.insert(
            "t15".into(),
            b"# Meeting notes\r\n\r\n- ship the agents sidebar\r\n\r\n> ".to_vec(),
        );
        core.screens.insert(
            "t20".into(),
            b"Exploring crates/app/src/view\r\n  read 12 files, found the sidebar in sidebar.rs\r\n"
                .to_vec(),
        );
    }
    fake
}

pub fn agents_tree_core() -> crate::link::Fake {
    use herdr_proto::StatusState::*;
    let fake = agents_core();
    let shell = |address: &str, parent: &str, name: &str| herdr_proto::Terminal {
        parent: Some(parent.into()),
        name: Some(name.into()),
        ..terminal(address, COLS, ROWS)
    };
    let sub = |address: &str, parent: &str, name: &str, state| herdr_proto::Terminal {
        parent: Some(parent.into()),
        name: Some(name.into()),
        ..agent(address, "claude", state, "")
    };
    {
        let mut core = fake.core();
        for t in [
            shell("t30", "t12", "watch-ci"),
            shell("t31", "t13", "cadv-wait2"),
            sub("t32", "t31", "render", Working),
            sub("t33", "t13", "review", Idle),
            shell("t34", "t14", "render-f05f84b"),
        ] {
            core.terminals.insert(t.address.clone(), t);
        }
    }
    fake
}

fn pi_agent(address: &str, state: herdr_proto::StatusState) -> herdr_proto::Terminal {
    herdr_proto::Terminal {
        argv: vec!["pi".into()],
        ..agent(address, "pi", state, "")
    }
}

pub fn busy_core() -> crate::link::Fake {
    use herdr_proto::StatusState;
    let demo = demo_core();
    let mut doc = demo.core().docs[&None].0.clone();
    let space = |id: &str, name: &str, folder: &str, tabs: Vec<serde_json::Value>| serde_json::json!({"id": id, "name": name, "folder": folder, "tabs": tabs});
    let one = |tab_id: &str, name: &str, pane_id: &str, address: &str| {
        tab(
            tab_id,
            name,
            split(tab_id, "row", vec![pane(pane_id, address)]),
        )
    };
    let spaces = doc["spaces"].as_array_mut().expect("the demo's spaces");
    spaces.push(space(
        "sp-2",
        "dotfiles",
        "/tmp/dotfiles",
        vec![
            one("tb-review", "review the stow", "pn-a1", "a1"),
            one("tb-dot", "shell", "pn-5", "t5"),
        ],
    ));
    spaces.push(space(
        "sp-3",
        "repos",
        "/tmp/repos",
        vec![
            one("tb-fix", "fix the rebase", "pn-a2", "a2"),
            one("tb-docs", "docs", "pn-a3", "a3"),
        ],
    ));
    spaces.push(space(
        "sp-4",
        "scratch",
        "/tmp/scratch",
        vec![one("tb-scratch", "", "pn-6", "t6")],
    ));
    let mut terminals: Vec<herdr_proto::Terminal> =
        demo.core().terminals.values().cloned().collect();
    let mut kid = pi_agent("a4", StatusState::Working);
    kid.parent = Some("a2".into());
    kid.keep = false;
    terminals.extend([
        pi_agent("a1", StatusState::Blocked),
        terminal("t5", COLS, ROWS),
        pi_agent("a2", StatusState::Working),
        pi_agent("a3", StatusState::Done),
        kid,
        terminal("t6", COLS, ROWS),
    ]);
    let fake = crate::link::Fake::new(doc, terminals);
    {
        let mut core = fake.core();
        let screens = demo.core().screens.clone();
        core.screens = screens;
    }
    fake
}

pub fn folders_core() -> crate::link::Fake {
    use crate::link::printed;
    use model::folders::Lookup;
    let fake = demo_core();
    {
        let mut core = fake.core();
        if let Some(t1) = core.terminals.get_mut("t1") {
            t1.cwd = "/code/herdr-frontend".into();
        }
        core.exec_by.insert(
            Lookup::Zoxide.argv(),
            printed("/code/herdr-frontend\n/code/herdr-core\n/code/dotfiles\n/code/repos\n"),
        );
        core.exec_by.insert(
            Lookup::Repos.argv(),
            printed(r#"{"repos": [{"path": "/code/dotfiles"}, {"path": "/code/ffs-mono-repo"}]}"#),
        );
    }
    fake
}

pub fn machine(
    name: &str,
    target: &str,
    state: herdr_proto::types::MachineState,
) -> herdr_proto::types::MachineView {
    herdr_proto::types::MachineView {
        state,
        since_ms: None,
        why: None,
        machine: herdr_proto::types::Machine {
            name: name.into(),
            id: format!("{name}-id"),
            host: format!("host-{name}"),
            target: target.into(),
            version: herdr_proto::MIN_CORE.to_string(),
            ..Default::default()
        },
    }
}

pub fn machines_core() -> crate::link::Fake {
    use herdr_proto::StatusState::*;
    use herdr_proto::types::MachineState;
    let fake = agents_core();
    let remote = serde_json::json!({"spaces": [
        {"id": "sp-api", "name": "api", "folder": "/home/eli/api", "tabs": [
            tab("tb-api", "", split("tb-api", "row", vec![pane("pn-api", "t1")])),
            tab("tb-sh", "shell", split("tb-sh", "row", vec![pane("pn-sh", "t2")])),
        ]},
    ]});
    let mut omarchy = machine("omarchy", "eli@omarchy", MachineState::NeedsLogin);
    omarchy.machine.keeps_running_after_logout = Some(false);
    omarchy.machine.logout_linger_user = Some("eli".into());
    let mut sandbox = machine("work-mac", "work-mac", MachineState::Connected);
    sandbox.machine.temporary = true;
    let mut sub = agent("devbox/t3", "codex", Working, "codex");
    sub.parent = Some("host-devbox/t1".into());
    sub.name = Some("tests".into());
    {
        let mut core = fake.core();
        core.docs.insert(Some("devbox".into()), (remote, 1));
        core.machines = vec![
            machine("devbox", "devbox", MachineState::Connected),
            omarchy,
            sandbox,
        ];
        for t in [
            agent("devbox/t1", "claude", Working, "✳ Serve the API"),
            terminal("devbox/t2", COLS, ROWS),
            sub,
        ] {
            core.screens.insert(t.address.clone(), b"$ ".to_vec());
            core.terminals.insert(t.address.clone(), t);
        }
    }
    fake
}

pub fn review_core() -> crate::link::Fake {
    let fake = machines_core();
    {
        let mut core = fake.core();
        let doc = &mut core
            .docs
            .get_mut(&None)
            .expect("this computer's document")
            .0;
        let tabs = doc["spaces"][0]["tabs"]
            .as_array_mut()
            .expect("the first space's tabs");
        tabs.push(tab(
            "tb-review",
            "review",
            split("tb-review", "row", vec![pane("pn-review", "t-review")]),
        ));
        let mut review = terminal("t-review", COLS, ROWS);
        review.labels.insert(model::REVIEW_LABEL.into(), "1".into());
        core.screens.insert(
            "t-review".into(),
            b"Review Queue\r\n\r\n  #188  ci: the macos e2e runs last, alone\r\n  #187  ci: re-run jobs github cancelled\r\n"
                .to_vec(),
        );
        core.terminals.insert(review.address.clone(), review);
    }
    fake
}

pub const CHAT_SESSION: &str = "019b7c1e-52aa-7c31-9d0e-3b1f6a2c8e47";

/// A Pi session that can be read as a chat, and a shell beside it.
pub fn chat_core() -> crate::link::Fake {
    let one = |tab_id: &str, name: &str, pane_id: &str, address: &str| {
        tab(
            tab_id,
            name,
            split(tab_id, "row", vec![pane(pane_id, address)]),
        )
    };
    let doc = serde_json::json!({"spaces": [
        {"id": "sp-1", "name": "tides", "folder": "/tmp", "tabs": [
            one("tb-pi", "", "pn-1", "t1"),
            one("tb-sh", "server", "pn-2", "t2"),
        ]},
    ]});
    let mut chat = pi(
        "t1",
        herdr_proto::StatusState::Idle,
        "π - Tide chart - tides",
        serde_json::json!({}),
    );
    chat.labels.insert(
        model::chat::LABEL.into(),
        format!("1 {CHAT_SESSION} /tmp/pi-chat/4f1c9a02.sock"),
    );
    let fake = crate::link::Fake::new(doc, vec![chat, terminal("t2", COLS, ROWS)]);
    {
        let mut core = fake.core();
        core.id = Some("core-tides".into());
        for t in ["t1", "t2"] {
            core.screens.insert(t.into(), b"$ ".to_vec());
        }
        let small = |id: &str| format!("pic?d={id}&w=332&h=208");
        for (id, hue) in [("20.0", [122, 162, 247]), ("20.1", [104, 183, 141])] {
            use base64::Engine;
            let picture = herdr_proto::methods::ExecResult {
                code: Some(0),
                stdout: base64::engine::general_purpose::STANDARD.encode(chart(332, 208, hue)),
                ..Default::default()
            };
            core.feed.insert(small(id), Ok(picture));
        }
    }
    fake
}

/// The conversation in `chat_core`'s session.
pub fn chat_items() -> Vec<serde_json::Value> {
    use serde_json::json;
    let said = |id: &str, kind: &str, text: &str| json!({"d": id, "k": kind, "x": text});
    vec![
        said(
            "10",
            "u",
            "I want to open the tide chart on my phone. What’s the simplest way?",
        ),
        json!({"d": "11.0", "k": "g", "c": 6, "r": 3, "e": 2}),
        said(
            "12.0",
            "a",
            "It’s a web page you can add to the home screen now. It opens full screen and keeps the last chart for when you have no signal.\n\nOpen `tides.local:4000` on the phone, then Share, then Add to Home Screen.",
        ),
        said(
            "13",
            "u",
            "The tide chart is an hour early since the clocks changed. Can you find out why?",
        ),
        json!({"d": "14.0", "k": "g", "c": 2, "r": 5}),
        said(
            "15.0",
            "a",
            "**Found it.** The station sends its times in standard time all year, and `parse.ts` reads them as local time. In summer that puts every tide an hour early.\n\nI can convert the times as they come in, or store the zone with each one. I’d convert them: it’s one line, and nothing else has to change.",
        ),
        said(
            "16",
            "u",
            "Convert them. Also make the chart readable in the dark, and show me both.",
        ),
        json!({"d": "17.0", "k": "g", "c": 2, "r": 2, "e": 2, "p": [
            {"d": "20.0", "w": 1600, "h": 1000},
            {"d": "20.1", "w": 1600, "h": 1000},
        ]}),
        said(
            "21.0",
            "a",
            "**Both are done.** All 48 tests pass.\n\n- The next high tide at Harbor Point is **7:42**, the same as the station’s own table.\n- The dark chart follows the phone’s setting.\n- The home screen widget still shows the old times. It has its own copy of the parser.",
        ),
    ]
}
