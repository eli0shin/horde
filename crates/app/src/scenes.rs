use crate::State;
use crate::config::settings::Settings;
use crate::fixtures::{self, BOXES, COLORS, Fixture, IMAGES, NVIM_CHECKLIST, NVIM_SPLITS};
use crate::link::{Fake, Offline};
use crate::state::Status;
use crate::view::terminal::TerminalPane;

type Scene = (&'static str, fn(&mut State));

const SNAP_SCALE: f32 = 2.0;

pub(crate) const SCENES: &[Scene] = &[
    ("hello", |_| {}),
    ("terminal-colors", |s| one(s, &COLORS)),
    ("terminal-boxes", |s| one(s, &BOXES)),
    ("terminal-nvim", |s| one(s, &NVIM_SPLITS)),
    ("terminal-nvim-checklist", |s| one(s, &NVIM_CHECKLIST)),
    ("terminal-images", |s| one(s, &IMAGES)),
    ("terminal-selection", selection),
    ("terminal-panes", panes),
    ("terminal-scrolling", |s| scrolling(s, 0.0)),
    ("terminal-scrolling-ahead", |s| scrolling(s, -2.5)),
    ("screen-file", screen_file),
    ("shell", shell),
    ("shell-one-pane", shell_one_pane),
    ("shell-no-spaces", shell_no_spaces),
    ("shell-connecting", shell_connecting),
    ("shell-core-down", shell_core_down),
    ("shell-keys-help", shell_keys_help),
    ("shell-not-yet", shell_not_yet),
    ("shell-tabs", shell_tabs),
    ("shell-many-tabs", shell_many_tabs),
    ("shell-spaces", busy),
    ("shell-agents", shell_agents),
    ("shell-agents-grouped", shell_agents_grouped),
    ("shell-agents-tree", shell_agents_tree),
    ("shell-agents-chief", shell_agents_chief),
    ("shell-sort-menu", shell_sort_menu),
    ("shell-agent-jump", shell_agent_jump),
    ("shell-peek", shell_peek),
    ("shell-peek-find", shell_peek_find),
    ("shell-peek-menu", shell_peek_menu),
    ("shell-agents-empty", shell_agents_empty),
    ("shell-alerts", shell_alerts),
    ("shell-questions", shell_questions),
    ("shell-questions-popup", shell_questions_popup),
    ("shell-questions-withdrawn", shell_questions_withdrawn),
    ("shell-questions-none", shell_questions_none),
    ("shell-questions-copy", shell_questions_copy),
    ("shell-picture", shell_picture),
    ("mobile-chat", |s| drop(mobile_chat(s))),
    ("mobile-chat-group", |s| {
        let on = mobile_chat(s);
        chat_group(s, on)
    }),
    ("mobile-chat-live", |s| {
        let on = mobile_chat(s);
        chat_live(s, on)
    }),
    ("mobile-chat-draft", |s| {
        let on = mobile_chat(s);
        chat_draft(s, on)
    }),
    ("mobile-chat-waiting", |s| {
        let on = mobile_chat(s);
        chat_waiting(s, on)
    }),
    ("shell-chat", |s| drop(shell_chat(s))),
    ("shell-chat-group", |s| {
        let on = shell_chat(s);
        chat_group(s, on)
    }),
    ("shell-chat-live", |s| {
        let on = shell_chat(s);
        chat_live(s, on)
    }),
    ("shell-chat-draft", |s| {
        let on = shell_chat(s);
        chat_draft(s, on)
    }),
    ("shell-chat-waiting", |s| {
        let on = shell_chat(s);
        chat_waiting(s, on)
    }),
    ("shell-update", shell_update),
    ("shell-palette", shell_palette),
    ("shell-palette-typed", shell_palette_typed),
    ("shell-picker", shell_picker),
    ("shell-picker-earlier", shell_picker_earlier),
    ("shell-space-picker", shell_space_picker),
    ("shell-space-picker-typed", shell_space_picker_typed),
    ("shell-new-space", shell_new_space),
    ("shell-new-space-typed", shell_new_space_typed),
    ("shell-pr-finder", shell_pr_finder),
    ("shell-pr-finder-typed", shell_pr_finder_typed),
    ("shell-prompt", shell_prompt),
    ("shell-confirm", shell_confirm),
    ("shell-tab-menu", shell_tab_menu),
    ("shell-terminal-menu", shell_terminal_menu),
    ("shell-settings", shell_settings),
    ("shell-machine-filter", shell_machine_filter),
    ("shell-review-on", shell_review_on),
    ("shell-machines", shell_machines),
    ("shell-machine-add", shell_machine_add),
    ("shell-machine-address", shell_machine_address),
    ("shell-machine-address-failed", shell_machine_address_failed),
    ("shell-find", shell_find),
    ("shell-copy-mode", shell_copy_mode),
    ("shell-which-key", shell_which_key),
    ("shell-which-key-held", shell_which_key_held),
];

fn shell(s: &mut State) {
    s.connect(Box::new(fixtures::demo_core()));
    s.settle();
}

fn shell_one_pane(s: &mut State) {
    let doc = serde_json::json!({"spaces": [{
        "id": "sp-1", "name": "solo", "folder": "/tmp",
        "tabs": [fixtures::tab("tb-1", "colors", fixtures::split("tb-1", "row", vec![fixtures::pane("pn-1", "t1")]))],
    }]});
    let fake = Fake::new(
        doc,
        vec![fixtures::terminal("t1", fixtures::COLS, fixtures::ROWS)],
    );
    fake.core()
        .screens
        .insert("t1".into(), COLORS.bytes.to_vec());
    s.connect(Box::new(fake));
    s.settle();
}

fn shell_no_spaces(s: &mut State) {
    s.connect(Box::new(Fake::new(
        serde_json::json!({"spaces": []}),
        Vec::new(),
    )));
    s.settle();
}

fn shell_connecting(s: &mut State) {
    s.connect(Box::new(Offline));
}

fn shell_core_down(s: &mut State) {
    s.connect(Box::new(Offline));
    s.status = Status::Down("hc connect: no core is running".into());
}

fn shell_keys_help(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::Open(model::Popup::Help));
    s.popup_field.text = "pane".into();
    s.step(
        0.0,
        model::Action::Popup(model::PopupAction::Query("pane".into())),
    );
}

fn shell_not_yet(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::App(model::AppCommand::Hide));
}

fn shell_tabs(s: &mut State) {
    s.connect(Box::new(fixtures::tab_strip_core()));
    s.settle();
    s.step(0.0, model::Action::PaneZoom);
    s.settle();
}

fn shell_many_tabs(s: &mut State) {
    s.connect(Box::new(fixtures::many_tabs_core()));
    s.settle();
    s.step(0.0, model::Action::ShowTab("tb-20".into()));
    s.settle();
}

fn shell_agents(s: &mut State) {
    let now = crate::state::wall_ms();
    let minutes = |m: u64| now - m * 60_000;
    let fake = fixtures::agents_core();
    for (address, at) in [
        ("t10", minutes(12)),
        ("t11", minutes(3)),
        ("t12", minutes(120)),
        ("t13", minutes(25)),
        ("t14", minutes(40)),
        ("t15", minutes(3 * 24 * 60)),
    ] {
        if let Some(t) = fake.core().terminals.get_mut(address) {
            t.status_ms = Some(at);
        }
    }
    s.connect(Box::new(fake));
    s.settle();
    s.step(0.0, model::Action::FocusAgent("t13".into()));
    s.settle();
}

fn shell_agents_tree(s: &mut State) {
    s.connect(Box::new(fixtures::agents_tree_core()));
    s.settle();
    s.step(0.0, model::Action::FocusAgent("t13".into()));
    s.settle();
}

fn shell_agents_chief(s: &mut State) {
    let fake = fixtures::agents_core();
    let mut chief = fixtures::pi(
        "t15",
        herdr_proto::StatusState::Idle,
        "π - Chief of Staff - notes",
        serde_json::json!({}),
    );
    chief
        .labels
        .insert(model::agents::CHIEF_LABEL.into(), "1".into());
    fake.update(chief);
    s.connect(Box::new(fake));
    s.settle();
    s.step(0.0, model::Action::FocusAgent("t15".into()));
    s.settle();
}

fn shell_agents_grouped(s: &mut State) {
    s.set_sort(model::agents::Sort::Grouped);
    shell_agents(s);
}

fn shell_sort_menu(s: &mut State) {
    shell_agents(s);
    s.step(0.0, model::Action::Open(model::Popup::SortMenu));
    s.settle();
}

fn shell_alerts(s: &mut State) {
    let fake = fixtures::agents_core();
    s.connect(Box::new(fake.clone()));
    s.settle();
    for (address, state, turn) in [
        ("t12", herdr_proto::StatusState::Blocked, 0),
        ("t10", herdr_proto::StatusState::Idle, 1),
    ] {
        let mut t = fake.core().terminals[address].clone();
        if let Some(status) = t.status.as_mut() {
            status.state = state;
        }
        t.turn = turn;
        fake.update(t);
        s.settle();
    }
}

fn shell_questions(s: &mut State) {
    let fake = fixtures::agents_core();
    s.connect(Box::new(fake.clone()));
    s.settle();
    let t12 = fake.core().terminals["t12"].clone();
    fake.update(fixtures::asking(
        &t12,
        &[
            ("q1", "Merge #21 before the release cut?"),
            ("q2", "Drop the flaky macOS job?"),
        ],
    ));
    s.settle();
}

const QUESTION_CONTEXT: &str = "Worker 047 reports **#21** (the sidebar rows) is green on CI but its branch is 14 commits behind `main`, and the release cut is tomorrow at 10:00.

What I verified:
- CI on #21 passed on macOS and Linux (run 8812).
- A rebase onto `main` conflicts in `view/sidebar.rs` only; I read both sides and the fix is mechanical.

| Job | Runs | Failed |
| --- | ---: | ---: |
| macOS | 12 | 0 |
| Linux | 12 | 0 |

What I haven't verified: whether the e2e scenarios still pass after the rebase.

It needs you because merging before the cut changes what ships tomorrow.

Ways forward:
1. Rebase, rerun CI, merge before the cut. *My recommendation.*
2. Leave #21 for the next release.";

fn questions_fake(s: &mut State) -> Fake {
    let fake = fixtures::agents_core();
    fixtures::question_contexts(
        &fake,
        &[
            ("o1", "q1", QUESTION_CONTEXT),
            (
                "o1",
                "q2",
                "The macOS job failed 3 times this week, each on the same flaky test.",
            ),
        ],
    );
    s.connect(Box::new(fake.clone()));
    s.settle();
    let t12 = fake.core().terminals["t12"].clone();
    fake.update(fixtures::asking(
        &t12,
        &[
            ("q1", "Merge #21 before the release cut?"),
            ("q2", "Drop the flaky macOS job?"),
        ],
    ));
    s.settle();
    fake
}

fn shell_questions_popup(s: &mut State) {
    questions_fake(s);
    s.step(0.0, model::Action::Open(model::Popup::Questions));
    s.settle();
    s.step(0.0, model::Action::Popup(model::PopupAction::Down));
    s.step(
        0.0,
        model::Action::Popup(model::PopupAction::Query("Not yet".into())),
    );
    s.step(0.0, model::Action::Popup(model::PopupAction::Up));
    s.settle();
}

fn shell_questions_withdrawn(s: &mut State) {
    let fake = questions_fake(s);
    fixtures::exec_answers(
        &fake,
        &["pi-questions", "get", "o1", "q1"],
        0,
        r#"{"id":"q1","state":"withdrawn","reason":"Worker 047 merged it after CI passed, so it no longer needs you."}"#,
    );
    s.step(0.0, model::Action::Open(model::Popup::Questions));
    s.answer = rune::TextEdit::new("Yes, rebase first");
    s.step(
        0.0,
        model::Action::Popup(model::PopupAction::Query("Yes, rebase first".into())),
    );
    s.settle();
    let t12 = fake.core().terminals["t12"].clone();
    fake.update(fixtures::asking(
        &t12,
        &[("q2", "Drop the flaky macOS job?")],
    ));
    s.settle();
}

fn shell_questions_copy(s: &mut State) {
    questions_fake(s);
    s.step(0.0, model::Action::Open(model::Popup::Questions));
    s.settle();
    s.step(0.0, model::Action::CopyMode);
    for key in ["g", "g", "w", "w", "v", "j", "e"] {
        let chord = model::Chord::parse(key).expect("a key");
        s.step(0.0, model::Event::key(chord, false));
    }
    s.settle();
}

fn shell_questions_none(s: &mut State) {
    s.connect(Box::new(fixtures::agents_core()));
    s.settle();
    s.step(0.0, model::Action::Open(model::Popup::Questions));
    s.settle();
}

fn shell_picture(s: &mut State) {
    let fake = fixtures::agents_core();
    s.connect(Box::new(fake.clone()));
    s.settle();
    let Some(address) = s.model.focused_terminal().map(str::to_owned) else {
        return;
    };
    let claim = s.model.window_id().to_owned();
    let mut t = fake.core().terminals[&address].clone();
    t.labels.insert(herdr_shared::labels::OWNER.into(), claim);
    fake.update(t);
    s.settle();
    let chart = fixtures::chart(1600, 1000, [122, 162, 247]);
    fixtures::open_pictures(&fake, &address, "n1", 0, &[("/tmp/chart.png", chart)]);
    s.settle();
}

fn mobile_chat(s: &mut State) -> Chatting {
    use crate::mobile::{AppKey, Device, Machines, Mobile};
    let mut config = s.config.clone();
    config.settings.zoom = 1.0;
    s.configure(config);
    let mut machines = Machines::default();
    let _ = machines.add("MacBook", "eli@macbook");
    machines.last = Some("MacBook".into());
    s.set_mobile(Mobile::new(Device::Phone, machines, AppKey::default()));
    s.sidebar.hidden = true;
    shell_chat(s)
}

/// On a Pi's chat, with the core that answers for it.
type Chatting = (Fake, model::chat::Key);

fn shell_chat(s: &mut State) -> Chatting {
    let fake = fixtures::chat_core();
    s.connect(Box::new(fake.clone()));
    s.settle();
    let show = model::chat::Event::Show {
        terminal: "t1".into(),
        chat: true,
    };
    s.step(0.0, model::Event::Chat(show));
    s.settle();
    let first = serde_json::json!({
        "a": null, "h": "21", "i": fixtures::chat_items(), "t": {"v": "1", "now": 0},
    });
    fake.feed_says("new?n=5", crate::link::packed(&first));
    s.settle();
    let key = s.model.chat_offered("t1").expect("a chat");
    (fake, key)
}

fn chat_group(s: &mut State, (fake, key): Chatting) {
    let open = model::chat::Event::Group(key, "17.0".into());
    s.step(0.0, model::Event::Chat(open));
    s.settle();
    let call = |id: &str, tool: &str, text: &str, output: &str| serde_json::json!({"d": id, "k": "t", "t": tool, "x": text, "o": output});
    let mut edit = call(
        "17.1",
        "edit",
        "src/tide/parse.ts",
        "- const at = new Date(row.time)\n+ const at = fromStandardTime(row.time, station.zone)",
    );
    edit["df"] = 1.into();
    let rows = serde_json::json!({"r": [
        call("17.0", "read", "src/tide/parse.ts", ""),
        edit,
        call("17.2", "read", "src/chart/colors.ts", ""),
        call("17.3", "edit", "src/chart/colors.ts", ""),
        call("17.4", "bash", "npm test", "48 passed\n0 failed"),
        call("17.5", "bash", "npm run shot -- --dark", ""),
    ]});
    fake.feed_says("open?", crate::link::packed(&rows));
    s.settle();
}

fn chat_live(s: &mut State, (fake, _): Chatting) {
    let text = "The widget had its own copy of the parser, so the fix never reached it. I’ve moved both to one file, and the widget now shows";
    let live = serde_json::json!({
        "h": "31",
        "a": "21.0",
        "i": [
            {"d": "30", "k": "u", "x": "Good. Fix the widget too."},
            {"d": "31.0", "k": "g", "r": 3, "e": 1},
        ],
        "l": {"m": "9", "p": [{"b": 0, "o": 0, "n": model::chat::conversation::units(text), "x": text}]},
        "t": {"v": "2", "now": 108_000, "w": 0},
    });
    fake.feed_says("new?h=21", crate::link::packed(&live));
    s.settle();
}

fn chat_draft(s: &mut State, (_, key): Chatting) {
    let files = [
        ("IMG_0042.png", fixtures::chart(380, 240, [122, 162, 247])),
        ("stations.csv", b"a,b".to_vec()),
    ];
    let files = files.map(|(name, data)| crate::link::Upload::Bytes {
        name: name.into(),
        data: data.into(),
    });
    s.chat_attach(&key, files.into());
    let words = "The labels at the bottom are too small to read.\nMake them like this one.";
    s.chat_edit_box(&key).insert(words);
    s.chat_wrote(&key);
    s.settle();
}

fn chat_waiting(s: &mut State, (fake, key): Chatting) {
    use model::chat::Event;
    fake.lose_connection();
    s.settle();
    for words in ["Make the labels bigger.", "Then put it on my phone."] {
        for event in [
            Event::Draft(key.clone(), words.into()),
            Event::Send(key.clone()),
        ] {
            s.step(0.0, model::Event::Chat(event));
        }
    }
    s.settle();
}

fn shell_update(s: &mut State) {
    shell_agents(s);
    s.updates.ready = crate::update::Version::parse("0.2.0");
}

fn shell_agent_jump(s: &mut State) {
    shell_agents(s);
    s.step(0.0, model::Action::Open(model::Popup::AgentJump));
    s.settle();
}

fn shell_peek(s: &mut State) {
    shell_agents(s);
    s.step(0.0, model::Action::Peek("t20".into()));
    s.settle();
}

fn shell_peek_find(s: &mut State) {
    shell_peek(s);
    s.step(0.0, model::Action::Terminal(model::TerminalAction::Search));
    s.search("t20", "sidebar");
    if let Some(viewer) = s.viewers.get("t20") {
        viewer.terminal.find_next(false);
    }
    s.settle();
}

fn shell_peek_menu(s: &mut State) {
    shell_peek(s);
    s.menu_at = Some((560.0, 300.0));
    s.step(0.0, model::Action::PeekMenu);
}

fn shell_agents_empty(s: &mut State) {
    shell(s);
}

fn busy(s: &mut State) {
    s.connect(Box::new(fixtures::busy_core()));
    s.settle();
}

fn type_in(s: &mut State, text: &str) {
    s.popup_field = rune::TextEdit::new(text);
    s.step(
        0.0,
        model::Action::Popup(model::PopupAction::Query(text.into())),
    );
}

fn shell_palette(s: &mut State) {
    shell(s);
    s.step(
        0.0,
        model::Action::FromPalette(Box::new(model::Action::PaneZoom)),
    );
    s.step(
        0.0,
        model::Action::FromPalette(Box::new(model::Action::PaneZoom)),
    );
    s.step(0.0, model::Action::Open(model::Popup::Palette));
}

fn shell_palette_typed(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::Open(model::Popup::Palette));
    type_in(s, "split");
}

fn shell_picker(s: &mut State) {
    busy(s);
    s.step(0.0, model::Action::Open(model::Popup::Picker));
}

fn shell_picker_earlier(s: &mut State) {
    busy(s);
    s.step(0.0, model::Action::Open(model::Popup::Picker));
    s.step(0.0, model::Event::PopupCursor(5));
    s.step(0.0, model::Action::Popup(model::PopupAction::Choose));
}

fn shell_space_picker(s: &mut State) {
    busy(s);
    s.step(0.0, model::Action::Open(model::Popup::SpacePicker));
}

fn shell_space_picker_typed(s: &mut State) {
    busy(s);
    s.step(0.0, model::Action::Open(model::Popup::SpacePicker));
    type_in(s, "re");
}

fn shell_new_space(s: &mut State) {
    s.connect(Box::new(fixtures::folders_core()));
    s.settle();
    s.step(0.0, model::Action::Open(model::Popup::NewSpace));
    s.settle();
}

fn shell_new_space_typed(s: &mut State) {
    shell_new_space(s);
    type_in(s, "/code/new");
}

fn shell_pr_finder(s: &mut State) {
    s.connect(Box::new(fixtures::agents_core()));
    s.settle();
    s.step(0.0, model::Action::Open(model::Popup::PrFinder));
    s.settle();
}

fn shell_pr_finder_typed(s: &mut State) {
    shell_pr_finder(s);
    type_in(s, "22");
}

fn shell_prompt(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::TabRename);
}

fn shell_confirm(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::SpaceClose);
}

fn shell_tab_menu(s: &mut State) {
    shell(s);
    s.menu_at = Some((420.0, 30.0));
    s.step(0.0, model::Action::TabMenu("tb-work".into()));
}

fn shell_terminal_menu(s: &mut State) {
    shell(s);
    s.menu_at = Some((560.0, 220.0));
    s.step(0.0, model::Action::TerminalMenu("pn-1".into()));
}

fn shell_settings(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::Open(model::Popup::Settings));
}

fn machines(s: &mut State) {
    s.connect(Box::new(fixtures::machines_core()));
    s.settle();
}

fn shell_machine_filter(s: &mut State) {
    machines(s);
    s.set_hidden_machines(["devbox".to_owned()].into());
    s.step(0.0, model::Action::Open(model::Popup::AgentMachines));
    s.step(0.0, model::Action::Popup(model::PopupAction::Down));
    s.step(0.0, model::Action::Popup(model::PopupAction::Down));
}

fn shell_review_on(s: &mut State) {
    s.connect(Box::new(fixtures::review_core()));
    s.settle();
    s.step(0.0, model::Action::Review);
    s.step(0.0, model::Action::Open(model::Popup::ReviewOn));
    s.step(0.0, model::Action::Popup(model::PopupAction::Down));
}

fn shell_machines(s: &mut State) {
    machines(s);
    s.step(0.0, model::Action::Open(model::Popup::Machines));
}

fn shell_machine_address(s: &mut State) {
    machines(s);
    s.step(
        0.0,
        model::Action::Machine(model::machines::MachineAction::Address("devbox".into())),
    );
}

fn shell_machine_address_failed(s: &mut State) {
    let fake = fixtures::machines_core();
    fake.core().machine_fails.insert(
        "can@10.0.0.8:2222".into(),
        herdr_proto::RpcError {
            code: -32000,
            message: "cannot reach ssh://can@10.0.0.8:2222: ssh: connect to host 10.0.0.8 port \
                      2222: Connection refused"
                .into(),
            kind: herdr_proto::ErrorKind::Unreachable,
            hint: Some(
                "check that `ssh ssh://can@10.0.0.8:2222` logs in without a password prompt \
                 (keys or an agent)"
                    .into(),
            ),
            data: Default::default(),
        },
    );
    s.connect(Box::new(fake));
    s.settle();
    s.step(
        0.0,
        model::Action::Machine(model::machines::MachineAction::Address("devbox".into())),
    );
    let to = "can@10.0.0.8:2222".to_owned();
    s.step(0.0, model::Action::Popup(model::PopupAction::Query(to)));
    s.step(0.0, model::Action::Popup(model::PopupAction::Choose));
    s.settle();
}

fn shell_machine_add(s: &mut State) {
    machines(s);
    let dir = std::env::temp_dir().join(format!("herdr-frontend-scene-ssh-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let config = dir.join("config");
    let _ = std::fs::write(
        &config,
        "Host devbox
  HostName 10.0.0.7
Host box
  User eli
  HostName box.local
Host vps-eu vps
  User can
",
    );
    s.machines.ssh_config = Some(config);
    s.step(0.0, model::Action::Open(model::Popup::MachineAdd));
    s.machines.failed.insert(
        "box".into(),
        model::machines::add_failure(
            "box",
            &herdr_proto::RpcError {
                code: -32000,
                message: "Permission denied (publickey,password)".into(),
                kind: herdr_proto::ErrorKind::Unreachable,
                hint: None,
                data: Default::default(),
            },
        ),
    );
}

fn shell_find(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::FocusPane("pn-2".into()));
    s.settle();
    s.step(0.0, model::Action::Terminal(model::TerminalAction::Search));
    s.search("t2", "bg");
    if let Some(viewer) = s.viewers.get("t2") {
        viewer.terminal.find_next(false);
    }
    s.settle();
}

fn shell_copy_mode(s: &mut State) {
    shell(s);
    s.step(0.0, model::Action::FocusPane("pn-2".into()));
    s.settle();
    s.step(0.0, model::Action::CopyMode);
    for key in ["shift-h", "j", "w", "shift-v", "j", "j"] {
        let chord = model::Chord::parse(key).expect("a key");
        s.step(0.0, model::Event::key(chord, false));
    }
    s.settle();
}

fn shell_which_key(s: &mut State) {
    shell(s);
    s.step(0.0, model::Event::key(model::Chord::ctrl('g'), true));
    s.step(model::which_key::OPEN_DELAY, model::Event::Tick);
    s.settle();
}

fn shell_which_key_held(s: &mut State) {
    shell(s);
    let ctrl = model::Mods {
        ctrl: true,
        ..model::Mods::NONE
    };
    s.step(
        0.0,
        model::Event::Modifiers {
            mods: ctrl,
            terminal: true,
        },
    );
    s.step(model::which_key::OPEN_DELAY, model::Event::Tick);
    s.settle();
}

fn one(s: &mut State, fixture: &Fixture) {
    s.with_settings(Settings::fixture());
    let face = s.face(SNAP_SCALE);
    let mut pane = TerminalPane::new("pane-1", fixture.snapshot_in(&s.theme, &face));
    pane.focused = true;
    s.panes = vec![pane];
}

fn selection(s: &mut State) {
    s.with_settings(Settings::fixture());
    let mut snapshot = COLORS.snapshot(&s.theme);
    fixtures::select(&mut snapshot, 15..=17, 8, 40);
    s.panes = vec![TerminalPane::new("pane-1", snapshot)];
}

fn scrolling(s: &mut State, ahead: f32) {
    s.with_settings(Settings::fixture());
    let face = s.face(SNAP_SCALE);
    let snapshot = fixtures::scrolled_in(fixtures::COLS, fixtures::ROWS, &s.theme, &face, 40.4);
    let mut pane = TerminalPane::new("pane-1", snapshot);
    pane.focused = true;
    pane.ahead = ahead;
    s.panes = vec![pane];
}

fn panes(s: &mut State) {
    s.with_settings(Settings::fixture());
    let mut selected = COLORS.snapshot(&s.theme);
    fixtures::select(&mut selected, 15..=17, 8, 40);
    let snapshots = [
        NVIM_SPLITS.snapshot(&s.theme),
        BOXES.snapshot(&s.theme),
        COLORS.snapshot(&s.theme),
        selected,
    ];
    s.panes = snapshots
        .into_iter()
        .enumerate()
        .map(|(i, snapshot)| {
            let mut pane = TerminalPane::new(format!("pane-{}", i + 1), snapshot);
            pane.focused = i == 0;
            pane
        })
        .collect();
}

fn screen_file(s: &mut State) {
    match fixtures::screen_settings() {
        Ok(Some(settings)) => s.configure(crate::config::Config::with_fonts(settings)),
        Ok(None) => s.with_settings(Settings::fixture()),
        Err(e) => {
            eprintln!("screen-file: {e}");
            s.with_settings(Settings::fixture());
        }
    }
    let (bytes, cols, rows) = fixtures::screen_file().unwrap_or_default();
    let (cols, rows) = if cols == 0 {
        (fixtures::COLS, fixtures::ROWS)
    } else {
        (cols, rows)
    };
    let face = s.face(SNAP_SCALE);
    let snapshot = fixtures::replay_in(&bytes, cols, rows, &s.theme, &face);
    let mut pane = TerminalPane::new("pane-1", snapshot);
    pane.focused = true;
    s.panes = vec![pane];
}
