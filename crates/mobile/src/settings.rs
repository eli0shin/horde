use std::path::{Path, PathBuf};

use herdr_frontend::State;
use herdr_frontend::config::fonts::files;
use herdr_frontend::mobile::machines::{Machine, SSH_PORT};
use herdr_frontend::mobile::{Line, Settings};
use serde::{Deserialize, Serialize};

use crate::Session;
use crate::log::{Log, Shown, heading};

const ENTRIES: usize = 200;

const MACHINES_FOOTER: &str = if cfg!(target_os = "android") {
    "Tap a machine to connect to it."
} else {
    "Tap a machine to connect to it. Swipe to delete one."
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Act {
    OpenFont,
    OpenMachines,
    OpenLogs,
    OpenLog(String),
    ShareLog(Option<String>),
    PickFont(String),
    AddFontFiles,
    FinishedNotifications(bool),
    ChatView(bool),
    CopyKey,
    CopySetup,
    Connect(String),
    Delete(String),
    Edit(String),
    Add,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Kind {
    Plain,
    Value(String),
    Subtitle(String),
    Field { placeholder: String, text: String },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Accessory {
    None,
    Disclosure,
    Check,
    Info,
    Stepper { value: f64 },
    Switch { on: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub title: String,
    pub kind: Kind,
    pub accessory: Accessory,
    pub action: bool,
    pub destructive: bool,
    pub dot: Option<Dot>,
    pub select: Option<Act>,
    pub info: Option<Act>,
    pub delete: Option<Act>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dot {
    Up,
    Connecting,
    Down,
}

impl Row {
    fn new(title: impl Into<String>, kind: Kind) -> Row {
        Row {
            title: title.into(),
            kind,
            accessory: Accessory::None,
            action: false,
            destructive: false,
            dot: None,
            select: None,
            info: None,
            delete: None,
        }
    }

    fn action(title: impl Into<String>, act: Act) -> Row {
        Row {
            action: true,
            select: Some(act),
            ..Row::new(title, Kind::Plain)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Section {
    pub header: Option<String>,
    pub footer: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Page {
    Settings,
    Font,
    Machines,
    Form(Option<Machine>),
    Logs,
    Log(String),
}

impl Page {
    pub fn title(&self) -> &str {
        match self {
            Page::Settings => "Settings",
            Page::Font => "Font",
            Page::Machines => "Machines",
            Page::Form(None) => "Add Machine",
            Page::Form(Some(_)) => "Edit Machine",
            Page::Logs => "Logs",
            Page::Log(machine) => machine,
        }
    }

    pub fn save_label(&self) -> Option<&'static str> {
        match self {
            Page::Form(None) => Some("Add"),
            Page::Form(Some(_)) => Some("Save"),
            _ => None,
        }
    }
}

pub const SIZE_MIN: f64 = herdr_frontend::mobile::FONT_MIN as f64;
pub const SIZE_MAX: f64 = herdr_frontend::mobile::FONT_MAX as f64;
pub const SIZE_STEP: f64 = 0.5;

fn log_sections(log: &Log, machine: Option<&str>) -> Vec<Section> {
    let share = match machine {
        None => "Share Logs…",
        Some(_) => "Share Log…",
    };
    let mut sections = vec![Section {
        rows: vec![Row::action(
            share,
            Act::ShareLog(machine.map(str::to_owned)),
        )],
        ..Section::default()
    }];
    let mut day = String::new();
    for entry in log.shown(machine, ENTRIES) {
        if entry.day != day {
            day.clone_from(&entry.day);
            sections.push(Section {
                header: Some(heading(&day)),
                ..Section::default()
            });
        }
        if let Some(section) = sections.last_mut() {
            section.rows.push(entry_row(entry));
        }
    }
    sections
}

fn entry_row(entry: Shown) -> Row {
    let (mut title, mut line) = (entry.what, entry.first);
    if entry.times > 1 {
        title.push_str(&format!(", {} times", entry.times));
        line.push_str(&format!(" – {}", entry.last));
    }
    if !entry.detail.is_empty() {
        line.push_str(&format!(" · {}", entry.detail));
    }
    Row::new(title, Kind::Subtitle(line))
}

pub fn sections(page: &Page, s: &Settings, log: &Log) -> Vec<Section> {
    match page {
        Page::Logs => log_sections(log, None),
        Page::Log(machine) => log_sections(log, Some(machine)),
        Page::Settings => vec![
            Section {
                header: Some("Terminal".into()),
                footer: Some("Pinch a terminal to change its font size too.".into()),
                rows: vec![
                    Row {
                        accessory: Accessory::Disclosure,
                        select: Some(Act::OpenFont),
                        ..Row::new("Font", Kind::Value(s.font.clone()))
                    },
                    Row {
                        accessory: Accessory::Stepper {
                            value: f64::from(s.size),
                        },
                        ..Row::new("Font Size", Kind::Value(format!("{} pt", short(s.size))))
                    },
                ],
            },
            Section {
                header: Some("Notifications".into()),
                footer: Some("Agents that need you, questions and errors show either way.".into()),
                rows: vec![Row {
                    accessory: Accessory::Switch {
                        on: s.finished_notifications,
                    },
                    select: Some(Act::FinishedNotifications(!s.finished_notifications)),
                    ..Row::new("Agent Finished", Kind::Plain)
                }],
            },
            Section {
                header: None,
                footer: None,
                rows: vec![Row {
                    accessory: Accessory::Disclosure,
                    select: Some(Act::OpenMachines),
                    ..Row::new(
                        "Machines",
                        Kind::Value(s.connected.clone().unwrap_or_default()),
                    )
                }],
            },
            Section {
                rows: vec![Row {
                    accessory: Accessory::Disclosure,
                    select: Some(Act::OpenLogs),
                    ..Row::new("Logs", Kind::Plain)
                }],
                ..Section::default()
            },
            Section {
                header: Some("Experimental".into()),
                footer: Some(
                    "Shows a Pi session as a chat, kept on this device to read without a \
                     connection. Its Pi needs Horde's chat extension."
                        .into(),
                ),
                rows: vec![Row {
                    accessory: Accessory::Switch { on: s.chat_view },
                    select: Some(Act::ChatView(!s.chat_view)),
                    ..Row::new("Chat View", Kind::Plain)
                }],
            },
        ],
        Page::Font => vec![
            Section {
                header: None,
                footer: None,
                rows: s
                    .fonts
                    .iter()
                    .map(|f| Row {
                        accessory: if *f == s.font {
                            Accessory::Check
                        } else {
                            Accessory::None
                        },
                        select: Some(Act::PickFont(f.clone())),
                        ..Row::new(f.clone(), Kind::Plain)
                    })
                    .collect(),
            },
            Section {
                header: None,
                footer: Some(
                    "Pick a font's files in Files: its regular, bold and italic faces. They're \
                     copied into the app."
                        .into(),
                ),
                rows: vec![Row::action("Add from Files…", Act::AddFontFiles)],
            },
        ],
        Page::Machines => {
            let mut sections = vec![Section {
                header: None,
                footer: Some(MACHINES_FOOTER.into()),
                rows: s
                    .machines
                    .iter()
                    .map(|m| {
                        let line = if m.status.is_empty() {
                            m.destination.clone()
                        } else {
                            format!("{} · {}", m.destination, m.status)
                        };
                        let dot = match m.line {
                            Line::Up => Dot::Up,
                            Line::Connecting => Dot::Connecting,
                            Line::Down => Dot::Down,
                        };
                        Row {
                            accessory: Accessory::Info,
                            dot: Some(dot),
                            select: Some(Act::Connect(m.name.clone())),
                            info: Some(Act::Edit(m.name.clone())),
                            delete: Some(Act::Delete(m.name.clone())),
                            ..Row::new(m.name.clone(), Kind::Subtitle(line))
                        }
                    })
                    .collect(),
            }];
            sections.push(Section {
                header: None,
                footer: None,
                rows: vec![Row::action("Add Machine", Act::Add)],
            });
            if let Some(relay) = s.connected.as_ref().filter(|_| !s.relayed.is_empty()) {
                sections.push(Section {
                    header: Some(format!("Through {relay}")),
                    footer: Some(format!(
                        "The machines {relay} has added show through its core."
                    )),
                    rows: s
                        .relayed
                        .iter()
                        .map(|(name, up)| Row {
                            dot: Some(if *up { Dot::Up } else { Dot::Down }),
                            ..Row::new(name.clone(), Kind::Subtitle(format!("relayed by {relay}")))
                        })
                        .collect(),
                });
            }
            sections.push(Section {
                header: Some("This Device".into()),
                footer: Some(
                    "Run the setup command once on a machine to let this device in: it adds this \
                     device's SSH key to ~/.ssh/authorized_keys there."
                        .into(),
                ),
                rows: vec![
                    Row::action("Copy Setup Command", Act::CopySetup),
                    Row::action("Copy Public Key", Act::CopyKey),
                ],
            });
            sections
        }
        Page::Form(machine) => {
            let (user, host, port) =
                machine
                    .as_ref()
                    .map_or((String::new(), String::new(), String::new()), |m| {
                        (
                            m.user.clone(),
                            m.host.clone(),
                            if m.port == SSH_PORT {
                                String::new()
                            } else {
                                m.port.to_string()
                            },
                        )
                    });
            let field = |title: &str, placeholder: &str, text: String| {
                Row::new(
                    title,
                    Kind::Field {
                        placeholder: placeholder.into(),
                        text,
                    },
                )
            };
            let mut sections = vec![Section {
                header: None,
                footer: Some(
                    "The app reaches the machine over SSH with its own key, and runs hc connect \
                     there."
                        .into(),
                ),
                rows: vec![
                    field(
                        "Name",
                        "MacBook",
                        machine.as_ref().map(|m| m.name.clone()).unwrap_or_default(),
                    ),
                    field("User", "eli", user),
                    field("Host", "macbook.local", host),
                    field("Port", "22", port),
                ],
            }];
            if let Some(m) = machine {
                sections.push(Section {
                    rows: vec![Row {
                        accessory: Accessory::Disclosure,
                        select: Some(Act::OpenLog(m.name.clone())),
                        ..Row::new("Connection Log", Kind::Plain)
                    }],
                    ..Section::default()
                });
                sections.push(Section {
                    header: None,
                    footer: None,
                    rows: vec![Row {
                        destructive: true,
                        ..Row::action("Delete Machine", Act::Delete(m.name.clone()))
                    }],
                });
            }
            sections
        }
    }
}

fn short(size: f32) -> String {
    if size.fract() == 0.0 {
        format!("{size:.0}")
    } else {
        format!("{size:.1}")
    }
}

pub fn opens(act: &Act, s: &State) -> Option<Page> {
    match act {
        Act::OpenFont => Some(Page::Font),
        Act::OpenMachines => Some(Page::Machines),
        Act::OpenLogs => Some(Page::Logs),
        Act::OpenLog(name) => Some(Page::Log(name.clone())),
        Act::Add => Some(Page::Form(None)),
        Act::Edit(name) => Some(Page::Form(Some(s.mobile()?.machines.get(name)?.clone()))),
        _ => None,
    }
}

pub fn carry_out(act: &Act, s: &mut State) -> Option<String> {
    match act {
        Act::PickFont(family) => s.mobile_font(Some(family.clone())),
        Act::FinishedNotifications(on) => s.mobile_finished_notifications(*on),
        Act::ChatView(on) => s.mobile_chat_view(*on),
        Act::CopyKey => return Some(s.mobile()?.key.public.clone()),
        Act::CopySetup => return Some(s.mobile()?.key.authorize.clone()),
        Act::Connect(name) => {
            if let Some(mobile) = s.mobile.as_mut() {
                mobile.connect(name);
            }
            s.mobile_save_machines();
        }
        _ => {}
    }
    None
}

impl Session {
    pub fn save_machine(
        &mut self,
        s: &mut State,
        old: Option<&str>,
        fields: &[String],
    ) -> Result<Option<Machine>, String> {
        let (name, destination) = destination(fields);
        let saved = match old {
            None => s.mobile_add_machine(&name, &destination),
            Some(old) => s.mobile_edit_machine(old, &name, &destination),
        }?;
        if let Some(old) = old {
            self.boot.log.renamed(old, &saved.name);
        }
        let Some(connected) = self
            .connection
            .as_mut()
            .map(|c| &mut c.machine)
            .filter(|m| Some(m.name.as_str()) == old)
        else {
            return Ok(None);
        };
        if (&connected.user, &connected.host, connected.port)
            == (&saved.user, &saved.host, saved.port)
        {
            connected.name = saved.name;
            return Ok(None);
        }
        connected.name.clone_from(&saved.name);
        Ok(Some(saved))
    }

    pub fn delete_machine(&mut self, s: &mut State, name: &str) -> bool {
        s.mobile_remove_machine(name);
        self.connection
            .as_ref()
            .is_some_and(|c| c.machine.name == name)
    }
}

pub fn import_fonts(picked: &[PathBuf], folder: &Path) -> Option<String> {
    let mut family = None;
    for path in picked {
        if let Some(copied) = import(path, folder) {
            family = family.or_else(|| files::family_of(&copied));
        }
    }
    family
}

fn import(from: &Path, folder: &Path) -> Option<PathBuf> {
    if !files::is_font_file(from) {
        return None;
    }
    std::fs::create_dir_all(folder).ok()?;
    let to = folder.join(from.file_name()?);
    match std::fs::copy(from, &to) {
        Ok(_) => Some(to),
        Err(e) => {
            eprintln!("horde: can't import {}: {e}", from.display());
            None
        }
    }
}

pub fn destination(fields: &[String]) -> (String, String) {
    let get = |i: usize| {
        fields
            .get(i)
            .map(|f| f.trim().to_owned())
            .unwrap_or_default()
    };
    let (name, user, host, port) = (get(0), get(1), get(2), get(3));
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    let destination = if port.is_empty() {
        format!("{user}@{host}")
    } else {
        format!("{user}@{host}:{port}")
    };
    (name, destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use herdr_frontend::mobile::{AppKey, MachineRow};

    fn settings() -> Settings {
        Settings {
            font: "SF Mono".into(),
            size: 12.5,
            fonts: vec!["Operator Mono".into(), "SF Mono".into()],
            finished_notifications: true,
            chat_view: false,
            machines: vec![
                MachineRow {
                    name: "MacBook".into(),
                    destination: "eli@macbookpro".into(),
                    connected: true,
                    status: "Connected".into(),
                    line: Line::Up,
                },
                MachineRow {
                    name: "devbox".into(),
                    destination: "eli@devbox:2222".into(),
                    connected: false,
                    status: String::new(),
                    line: Line::Down,
                },
            ],
            connected: Some("MacBook".into()),
            relayed: vec![("omarchy".into(), false)],
            key: AppKey::default(),
        }
    }

    fn log() -> Log {
        let folder = std::env::temp_dir().join("horde-no-log");
        Log::open(folder, "a phone", "iOS 27.2")
    }

    fn titles(sections: &[Section]) -> Vec<Vec<String>> {
        sections
            .iter()
            .map(|s| s.rows.iter().map(|r| r.title.clone()).collect())
            .collect()
    }

    #[test]
    fn the_settings_page_has_font_its_size_notifications_and_machines() {
        let page = sections(&Page::Settings, &settings(), &log());
        assert_eq!(
            titles(&page),
            [
                vec!["Font", "Font Size"],
                vec!["Agent Finished"],
                vec!["Machines"],
                vec!["Logs"],
                vec!["Chat View"]
            ]
        );
        assert_eq!(page[0].rows[0].kind, Kind::Value("SF Mono".into()));
        assert_eq!(page[0].rows[0].select, Some(Act::OpenFont));
        assert_eq!(page[0].rows[1].kind, Kind::Value("12.5 pt".into()));
        assert_eq!(
            page[0].rows[1].accessory,
            Accessory::Stepper { value: 12.5 }
        );
        assert_eq!(page[2].rows[0].kind, Kind::Value("MacBook".into()));
    }

    #[test]
    fn the_finished_notifications_switch_turns_them_off_and_on_and_is_kept() {
        use herdr_frontend::mobile::Device;

        let folder = Folder::new("finished");
        let start = || {
            let boot = crate::boot::Boot::new(&folder.0, Device::Phone, "a phone", "iOS 27.2");
            Session::start(boot).2
        };
        let switch = |s: &State| {
            let page = sections(&Page::Settings, &s.mobile_settings().unwrap(), &log());
            let row = page[1].rows[0].clone();
            (row.accessory, row.select.unwrap())
        };
        let mut state = start();
        for on in [true, false] {
            let (accessory, act) = switch(&state);
            assert_eq!(accessory, Accessory::Switch { on });
            assert_eq!(act, Act::FinishedNotifications(!on));
            carry_out(&act, &mut state);
            assert_eq!(state.config.settings.finished_notifications, !on);
            assert_eq!(start().config.settings.finished_notifications, !on);
        }
        assert_eq!(switch(&state).0, Accessory::Switch { on: true });
    }

    #[test]
    fn the_chat_view_is_off_until_its_switch_turns_it_on() {
        use herdr_frontend::mobile::Device;

        let folder = Folder::new("chat-view");
        let start = || {
            let boot = crate::boot::Boot::new(&folder.0, Device::Phone, "a phone", "iOS 27.2");
            Session::start(boot).2
        };
        let mut state = start();
        assert!(!state.model.chats());
        for on in [true, false] {
            let page = sections(&Page::Settings, &state.mobile_settings().unwrap(), &log());
            let row = &page.last().unwrap().rows[0];
            assert_eq!(row.accessory, Accessory::Switch { on: !on });
            assert_eq!(row.select, Some(Act::ChatView(on)));
            carry_out(&Act::ChatView(on), &mut state);
            assert_eq!(state.model.chats(), on);
            assert_eq!(start().model.chats(), on, "kept");
        }
    }

    #[test]
    fn the_font_page_checks_the_font_in_use_and_adds_from_files() {
        let page = sections(&Page::Font, &settings(), &log());
        assert_eq!(
            titles(&page),
            [vec!["Operator Mono", "SF Mono"], vec!["Add from Files…"]]
        );
        assert_eq!(page[0].rows[1].accessory, Accessory::Check);
        assert_eq!(
            page[0].rows[0].select,
            Some(Act::PickFont("Operator Mono".into()))
        );
        assert!(page[1].rows[0].action);
    }

    #[test]
    fn the_machines_page_connects_edits_deletes_and_adds_and_lists_what_the_core_relays() {
        let page = sections(&Page::Machines, &settings(), &log());
        assert_eq!(
            titles(&page),
            [
                vec!["MacBook", "devbox"],
                vec!["Add Machine"],
                vec!["omarchy"],
                vec!["Copy Setup Command", "Copy Public Key"],
            ]
        );
        let mac = &page[0].rows[0];
        assert_eq!(
            mac.kind,
            Kind::Subtitle("eli@macbookpro · Connected".into())
        );
        assert_eq!(mac.dot, Some(Dot::Up));
        assert_eq!(mac.select, Some(Act::Connect("MacBook".into())));
        assert_eq!(mac.info, Some(Act::Edit("MacBook".into())));
        assert_eq!(mac.delete, Some(Act::Delete("MacBook".into())));
        assert_eq!(page[0].rows[1].dot, Some(Dot::Down));
        assert_eq!(page[2].header.as_deref(), Some("Through MacBook"));
        assert!(
            page[2].rows[0].select.is_none(),
            "relayed machines aren't added here"
        );
    }

    #[test]
    fn a_log_has_a_heading_for_each_day_and_its_newest_entry_first() {
        let folder = Folder::new("log-page");
        let old = "2001-02-03 04:05:06.000 -05:00\tomarchy\tConnected to omarchy\t\n";
        std::fs::write(folder.0.join("horde.log"), old).unwrap();
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        for _ in 0..3 {
            log.machine("omarchy", "Couldn't connect to omarchy", "no answer");
        }
        log.machine("devbox", "Connected to devbox", "eli@devbox");
        log.app("Horde went to the background", "");
        let page = sections(&Page::Logs, &settings(), &log);
        assert_eq!(
            titles(&page),
            [
                vec!["Share Logs…"],
                vec![
                    "Horde went to the background",
                    "Connected to devbox",
                    "Couldn't connect to omarchy, 3 times"
                ],
                vec!["Connected to omarchy"]
            ]
        );
        assert_eq!(page[1].header.as_deref(), Some("Today"));
        assert_eq!(page[2].header.as_deref(), Some("February 3"));
        assert_eq!(page[2].rows[0].kind, Kind::Subtitle("04:05:06".into()));
        let Kind::Subtitle(line) = &page[1].rows[1].kind else {
            panic!("{:?}", page[1].rows[1]);
        };
        assert!(line.ends_with(" · eli@devbox"), "{line}");
        assert!(page[1].rows.iter().all(|row| row.select.is_none()));

        let page = Page::Log("devbox".into());
        assert_eq!(page.title(), "devbox");
        let page = sections(&page, &settings(), &log);
        assert_eq!(
            titles(&page),
            [
                vec!["Share Log…"],
                vec!["Horde went to the background", "Connected to devbox"]
            ]
        );
        let share = Act::ShareLog(Some("devbox".into()));
        assert_eq!(page[0].rows[0].select, Some(share));
    }

    #[test]
    fn the_form_edits_every_part_of_a_machine_and_deletes_it() {
        let machine = Machine {
            name: "devbox".into(),
            host: "devbox".into(),
            port: 2222,
            user: "eli".into(),
            host_key: None,
            command: None,
        };
        let page = sections(&Page::Form(Some(machine)), &settings(), &log());
        assert_eq!(
            titles(&page),
            [
                vec!["Name", "User", "Host", "Port"],
                vec!["Connection Log"],
                vec!["Delete Machine"]
            ]
        );
        let text = |i: usize| match &page[0].rows[i].kind {
            Kind::Field { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (text(0), text(1), text(2), text(3)),
            (
                "devbox".into(),
                "eli".into(),
                "devbox".into(),
                "2222".into()
            )
        );
        assert_eq!(page[1].rows[0].select, Some(Act::OpenLog("devbox".into())));
        assert!(page[2].rows[0].destructive);
        assert_eq!(sections(&Page::Form(None), &settings(), &log()).len(), 1);
    }

    #[test]
    fn the_forms_fields_make_a_destination() {
        let f = |v: &[&str]| destination(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(
            f(&["MacBook", "eli", "macbookpro", ""]),
            ("MacBook".into(), "eli@macbookpro".into())
        );
        assert_eq!(
            f(&["", " eli ", "devbox", "2222"]),
            (String::new(), "eli@devbox:2222".into())
        );
        assert_eq!(
            f(&["", "eli", "fd7a::1", "22"]),
            (String::new(), "eli@[fd7a::1]:22".into())
        );
    }

    #[test]
    fn a_page_and_an_action_come_back_from_the_screen_as_they_went() {
        let mut machines = herdr_frontend::mobile::Machines::default();
        let machine = machines.add("devbox", "eli@devbox:2222").unwrap().clone();
        for page in [Page::Settings, Page::Form(None), Page::Form(Some(machine))] {
            let json = serde_json::to_string(&page).unwrap();
            assert_eq!(serde_json::from_str::<Page>(&json).unwrap(), page, "{json}");
        }
        for act in [
            Act::OpenFont,
            Act::FinishedNotifications(false),
            Act::Connect("Eli's \"Mac\"".into()),
        ] {
            let json = serde_json::to_value(&act).unwrap();
            assert!(json.is_object(), "{json}");
            assert_eq!(serde_json::from_value::<Act>(json).unwrap(), act);
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("horde-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn saving_the_connected_machine_reconnects_only_when_its_address_changes() {
        use herdr_frontend::mobile::{Device, Machines};

        let folder = Folder::new("settings");
        let mut machines = Machines::default();
        machines.add("MacBook", "eli@127.0.0.1:1").unwrap();
        machines.last = Some("MacBook".into());
        std::fs::create_dir_all(folder.0.join("state")).unwrap();
        std::fs::write(folder.0.join("state/machines.json"), machines.to_json()).unwrap();
        let boot = crate::boot::Boot::new(&folder.0, Device::Phone, "a phone", "iOS 27.2");
        let (mut session, _, mut state) = Session::start(boot);
        let fields = |name: &str, port: &str| [name, "eli", "127.0.0.1", port].map(String::from);

        let added = session.save_machine(&mut state, None, &fields("devbox", "2"));
        assert_eq!(added, Ok(None));
        session.boot.log.let_go("MacBook", "");
        let renamed = session.save_machine(&mut state, Some("MacBook"), &fields("Laptop", "1"));
        assert_eq!(renamed, Ok(None));
        let log = session.boot.log.entries(Some("Laptop"));
        assert!(log.iter().any(|e| e.what == "Let go of MacBook"));
        let moved = session
            .save_machine(&mut state, Some("Laptop"), &fields("Laptop", "3"))
            .unwrap();
        assert_eq!(moved.map(|m| (m.name, m.port)), Some(("Laptop".into(), 3)));
        assert!(
            session
                .save_machine(&mut state, None, &fields("devbox", "2"))
                .is_err()
        );

        assert_eq!(
            opens(&Act::Edit("devbox".into()), &state)
                .as_ref()
                .map(Page::title),
            Some("Edit Machine")
        );
        assert!(!session.delete_machine(&mut state, "devbox"));
        assert!(session.delete_machine(&mut state, "Laptop"));
        assert!(state.mobile().unwrap().machines.list.is_empty());
    }

    #[test]
    fn a_machine_picked_again_is_the_one_connected_to_at_the_next_launch() {
        use herdr_frontend::mobile::{Device, Machines, machines};

        let folder = Folder::new("picked");
        let mut saved = Machines::default();
        for name in ["devbox", "MacBook"] {
            saved.add(name, "eli@127.0.0.1:1").unwrap();
            saved.pin(name, "ssh-ed25519 AAAA");
        }
        saved.last = Some("MacBook".into());
        std::fs::create_dir_all(folder.0.join("state")).unwrap();
        std::fs::write(folder.0.join("state/machines.json"), saved.to_json()).unwrap();
        let boot = crate::boot::Boot::new(&folder.0, Device::Phone, "a phone", "iOS 27.2");
        let home = boot.home.clone();
        let (_session, _, mut state) = Session::start(boot);

        carry_out(&Act::Connect("devbox".into()), &mut state);
        let last = || Machines::from_json(&home.read(machines::FILE).unwrap()).last;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while last().as_deref() != Some("devbox") && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(last().as_deref(), Some("devbox"));
    }

    #[test]
    fn picked_fonts_are_copied_in_and_the_first_ones_family_is_used() {
        let folder = Folder::new("fonts");
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let picked = [
            assets.join("../../LICENSE"),
            assets.join("JetBrainsMono-Italic-Variable.ttf"),
            assets.join("JetBrainsMono-Variable.ttf"),
        ];
        assert_eq!(
            import_fonts(&picked, &folder.0).as_deref(),
            Some("JetBrains Mono")
        );
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 2);
        assert_eq!(import_fonts(&picked[..1], &folder.0), None);
    }
}
