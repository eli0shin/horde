use std::path::{Path, PathBuf};

use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{machine, machines_core, review_core};
use herdr_frontend::home::Home;
use herdr_frontend::link::{Fake, Offline};
use herdr_frontend::shared::SHARED;
use herdr_frontend::window::Keeper;
use herdr_frontend::{SIZE, State, app};
use herdr_proto::types::MachineState;
use herdr_proto::{ErrorKind, RpcError};
use model::agents::Row;
use model::machines::MachineCall;
use model::mode::{ListPopup, PopupState};
use model::{Mode, Popup};
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "herdr-frontend-machines-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn runtime(name: &str) -> (Runtime<State>, Fake, PathBuf) {
    runtime_on(name, machines_core())
}

fn runtime_on(name: &str, fake: Fake) -> (Runtime<State>, Fake, PathBuf) {
    let dir = scratch(name);
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state = State::new(
        Box::new(Offline),
        Some(Home::at(dir.join("home"))),
        Keeper::default(),
    );
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 3);
    (rt, fake, dir)
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
}

fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn has(rt: &Runtime<State>, key: &str) -> bool {
    element(rt, key).is_some()
}

fn text_of(rt: &Runtime<State>, key: &str) -> String {
    let e = element(rt, key).unwrap_or_else(|| panic!("no {key}"));
    e.label.or(e.text).unwrap_or_default()
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.state.settle();
    frames(rt, 2);
}

fn key(rt: &mut Runtime<State>, key: Key) {
    press(rt, key, Mods::default());
}

fn letter(rt: &mut Runtime<State>, c: char) {
    key(rt, Key::Text(c.to_string()));
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        letter(rt, c);
    }
}

fn prefixed(rt: &mut Runtime<State>, c: char) {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    press(rt, Key::Text("g".into()), ctrl);
    letter(rt, c);
}

fn click(rt: &mut Runtime<State>, key: &str) {
    let e = element(rt, key).unwrap_or_else(|| panic!("no {key}"));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.state.settle();
    frames(rt, 2);
}

fn list(rt: &Runtime<State>) -> ListPopup {
    match rt.state.model.mode() {
        Mode::Popup(PopupState::List(l)) => l.clone(),
        other => panic!("{other:?}"),
    }
}

fn open(rt: &mut Runtime<State>, popup: Popup) {
    rt.state.step(0.0, model::Action::Open(popup));
    rt.state.settle();
    frames(rt, 2);
}

fn agents(rt: &Runtime<State>) -> Vec<String> {
    rt.state
        .list
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Agent(a) => Some(a.address.clone()),
            _ => None,
        })
        .collect()
}

fn assert_hidden(dir: &Path, want: Value) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let file = dir.join("home").join(SHARED);
    loop {
        let hidden = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get(model::agents::HIDDEN_MACHINES_KEY).cloned());
        if hidden.as_ref() == Some(&want) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "shared.json has {hidden:?}, not {want}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn toasts(rt: &Runtime<State>) -> Vec<(String, String)> {
    rt.state
        .toasts
        .shown
        .iter()
        .map(|t| (t.toast.title.clone(), t.toast.body.clone()))
        .collect()
}

fn machine_calls(fake: &Fake) -> Vec<MachineCall> {
    fake.core().machine_calls.clone()
}

#[test]
fn another_machines_spaces_and_agents_show_beside_this_ones() {
    let (mut rt, _, _) = runtime("remote");
    let world = rt.state.model.world();
    let spaces: Vec<&str> = world.spaces().map(|s| s.id.as_str()).collect();
    assert_eq!(spaces, ["sp-1", "sp-2", "sp-3", "devbox/sp-api"]);
    assert!(
        world.machine(Some("work-mac")).is_none(),
        "temporary machines are left out"
    );
    assert!(agents(&rt).contains(&"devbox/t1".to_owned()));
    let row = rt
        .state
        .list
        .rows
        .iter()
        .find_map(|r| match r {
            Row::Agent(a) if a.address == "devbox/t1" => Some(a.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(row.machine.as_deref(), Some("devbox"));
    let rows = &rt.state.list.rows;
    let at = rows
        .iter()
        .position(|r| matches!(r, Row::Agent(a) if a.address == "devbox/t1"))
        .unwrap();
    assert!(
        matches!(&rows[at + 1], Row::Sub(s) if s.address == "devbox/t3"),
        "{:?}",
        rows.get(at + 1)
    );
    rt.state
        .step(0.0, model::Action::ShowSpace("devbox/sp-api".into()));
    rt.state.settle();
    frames(&mut rt, 2);
    assert_eq!(text_of(&rt, "tab-machine-name"), "devbox");
}

#[test]
fn the_machine_filter_lists_machines_and_space_hides_one_in_the_shared_state() {
    let (mut rt, _, dir) = runtime("filter");
    prefixed(&mut rt, '/');
    assert_eq!(list(&rt).popup, Popup::AgentMachines);
    assert_eq!(focused(&rt).as_deref(), Some("agent-machines"));
    assert_eq!(text_of(&rt, "am-title"), "Agents from");
    let labels: Vec<String> = (0..4)
        .map(|i| text_of(&rt, &format!("am-label-{i}")))
        .collect();
    assert_eq!(
        labels,
        ["All machines", "This computer", "devbox", "omarchy"]
    );
    assert!(!has(&rt, "am-label-4"), "the sandbox is left out");
    assert_eq!(text_of(&rt, "am-count-2"), "1 agent");
    assert_eq!(text_of(&rt, "am-count-1"), "6 agents");
    assert!(has(&rt, "am-offline"), "omarchy needs a login");
    assert!(!has(&rt, "am-only"), "not on \"All machines\"");

    letter(&mut rt, 'j');
    letter(&mut rt, 'j');
    assert_eq!(list(&rt).cursor, 2);
    assert!(has(&rt, "am-only"));
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(list(&rt).popup, Popup::AgentMachines);
    assert_hidden(&dir, serde_json::json!(["devbox"]));
    assert!(!agents(&rt).contains(&"devbox/t1".to_owned()));
    assert_eq!(text_of(&rt, "ag-machines-hidden"), "1 hidden");

    letter(&mut rt, 'k');
    key(&mut rt, Key::Enter);
    assert_eq!(*rt.state.model.mode(), Mode::Normal);
    assert_hidden(&dir, serde_json::json!(["devbox", "omarchy"]));

    prefixed(&mut rt, '/');
    key(&mut rt, Key::Enter);
    assert_hidden(&dir, Value::Null);
    assert!(agents(&rt).contains(&"devbox/t1".to_owned()));

    prefixed(&mut rt, '/');
    letter(&mut rt, 'q');
    assert_eq!(*rt.state.model.mode(), Mode::Normal);
}

#[test]
fn ctrl_g_slash_on_the_review_picks_the_machine_whose_review_shows() {
    let (mut rt, fake, _) = runtime_on("review-on", review_core());
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    press(&mut rt, Key::Text("r".into()), cmd);
    assert_eq!(rt.state.model.focused_terminal(), Some("t-review"));
    prefixed(&mut rt, '/');
    assert_eq!(list(&rt).popup, Popup::ReviewOn);
    assert_eq!(focused(&rt).as_deref(), Some("review-on"));
    assert_eq!(text_of(&rt, "review-on-title"), "Review on");
    let labels: Vec<String> = (0..3)
        .map(|i| text_of(&rt, &format!("review-on-label-{i}")))
        .collect();
    assert_eq!(labels, ["This computer", "devbox", "omarchy"]);
    assert!(!has(&rt, "review-on-label-3"), "the sandbox is left out");
    assert!(has(&rt, "review-on-offline"), "omarchy needs a login");
    assert!(
        has(&rt, "review-on-current"),
        "this computer's review shows"
    );
    assert_eq!(list(&rt).cursor, 0, "on the review shown");
    click(&mut rt, "review-on-1");
    assert_eq!(*rt.state.model.mode(), Mode::Normal);
    let run = fake
        .core()
        .calls
        .iter()
        .find_map(|c| match c {
            model::Request::Run(r) => Some((**r).clone()),
            _ => None,
        })
        .expect("a review started");
    assert_eq!(run.on.as_deref(), Some("devbox"));
    assert_eq!(run.labels["herdr.space"], "sp-api");
    assert_eq!(
        rt.state.model.active_space().map(|s| s.id.as_str()),
        Some("devbox/sp-api")
    );
    assert_eq!(text_of(&rt, "tab-machine-name"), "devbox");
    assert_eq!(rt.state.model.view().reviewed.as_deref(), Some("devbox"));
    rt.state.step(0.0, model::Action::FocusPane("pn-1".into()));
    rt.state.settle();
    frames(&mut rt, 2);
    prefixed(&mut rt, '/');
    assert_eq!(list(&rt).popup, Popup::AgentMachines);
}

#[test]
fn the_header_button_opens_the_filter_and_a_click_toggles_a_row() {
    let (mut rt, _, dir) = runtime("click");
    click(&mut rt, "ag-machines");
    assert_eq!(list(&rt).popup, Popup::AgentMachines);
    click(&mut rt, "am-1");
    assert_eq!(
        list(&rt).popup,
        Popup::AgentMachines,
        "a click keeps it open"
    );
    assert_eq!(list(&rt).cursor, 1);
    assert_hidden(&dir, serde_json::json!([""]));
    let every_local_agent_hidden = agents(&rt).iter().all(|a| a.starts_with("devbox/"));
    assert!(every_local_agent_hidden, "{:?}", agents(&rt));
    click(&mut rt, "am-1");
    assert_hidden(&dir, Value::Null);
    key(&mut rt, Key::Escape);
    assert_eq!(*rt.state.model.mode(), Mode::Normal);
}

#[test]
fn a_hidden_machine_known_only_from_the_list_stays_until_shown() {
    let (mut rt, fake, _) = runtime("gone");
    rt.state.set_hidden_machines(["old-box".to_owned()].into());
    fake.set_machines(vec![machine("devbox", "devbox", MachineState::Unreachable)]);
    rt.state.settle();
    open(&mut rt, Popup::AgentMachines);
    let labels: Vec<String> = (0..4)
        .map(|i| text_of(&rt, &format!("am-label-{i}")))
        .collect();
    assert_eq!(
        labels,
        ["All machines", "This computer", "devbox", "old-box"]
    );
    let offline = rt
        .elements()
        .into_iter()
        .filter(|e| e.key.as_deref() == Some("am-offline") && !e.exiting)
        .count();
    assert_eq!(offline, 2);
}

#[test]
fn the_machines_dialog_shows_each_line_and_what_a_machine_needs() {
    let (mut rt, _, _) = runtime("dialog");
    open(&mut rt, Popup::Machines);
    assert_eq!(focused(&rt).as_deref(), Some("machines"));
    assert_eq!(text_of(&rt, "machine-name-0"), "This computer");
    assert_eq!(
        text_of(&rt, "machine-detail-0"),
        "Connected · hc version unknown"
    );
    assert_eq!(text_of(&rt, "machine-name-1"), "devbox");
    assert_eq!(
        text_of(&rt, "machine-detail-1"),
        format!("devbox · connected · hc {}", herdr_proto::MIN_CORE)
    );
    assert_eq!(text_of(&rt, "machine-name-2"), "omarchy");
    assert_eq!(text_of(&rt, "machine-need-2-0"), "hc machine login omarchy");
    assert_eq!(
        text_of(&rt, "machine-need-2-1"),
        "sudo loginctl enable-linger -- eli"
    );
    assert_eq!(text_of(&rt, "machine-name-3"), "Add a machine");
    assert_eq!(list(&rt).rows, 4);
}

#[test]
fn a_machines_menu_connects_copies_renames_and_removes() {
    let (mut rt, fake, _) = runtime("menu");
    open(&mut rt, Popup::Machines);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    let Mode::Popup(PopupState::Menu(menu)) = rt.state.model.mode().clone() else {
        panic!("{:?}", rt.state.model.mode());
    };
    let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Connect now",
            "Copy hc machine login omarchy",
            "Copy sudo loginctl enable-linger -- eli",
            "Rename",
            "Edit address",
            "Remove"
        ]
    );
    key(&mut rt, Key::Enter);
    assert_eq!(
        machine_calls(&fake),
        [MachineCall::Connect("omarchy".into())]
    );
    assert_eq!(list(&rt).popup, Popup::Machines);
    assert!(text_of(&rt, "machine-detail-2").contains("connected"));

    assert_eq!(list(&rt).cursor, 2);
    key(&mut rt, Key::Enter);
    assert_eq!(menu_item(&rt, "Copy sudo loginctl enable-linger -- eli"), 0);
    key(&mut rt, Key::Enter);
    assert!(
        toasts(&rt).contains(&("Copied".into(), "sudo loginctl enable-linger -- eli".into())),
        "{:?}",
        toasts(&rt)
    );
    assert_eq!(list(&rt).popup, Popup::Machines);

    key(&mut rt, Key::Enter);
    let rename = menu_item(&rt, "Rename");
    move_to(&mut rt, rename);
    key(&mut rt, Key::Enter);
    assert_eq!(text_of(&rt, "prompt-title"), "Rename machine");
    press(
        &mut rt,
        Key::Command('a'),
        Mods {
            cmd: true,
            logo: true,
            ..Mods::default()
        },
    );
    type_text(&mut rt, "arch");
    key(&mut rt, Key::Enter);
    assert_eq!(
        machine_calls(&fake).last(),
        Some(&MachineCall::Rename {
            machine: "omarchy".into(),
            to: "arch".into()
        })
    );
    assert!(toasts(&rt).contains(&("Renamed omarchy to arch".into(), String::new())));
    assert!(rt.state.model.world().machine(Some("arch")).is_some());

    open(&mut rt, Popup::Machines);
    assert_eq!(text_of(&rt, "machine-name-1"), "arch");
    assert_eq!(list(&rt).cursor, 1);
    key(&mut rt, Key::Enter);
    let remove = menu_item(&rt, "Remove");
    move_to(&mut rt, remove);
    key(&mut rt, Key::Enter);
    let Mode::Popup(PopupState::Confirm(confirm)) = rt.state.model.mode().clone() else {
        panic!("{:?}", rt.state.model.mode());
    };
    assert_eq!(confirm.title, "Remove machine?");
    key(&mut rt, Key::Enter);
    assert_eq!(
        machine_calls(&fake).last(),
        Some(&MachineCall::Remove("arch".into()))
    );
    assert!(rt.state.model.world().machine(Some("arch")).is_none());
}

fn menu_item(rt: &Runtime<State>, label: &str) -> usize {
    match rt.state.model.mode() {
        Mode::Popup(PopupState::Menu(m)) => m.items.iter().position(|i| i.label == label).unwrap(),
        other => panic!("{other:?}"),
    }
}

fn move_to(rt: &mut Runtime<State>, item: usize) {
    for _ in 0..item {
        key(rt, Key::Down);
    }
}

#[test]
fn a_failed_call_says_so_in_a_toast() {
    let (mut rt, fake, _) = runtime("fails");
    fake.core().machine_fails.insert(
        "omarchy".into(),
        RpcError {
            code: -32000,
            message: "it said no".into(),
            kind: ErrorKind::Unreachable,
            hint: None,
            data: Default::default(),
        },
    );
    rt.state.step(
        0.0,
        model::Action::Machine(model::machines::MachineAction::Connect("omarchy".into())),
    );
    rt.state.settle();
    assert!(toasts(&rt).contains(&("Couldn't connect to omarchy".into(), "it said no".into())));
    assert!(rt.state.machines.busy.is_empty());
}

fn refused(message: &str) -> RpcError {
    RpcError {
        code: -32000,
        message: message.into(),
        kind: ErrorKind::Unreachable,
        hint: Some("check the address".into()),
        data: Default::default(),
    }
}

fn edit_address(rt: &mut Runtime<State>, was: &str, to: &str) {
    open(rt, Popup::Machines);
    assert_eq!(text_of(rt, "machine-name-1"), "devbox");
    if list(rt).cursor == 0 {
        key(rt, Key::Down);
    }
    assert_eq!(list(rt).cursor, 1);
    key(rt, Key::Enter);
    let edit = menu_item(rt, "Edit address");
    move_to(rt, edit);
    key(rt, Key::Enter);
    assert_eq!(text_of(rt, "prompt-title"), "Edit address");
    assert_eq!(rt.state.popup_field.text, was, "filled with its address");
    press(
        rt,
        Key::Command('a'),
        Mods {
            cmd: true,
            logo: true,
            ..Mods::default()
        },
    );
    type_text(rt, to);
    key(rt, Key::Enter);
    rt.state.settle();
    frames(rt, 2);
}

fn devbox(fake: &Fake) -> herdr_proto::types::Machine {
    let core = fake.core();
    let found: Vec<_> = core
        .machines
        .iter()
        .filter(|m| m.machine.name.starts_with("devbox"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].machine.clone()
}

fn show_devbox(rt: &mut Runtime<State>) {
    rt.state
        .step(0.0, model::Action::ShowSpace("devbox/sp-api".into()));
    rt.state
        .step(0.0, model::Action::ShowTab("devbox/tb-sh".into()));
    rt.state.set_hidden_machines(["devbox".to_owned()].into());
    rt.state.settle();
}

fn assert_devbox_shows(rt: &Runtime<State>, dir: &Path) {
    let model = &rt.state.model;
    assert_eq!(model.active_space().unwrap().id, "devbox/sp-api");
    assert_eq!(model.shown_tab().unwrap().id, "devbox/tb-sh");
    let tabs = &model.world().space("devbox/sp-api").unwrap().tabs;
    assert_eq!(tabs.len(), 2);
    assert!(rt.state.shared.hidden_machines().contains("devbox"));
    assert_hidden(dir, serde_json::json!(["devbox"]));
}

#[test]
fn a_changed_address_keeps_the_name_session_command_and_the_space_on_screen() {
    let (mut rt, fake, dir) = runtime("address");
    {
        let mut core = fake.core();
        core.machines[0].machine.session = Some("work".into());
        core.answers_as
            .insert("ssh://can@10.0.0.7:2222".into(), "devbox-id".into());
        core.answers_as
            .insert("run-there".into(), "devbox-id".into());
        let machines = core.machines.clone();
        drop(core);
        fake.set_machines(machines);
    }
    rt.state.settle();
    show_devbox(&mut rt);
    let doc = fake.core().docs[&Some("devbox".to_owned())].clone();

    edit_address(&mut rt, "devbox", "ssh://can@10.0.0.7:2222");
    let m = devbox(&fake);
    assert_eq!(m.target, "ssh://can@10.0.0.7:2222");
    assert_eq!(m.name, "devbox");
    assert_eq!(m.session.as_deref(), Some("work"));
    assert!(!m.via && !m.temporary);
    assert_devbox_shows(&rt, &dir);
    assert!(rt.state.model.world().is_live("devbox/t2"));
    assert_eq!(fake.core().docs[&Some("devbox".to_owned())], doc);
    assert!(!rt.state.model.moving("devbox"));
    let said = (
        "Changed devbox's address".to_owned(),
        "ssh://can@10.0.0.7:2222".to_owned(),
    );
    assert_eq!(toasts(&rt), [said], "and no agent raised an alert");
    assert_eq!(list(&rt).popup, Popup::Machines, "back in the dialog");
    assert!(text_of(&rt, "machine-detail-1").contains("ssh://can@10.0.0.7:2222 · connected"));
    key(&mut rt, Key::Escape);

    let mut machines = fake.core().machines.clone();
    for m in machines.iter_mut().filter(|m| m.machine.name == "devbox") {
        m.machine.via = true;
        m.machine.target = "old-way".into();
    }
    fake.set_machines(machines);
    rt.state.settle();
    edit_address(&mut rt, "old-way", "run-there");
    let m = devbox(&fake);
    assert!(m.via, "still reached by a command");
    assert_eq!(m.target, "run-there");
    assert_eq!(m.session.as_deref(), Some("work"));
    assert_devbox_shows(&rt, &dir);
}

#[test]
fn an_address_that_cant_be_used_leaves_the_machine_as_it_was_and_says_why() {
    let (mut rt, fake, dir) = runtime("address-fails");
    show_devbox(&mut rt);
    let before = fake.core().machines.clone();
    fake.core()
        .machine_fails
        .insert("vps".into(), refused("cannot reach vps"));
    edit_address(&mut rt, "devbox", "vps");
    assert_eq!(fake.core().machines, before);
    assert_eq!(
        text_of(&rt, "machine-not-moved-1"),
        "Couldn't change the address to vps: cannot reach vps; check the address"
    );
    assert_eq!(
        toasts(&rt),
        [(
            "Couldn't change devbox's address".to_owned(),
            "cannot reach vps; check the address".to_owned()
        )]
    );
    assert_devbox_shows(&rt, &dir);
    assert!(
        rt.state
            .model
            .world()
            .machine(Some("devbox"))
            .unwrap()
            .reachable()
    );
    key(&mut rt, Key::Escape);
    open(&mut rt, Popup::Machines);
    assert!(!has(&rt, "machine-not-moved-1"), "forgotten once closed");
    key(&mut rt, Key::Escape);

    fake.core()
        .answers_as
        .insert("box.local".into(), "omarchy-id".into());
    edit_address(&mut rt, "devbox", "box.local");
    assert_eq!(fake.core().machines, before);
    assert!(
        text_of(&rt, "machine-not-moved-1").contains("omarchy answers there"),
        "{}",
        text_of(&rt, "machine-not-moved-1")
    );
    let removed = machine_calls(&fake).iter().any(|c| {
        matches!(c, MachineCall::Move(step)
            if step.ask == model::moves::Ask::Remove("devbox".into()))
    });
    assert!(!removed, "it was never removed");

    key(&mut rt, Key::Escape);
    let asked = machine_calls(&fake).len();
    edit_address(&mut rt, "devbox", "devbox");
    assert_eq!(machine_calls(&fake).len(), asked, "nothing to change");
}

#[test]
fn an_agent_that_already_waited_for_an_answer_doesnt_alert_again_after_the_edit() {
    let fake = machines_core();
    {
        let mut core = fake.core();
        core.answers_as.insert("vps".into(), "devbox-id".into());
        let agent = core.terminals.get_mut("devbox/t1").unwrap();
        agent.status.as_mut().unwrap().state = herdr_proto::StatusState::Blocked;
    }
    let (mut rt, fake, _) = runtime_on("address-alerts", fake);
    let shown = rt.state.model.attention().displayed("devbox/t1");
    assert_eq!(toasts(&rt), []);
    edit_address(&mut rt, "devbox", "vps");
    assert_eq!(devbox(&fake).target, "vps");
    assert!(rt.state.model.world().is_live("devbox/t1"));
    assert_eq!(rt.state.model.attention().displayed("devbox/t1"), shown);
    let said = ("Changed devbox's address".to_owned(), "vps".to_owned());
    assert_eq!(toasts(&rt), [said]);
}

#[test]
fn an_address_where_a_machine_not_added_yet_answers_is_taken() {
    let (mut rt, fake, _) = runtime("address-new-core");
    edit_address(&mut rt, "devbox", "reinstalled");
    let m = devbox(&fake);
    assert_eq!(m.target, "reinstalled");
    assert_eq!(m.id, "reinstalled-id");
    assert!(!m.temporary);
}

#[test]
fn a_machine_neither_address_takes_back_stays_on_screen_and_is_tried_until_one_does() {
    let (mut rt, fake, dir) = runtime("address-retry");
    show_devbox(&mut rt);
    neither_address_works(&fake);
    edit_address(&mut rt, "devbox", "vps");
    let added = |fake: &Fake| {
        let core = fake.core();
        core.machines.iter().any(|m| m.machine.name == "devbox")
    };
    assert!(!added(&fake), "neither address took it");
    assert_devbox_shows(&rt, &dir);
    let why = text_of(&rt, "machine-not-moved-1");
    assert!(why.contains("Horde keeps trying"), "{why}");
    assert!(why.contains("hc machine add devbox --name devbox"), "{why}");
    assert!(has(&rt, "machine-busy-1"));

    rt.state.step(100.0, model::Event::Tick);
    rt.state.settle();
    assert!(!added(&fake), "still neither");
    fake.core().machine_fails.remove("devbox");
    rt.state.step(200.0, model::Event::Tick);
    rt.state.settle();
    let m = devbox(&fake);
    assert_eq!((m.target.as_str(), m.id.as_str()), ("devbox", "devbox-id"));
    assert_devbox_shows(&rt, &dir);
    assert!(rt.state.model.world().is_live("devbox/t2"));
    assert!(!rt.state.model.moving("devbox"));
}

#[test]
fn losing_the_core_between_remove_and_add_tries_the_new_address_again() {
    let (mut rt, fake, dir) = runtime("address-lost");
    show_devbox(&mut rt);
    let mut lost = refused("lost the core");
    lost.kind = ErrorKind::Unavailable;
    {
        let mut core = fake.core();
        core.answers_as.insert("vps".into(), "devbox-id".into());
        core.fails_once_removed = [("vps".into(), lost)].into();
    }
    edit_address(&mut rt, "devbox", "vps");
    assert!(rt.state.model.moving("devbox"));
    assert_devbox_shows(&rt, &dir);
    assert_eq!(list(&rt).cursor, 1);
    key(&mut rt, Key::Enter);
    assert_eq!(list(&rt).popup, Popup::Machines, "no menu while it moves");
    fake.core().machine_fails.clear();
    rt.state.step(100.0, model::Event::Tick);
    rt.state.settle();
    assert_eq!(devbox(&fake).target, "vps");
    assert_devbox_shows(&rt, &dir);
}

fn neither_address_works(fake: &Fake) {
    let mut core = fake.core();
    core.answers_as.insert("vps".into(), "devbox-id".into());
    core.answers_as.insert("devbox".into(), "devbox-id".into());
    core.fails_once_removed = [
        ("vps".into(), refused("vps went away")),
        ("devbox".into(), refused("the old one is dead")),
    ]
    .into();
}

fn assert_moved_on(rt: &mut Runtime<State>, dir: &Path) {
    frames(rt, 2);
    assert!(!rt.state.model.moving("devbox"));
    let world = rt.state.model.world();
    assert!(world.machine(Some("devbox")).unwrap().reachable());
    assert!(world.is_live("devbox/t2"));
    assert_devbox_shows(rt, dir);
}

#[test]
fn a_machine_added_back_by_hand_ends_the_edit_with_no_new_list() {
    let (mut rt, fake, dir) = runtime("address-by-hand");
    show_devbox(&mut rt);
    neither_address_works(&fake);
    edit_address(&mut rt, "devbox", "vps");
    add_back_by_hand(&mut rt, &fake);
    rt.state.step(100.0, model::Event::Tick);
    rt.state.settle();
    assert_moved_on(&mut rt, &dir);
}

#[test]
fn a_list_that_comes_before_the_adds_answer_ends_the_edit_at_once() {
    let (mut rt, fake, dir) = runtime("address-list-first");
    show_devbox(&mut rt);
    {
        let mut core = fake.core();
        core.answers_as.insert("vps".into(), "devbox-id".into());
        core.lists_before_answers = true;
    }
    edit_address(&mut rt, "devbox", "vps");
    assert_eq!(devbox(&fake).target, "vps");
    let said = ("Changed devbox's address".to_owned(), "vps".to_owned());
    assert_eq!(toasts(&rt), [said]);
    assert!(text_of(&rt, "machine-detail-1").contains("vps · connected"));
    assert_moved_on(&mut rt, &dir);
}

#[test]
fn a_machine_put_back_before_any_list_missed_it_ends_the_edit_in_five_seconds() {
    let (mut rt, fake, dir) = runtime("address-no-list");
    show_devbox(&mut rt);
    {
        let mut core = fake.core();
        core.answers_as.insert("vps".into(), "devbox-id".into());
        core.answers_as.insert("devbox".into(), "devbox-id".into());
        core.fails_once_removed = [("vps".into(), refused("vps went away"))].into();
        core.hold_lists = true;
    }
    edit_address(&mut rt, "devbox", "vps");
    assert_eq!(devbox(&fake).target, "devbox");
    assert!(rt.state.model.moving("devbox"));
    rt.state.step(6.0, model::Event::Tick);
    rt.state.settle();
    assert_moved_on(&mut rt, &dir);
    let why = rt.state.model.not_moved("devbox").expect("why");
    assert!(why.contains("vps went away"), "{why}");
}

#[test]
fn an_add_whose_answer_was_lost_ends_the_edit_with_no_new_list() {
    let (mut rt, fake, dir) = runtime("address-lost-answer");
    show_devbox(&mut rt);
    {
        let mut core = fake.core();
        core.answers_as.insert("vps".into(), "devbox-id".into());
        core.loses_answer = Some("vps".into());
    }
    edit_address(&mut rt, "devbox", "vps");
    assert_eq!(devbox(&fake).target, "vps");
    assert!(rt.state.model.moving("devbox"));
    rt.state.step(100.0, model::Event::Tick);
    rt.state.settle();
    let said = ("Changed devbox's address".to_owned(), "vps".to_owned());
    assert!(toasts(&rt).contains(&said), "{:?}", toasts(&rt));
    assert_moved_on(&mut rt, &dir);
}

#[test]
fn quitting_before_the_machine_is_back_finishes_the_edit_at_the_next_launch() {
    let (mut rt, fake, dir) = runtime("address-quit");
    show_devbox(&mut rt);
    neither_address_works(&fake);
    edit_address(&mut rt, "devbox", "vps");
    let saved = rt.state.model.saved_view().to_json();
    drop(rt);
    assert!(
        fake.core()
            .machines
            .iter()
            .all(|m| m.machine.name != "devbox")
    );
    fake.core().machine_fails.clear();
    let home = Home::at(dir.join("home"));
    home.save_now(herdr_frontend::home::VIEW, saved);

    let mut rt = relaunched(&fake, home);
    assert_eq!(devbox(&fake).target, "vps");
    assert_moved_on(&mut rt, &dir);
    assert!(rt.state.model.saved_view().moves.is_empty());
}

fn remove_stuck(rt: &mut Runtime<State>) {
    if list(rt).cursor == 0 {
        key(rt, Key::Down);
    }
    key(rt, Key::Enter);
    let Mode::Popup(PopupState::Menu(menu)) = rt.state.model.mode().clone() else {
        panic!("{:?}", rt.state.model.mode());
    };
    let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["Remove"]);
    key(rt, Key::Enter);
    assert_eq!(text_of(rt, "confirm-title"), "Remove machine?");
    key(rt, Key::Enter);
}

fn assert_devbox_gone(rt: &Runtime<State>, fake: &Fake) {
    let model = &rt.state.model;
    assert!(!model.moving("devbox"));
    assert!(model.world().machine(Some("devbox")).is_none());
    assert!(model.world().space("devbox/sp-api").is_none());
    assert_ne!(model.active_space().unwrap().id, "devbox/sp-api");
    assert!(model.saved_view().moves.is_empty());
    let core = fake.core();
    assert!(core.machines.iter().all(|m| m.machine.name != "devbox"));
}

#[test]
fn a_machine_neither_address_takes_back_can_be_removed_and_a_relaunch_doesnt_bring_it_back() {
    let (mut rt, fake, dir) = runtime("address-remove");
    show_devbox(&mut rt);
    neither_address_works(&fake);
    edit_address(&mut rt, "devbox", "vps");
    remove_stuck(&mut rt);
    rt.state.settle();
    assert_devbox_gone(&rt, &fake);
    let titles: Vec<String> = toasts(&rt).into_iter().map(|t| t.0).collect();
    let said = "Removed devbox; its terminals keep running there".to_owned();
    assert!(titles.contains(&said), "{titles:?}");

    fake.core().machine_fails.clear();
    let asked = machine_calls(&fake).len();
    rt.state.step(200.0, model::Event::Tick);
    rt.state.settle();
    assert_eq!(machine_calls(&fake).len(), asked, "nothing is tried again");

    let saved = rt.state.model.saved_view().to_json();
    drop(rt);
    let home = Home::at(dir.join("home"));
    home.save_now(herdr_frontend::home::VIEW, saved);
    let rt = relaunched(&fake, home);
    assert_eq!(machine_calls(&fake).len(), asked);
    assert_devbox_gone(&rt, &fake);
}

#[test]
fn removing_a_machine_while_a_retry_is_out_undoes_that_retry() {
    let (mut rt, fake, _) = runtime("address-remove-retrying");
    show_devbox(&mut rt);
    neither_address_works(&fake);
    edit_address(&mut rt, "devbox", "vps");
    {
        let mut core = fake.core();
        core.machine_fails.clear();
        core.quiet = true;
    }
    rt.state.step(100.0, model::Event::Tick);
    assert_eq!(
        devbox(&fake).target,
        "vps",
        "added, its answer not here yet"
    );
    remove_stuck(&mut rt);
    assert!(!rt.state.model.moving("devbox"));
    fake.core().quiet = false;
    rt.state.settle();
    assert_devbox_gone(&rt, &fake);
}

fn add_back_by_hand(rt: &mut Runtime<State>, fake: &Fake) {
    let machines = {
        let mut core = fake.core();
        core.machine_fails.clear();
        core.add(&model::moves::Entry {
            name: "devbox".into(),
            address: "devbox".into(),
            via: false,
            session: None,
            temporary: false,
        })
        .unwrap();
        core.machines.clone()
    };
    fake.set_machines(machines);
    rt.state.settle();
}

#[test]
fn removing_a_machine_already_added_back_by_hand_removes_it_from_the_core() {
    for retrying in [false, true] {
        let (mut rt, fake, _) = runtime(&format!("address-remove-by-hand-{retrying}"));
        show_devbox(&mut rt);
        neither_address_works(&fake);
        edit_address(&mut rt, "devbox", "vps");
        add_back_by_hand(&mut rt, &fake);
        assert!(rt.state.model.stuck("devbox"), "until its next retry");
        fake.core().quiet = retrying;
        if retrying {
            rt.state.step(100.0, model::Event::Tick);
        }
        remove_stuck(&mut rt);
        assert_eq!(
            machine_calls(&fake).last(),
            Some(&MachineCall::Remove("devbox".into()))
        );
        fake.core().quiet = false;
        rt.state.settle();
        assert_devbox_gone(&rt, &fake);
        let removed = "Removed devbox; its terminals keep running there";
        let said = toasts(&rt).into_iter().filter(|t| t.0 == removed);
        assert_eq!(said.count(), 1);
    }
}

fn relaunched(fake: &Fake, home: Home) -> Runtime<State> {
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state = State::new(Box::new(Offline), Some(home), Keeper::default());
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
    fake.drop_connection();
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    rt
}

#[test]
fn an_edit_resumed_then_undone_by_hand_never_says_the_address_changed() {
    let (mut rt, fake, dir) = runtime("address-quit-by-hand");
    show_devbox(&mut rt);
    neither_address_works(&fake);
    edit_address(&mut rt, "devbox", "vps");
    let saved = rt.state.model.saved_view().to_json();
    drop(rt);
    let home = Home::at(dir.join("home"));
    home.save_now(herdr_frontend::home::VIEW, saved);

    let mut rt = relaunched(&fake, home);
    assert!(rt.state.model.moving("devbox"), "still neither");
    add_back_by_hand(&mut rt, &fake);
    rt.state.step(100.0, model::Event::Tick);
    rt.state.settle();
    let titles: Vec<String> = toasts(&rt).into_iter().map(|t| t.0).collect();
    assert!(
        !titles.contains(&"Changed devbox's address".to_owned()),
        "{titles:?}"
    );
    assert!(
        titles.contains(&"Couldn't change devbox's address".to_owned()),
        "{titles:?}"
    );
    let why = rt.state.model.not_moved("devbox").expect("why");
    assert!(why.contains("vps went away"), "{why}");
    rt.state.step(110.0, model::Event::Tick);
    rt.state.settle();
    assert_eq!(devbox(&fake).target, "devbox");
    assert_moved_on(&mut rt, &dir);
}

#[test]
fn a_check_an_earlier_edit_left_behind_doesnt_block_the_next_one() {
    let (mut rt, fake, _) = runtime("address-leftover");
    {
        let mut core = fake.core();
        core.add(&model::moves::Entry {
            name: "devbox-check1".into(),
            address: "vps".into(),
            via: false,
            session: None,
            temporary: true,
        })
        .unwrap();
        let machines = core.machines.clone();
        drop(core);
        fake.set_machines(machines);
    }
    rt.state.settle();
    edit_address(&mut rt, "devbox", "vps");
    let m = devbox(&fake);
    assert_eq!((m.name.as_str(), m.target.as_str()), ("devbox", "vps"));
}

fn ssh_config(dir: &Path) -> PathBuf {
    let config = dir.join("ssh_config");
    std::fs::write(
        &config,
        "Host devbox\n  HostName 10.0.0.7\nHost box\n  User eli\n  HostName box.local\nHost vps\n",
    )
    .unwrap();
    config
}

#[test]
fn adding_a_machine_lists_the_ssh_hosts_not_added_yet_and_adds_the_one_picked() {
    let (mut rt, fake, dir) = runtime("add");
    rt.state.machines.ssh_config = Some(ssh_config(&dir));
    open(&mut rt, Popup::MachineAdd);
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));
    assert_eq!(text_of(&rt, "add-heading"), "From your ssh config");
    assert_eq!(text_of(&rt, "add-name-0"), "box");
    assert_eq!(text_of(&rt, "add-name-1"), "vps");
    assert_eq!(list(&rt).rows, 2);
    key(&mut rt, Key::Enter);
    assert_eq!(machine_calls(&fake), [MachineCall::Add("box".into())]);
    assert_eq!(list(&rt).popup, Popup::MachineAdd, "the dialog stays");
    assert!(toasts(&rt).contains(&("Added box".into(), String::new())));
    assert!(rt.state.model.world().machine(Some("box")).is_some());
    assert_eq!(text_of(&rt, "add-name-0"), "vps", "box is added now");

    type_text(&mut rt, "can@10.0.0.9");
    assert_eq!(text_of(&rt, "add-name-0"), "Add can@10.0.0.9");
    key(&mut rt, Key::Enter);
    assert_eq!(
        machine_calls(&fake).last(),
        Some(&MachineCall::Add("can@10.0.0.9".into()))
    );
    assert_eq!(rt.state.popup_field.text, "");
    assert_eq!(list(&rt).query, "");
    key(&mut rt, Key::Escape);
    assert_eq!(*rt.state.model.mode(), Mode::Normal);
}

#[test]
fn an_add_that_needs_answers_says_what_to_run_and_enter_copies_it() {
    let (mut rt, fake, dir) = runtime("add-fails");
    rt.state.machines.ssh_config = Some(ssh_config(&dir));
    fake.core().machine_fails.insert(
        "vps".into(),
        RpcError {
            code: -32000,
            message: "no herdr-core there".into(),
            kind: ErrorKind::HcMissing,
            hint: None,
            data: Default::default(),
        },
    );
    open(&mut rt, Popup::MachineAdd);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    assert_eq!(machine_calls(&fake), [MachineCall::Add("vps".into())]);
    assert!(
        text_of(&rt, "add-message-1").contains("Run `hc machine add vps` in a terminal"),
        "{}",
        text_of(&rt, "add-message-1")
    );
    assert_eq!(text_of(&rt, "add-state-1"), "⏎ copy");
    key(&mut rt, Key::Enter);
    assert_eq!(machine_calls(&fake).len(), 1, "Enter copies instead");
    assert!(toasts(&rt).contains(&("Copied".into(), "hc machine add vps".into())));

    fake.core().machine_fails.clear();
    key(&mut rt, Key::Escape);
    open(&mut rt, Popup::MachineAdd);
    assert_eq!(text_of(&rt, "add-state-1"), "⏎ add");
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    assert_eq!(
        machine_calls(&fake).last(),
        Some(&MachineCall::Add("vps".into()))
    );
    assert!(rt.state.model.world().machine(Some("vps")).is_some());
}

#[test]
fn the_palette_reaches_the_machine_dialogs() {
    let (mut rt, _, _) = runtime("palette");
    let rows = model::popups::palette_rows(&rt.state.model, "machines");
    let titles: Vec<&str> = rows.iter().map(|r| r.title.as_str()).collect();
    assert!(titles.contains(&"Machines"), "{titles:?}");
    assert!(titles.contains(&"Machine filter"), "{titles:?}");
    let add = model::popups::palette_rows(&rt.state.model, "add a machine");
    assert_eq!(add[0].title, "Add a machine");
    open(&mut rt, Popup::MachineAdd);
    assert_eq!(list(&rt).popup, Popup::MachineAdd);
}

#[test]
fn a_new_space_on_a_machine_that_needs_a_login_says_what_to_run_with_copy() {
    let (mut rt, _fake, _dir) = runtime("login-card");
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    rt.state
        .step(0.0, model::Action::SpaceNew(Some("omarchy".into())));
    frames(&mut rt, 2);
    let shown = rt.state.toasts.shown.last().expect("a toast").clone();
    assert_eq!(shown.toast.title, "omarchy needs a login: run");
    assert_eq!(shown.toast.body, "hc machine login omarchy");
    let copy = format!("toast-{}-copy", shown.id);
    let (x, y) = rt.find(&copy).expect("its Copy button");
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    frames(&mut rt, 2);
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("hc machine login omarchy")
    );
    let after = rt.state.toasts.shown.iter().find(|t| t.id == shown.id);
    assert!(
        after.is_some_and(|t| t.copied),
        "the card stays and says Copied"
    );
}
