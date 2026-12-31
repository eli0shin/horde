use std::time::{Duration, Instant};

use crate::support::IsolatedCore;
use herdr_client::{ConnectOptions, Connection};
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{pane, split, tab};
use herdr_frontend::link::{Link, Live};
use herdr_frontend::state::Attach;
use herdr_frontend::{SIZE, State, app};
use herdr_proto::methods::{DocGet, DocSet, MachineList, TerminalRun};
use herdr_proto::types::MachineState;
use model::machines::{MachineAction, MachineCall};
use model::{Action, Popup};
use rune::{Env, Runtime};
use serde_json::json;

const WAIT: Duration = Duration::from_secs(60);

fn until(rt: &mut Runtime<State>, what: &str, mut done: impl FnMut(&mut Runtime<State>) -> bool) {
    let deadline = Instant::now() + WAIT;
    loop {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
        if done(rt) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn text_of(rt: &Runtime<State>, address: &str) -> String {
    rt.state
        .viewers
        .get(address)
        .and_then(|v| v.pane.as_ref())
        .map(|p| p.snapshot.text())
        .unwrap_or_default()
}

fn label(rt: &Runtime<State>, key: &str) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .and_then(|e| e.label.or(e.text))
}

fn state_of(rt: &Runtime<State>, machine: &str) -> Option<MachineState> {
    let m = rt.state.model.world().machine(Some(machine))?;
    m.status.as_ref().map(|v| v.state.clone())
}

/// `there` runs a session, and `here` shows it as devbox's.
struct Relayed {
    here: IsolatedCore,
    there: IsolatedCore,
    address: String,
}

fn relayed() -> Option<Relayed> {
    relayed_over(IsolatedCore::via)
}

fn relayed_over(way: impl Fn(&IsolatedCore) -> String) -> Option<Relayed> {
    let here = IsolatedCore::new()?;
    let there = IsolatedCore::new()?;
    let added = here.hc(&[
        "machine",
        "add",
        "--via",
        &way(&there),
        "--name",
        "devbox",
        "--json",
    ]);
    assert!(
        added.status.success(),
        "hc machine add: {}{}",
        String::from_utf8_lossy(&added.stdout),
        String::from_utf8_lossy(&added.stderr)
    );

    let conn = Connection::open(&here.transport(), &ConnectOptions::default()).expect("connect");
    let script = "printf '\\033]7501;state=working:app=claude\\033\\\\'; \
                  printf 'remote-ready\\n'; exec cat";
    let address = conn
        .call(TerminalRun {
            argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
            on: Some("devbox".into()),
            keep: true,
            ..Default::default()
        })
        .wait()
        .expect("terminal.run on devbox")
        .terminal
        .address;
    let local = address.strip_prefix("devbox/").expect("a devbox address");
    let read = conn
        .call(DocGet {
            name: "herdr-app".into(),
            on: Some("devbox".into()),
            ..Default::default()
        })
        .wait()
        .expect("doc.get on devbox");
    let doc = json!({"spaces": [{
        "id": "sp-r", "name": "remote", "folder": "/tmp",
        "tabs": [tab("tb-r", "work", split("tb-r", "row", vec![pane("pn-r", local)]))],
    }]});
    conn.call(DocSet {
        name: "herdr-app".into(),
        value: doc,
        version: read.version,
        on: Some("devbox".into()),
        ..Default::default()
    })
    .wait()
    .expect("doc.set on devbox");
    Some(Relayed {
        here,
        there,
        address,
    })
}

#[test]
fn a_program_there_opens_its_picture_in_this_window() {
    let Some(Relayed {
        here,
        there,
        address,
    }) = relayed()
    else {
        return;
    };
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(here.transport())));
    until(&mut rt, "devbox's layout", |rt| {
        rt.state.model.world().space("devbox/sp-r").is_some()
    });
    rt.state.step(0.0, Action::ShowSpace("devbox/sp-r".into()));
    until(&mut rt, "this window to own its terminal", |rt| {
        let t = rt.state.model.world().terminal(&address);
        t.and_then(|t| herdr_shared::labels::owner(&t.labels)) == Some(rt.state.model.window_id())
    });

    let folder = there.folder().join("two words");
    std::fs::create_dir(&folder).unwrap();
    let picture = folder.join("chart.png");
    let bytes = herdr_frontend::fixtures::noise(700, 500);
    assert!(bytes.len() > 2 * model::pictures::PIECE, "several pieces");
    std::fs::write(&picture, &bytes).unwrap();
    let list = folder.join("list.json");
    let gone = folder.join("gone.png");
    std::fs::write(
        &list,
        json!({"pictures": [picture, gone], "at": 0}).to_string(),
    )
    .unwrap();
    let local = address.strip_prefix("devbox/").unwrap();
    let label = format!("herdr.open_picture=n1 {}", list.display());
    assert!(there.hc(&["label", local, &label]).status.success());

    until(&mut rt, "the picture", |rt| {
        let drawn = |e: &rune::ElementInfo| e.key.as_deref() == Some("picture-image");
        rt.elements().iter().any(drawn)
    });
    let shown = rt.state.model.pictures().and_then(|p| p.picture());
    assert!(shown.unwrap().unwrap()[..] == bytes[..], "byte for byte");
    rt.state.step(0.0, Action::Popup(model::PopupAction::Down));
    until(&mut rt, "why the other can't be shown", |rt| {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Can't open the picture: No such file or directory"))
    });
}

#[test]
fn a_session_goes_on_through_another_core_with_what_was_held_for_it() {
    let Some(Relayed {
        here,
        there,
        address,
    }) = relayed()
    else {
        return;
    };
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(there.transport())));
    let local = address.strip_prefix("devbox/").unwrap().to_owned();
    let typed = |rt: &mut Runtime<State>, text: &str| {
        for c in text.chars() {
            rt.key(rune::KeyEvent {
                key: rune::Key::Text(c.to_string()),
                mods: rune::Mods::default(),
            });
            rt.frame(1.0 / 60.0);
        }
    };
    until(&mut rt, "its pane to be in use", |rt| {
        rt.state.in_use() == Some(local.as_str())
    });
    typed(&mut rt, "one-");
    until(&mut rt, "the first letters to echo", |rt| {
        text_of(rt, &local).contains("one-")
    });
    until(&mut rt, "the core to have them", |rt| {
        rt.state.all_arrived()
    });
    rt.state.waiting = true;
    typed(&mut rt, "two-");

    let mut link: Box<dyn Link> = Box::new(Live::new(here.transport()));
    link.start(std::sync::Arc::new(|| {}));
    until(&mut rt, "the other core", |_| link.connected());
    let mut next = State::default();
    next.with_settings(Settings::fixture());
    next.connect(link);
    State::setup(&mut next, std::sync::Arc::new(|| {}));
    let place = rt.state.place();
    assert!(place.is_some());
    until(&mut rt, "its layout", |rt| {
        next.follow_behind(&rt.state);
        next.answered() && next.model.found(place.as_ref())
    });
    let mut behind = next.viewers.values();
    assert!(behind.all(|v| matches!(v.attach, Attach::Want { .. })));
    let carried = rt.state.model.carried_to(&next.model).unwrap();
    let moved = next.take_over(&mut rt.state, place.as_ref(), carried);
    assert_eq!(moved.get(&local), Some(&address));
    rt.state = next;

    until(&mut rt, "its pane to be in use here", |rt| {
        rt.state.in_use() == Some(address.as_str())
    });
    typed(&mut rt, "three");
    until(&mut rt, "all of it to echo", |rt| {
        text_of(rt, &address).contains("three")
    });
    assert!(text_of(&rt, &address).contains("one-two-three"));
}

#[test]
fn the_top_bar_says_reconnecting_until_the_core_reaches_the_tabs_machine_again() {
    let Some(Relayed {
        here,
        there,
        address,
    }) = relayed_over(|there| {
        let folder = there.folder();
        std::fs::write(folder.join("up"), "").unwrap();
        let script = format!(
            "#!/bin/sh\ncd '{}' && [ -e up ] || exit 1\necho $$ > pid\nexec {} \"exec $*\"\n",
            folder.display(),
            there.via()
        );
        std::fs::write(folder.join("way"), script).unwrap();
        format!("sh {}", folder.join("way").display())
    })
    else {
        return;
    };
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(here.transport())));
    until(&mut rt, "devbox's layout", |rt| {
        rt.state.model.world().space("devbox/sp-r").is_some()
    });
    rt.state.step(0.0, Action::ShowSpace("devbox/sp-r".into()));
    until(&mut rt, "devbox's terminal to draw", |rt| {
        text_of(rt, &address).contains("remote-ready")
    });
    let says = |rt: &Runtime<State>| label(rt, "tab-reconnecting");
    assert_eq!(says(&rt), None);

    let up = there.folder().join("up");
    std::fs::remove_file(&up).unwrap();
    let pid = std::fs::read_to_string(there.folder().join("pid")).unwrap();
    let killed = std::process::Command::new("kill").arg(pid.trim()).status();
    assert!(killed.expect("kill").success());
    until(&mut rt, "it to say so", |rt| {
        says(rt).as_deref() == Some("reconnecting")
    });
    assert_eq!(label(&rt, "tab-machine-name").as_deref(), Some("devbox"));
    until(&mut rt, "a try to fail", |rt| {
        state_of(rt, "devbox") == Some(MachineState::Unreachable)
    });
    assert!(says(&rt).is_some(), "the core goes on trying");

    std::fs::write(&up, "").unwrap();
    until(&mut rt, "the tab to be back", |rt| says(rt).is_none());
    assert_eq!(state_of(&rt, "devbox"), Some(MachineState::Connected));
    until(&mut rt, "its pane to be in use", |rt| {
        rt.state.in_use() == Some(address.as_str())
    });
    drop(rt);
    drop((here, there));
}

#[test]
fn another_machines_layout_terminals_and_line_come_through_the_local_core() {
    let Some(Relayed {
        here,
        there,
        address,
    }) = relayed()
    else {
        return;
    };

    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(here.transport())));

    until(&mut rt, "devbox's layout", |rt| {
        rt.state.model.world().space("devbox/sp-r").is_some()
    });
    rt.state.step(0.0, Action::ShowSpace("devbox/sp-r".into()));
    until(&mut rt, "devbox's terminal to draw", |rt| {
        text_of(rt, &address).contains("remote-ready")
    });
    assert_eq!(label(&rt, "tab-machine-name").as_deref(), Some("devbox"));
    let hello = rt.state.hello.clone().expect("the local core's hello");
    assert!(!hello.core.id.is_empty());

    until(&mut rt, "devbox's pane to be in use", |rt| {
        rt.state.in_use() == Some(address.as_str())
    });
    for c in "over-there".chars() {
        rt.key(rune::KeyEvent {
            key: rune::Key::Text(c.to_string()),
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
    }
    until(&mut rt, "the typed text to echo from devbox", |rt| {
        text_of(rt, &address).contains("over-there")
    });

    until(&mut rt, "devbox's agent in the list", |rt| {
        rt.state.list.machines.get("devbox") == Some(&1)
    });
    rt.state.step(0.0, Action::Open(Popup::AgentMachines));
    until(&mut rt, "the filter's rows", |rt| {
        label(rt, "am-label-2").as_deref() == Some("devbox")
    });
    assert_eq!(label(&rt, "am-count-2").as_deref(), Some("1 agent"));
    assert!(label(&rt, "am-offline").is_none(), "devbox is connected");
    rt.state.step(0.0, model::Event::PopupCursor(2));
    rt.state
        .step(0.0, Action::Popup(model::PopupAction::Toggle));
    until(&mut rt, "devbox's agent to leave the list", |rt| {
        rt.state.list.rows_order.iter().all(|a| a != &address)
    });
    assert!(rt.state.shared.hidden_machines().contains("devbox"));
    rt.state.step(0.0, Action::Popup(model::PopupAction::Close));

    rt.state.step(0.0, Action::Open(Popup::Machines));
    until(&mut rt, "the Machines dialog", |rt| {
        label(rt, "machine-name-1").as_deref() == Some("devbox")
    });
    let detail = label(&rt, "machine-detail-1").unwrap();
    assert!(detail.contains("connected"), "{detail}");
    assert!(
        detail.contains(&format!("hc {}", hello.version)),
        "{detail}"
    );
    assert_eq!(
        label(&rt, "machine-detail-0"),
        Some(format!("Connected · hc {}", hello.version))
    );
    rt.state.step(0.0, Action::Popup(model::PopupAction::Close));

    rt.state.step(
        0.0,
        Action::Machine(MachineAction::Connect("devbox".into())),
    );
    until(&mut rt, "machine.connect", |rt| {
        rt.state.machines.busy.is_empty()
    });
    assert!(rt.state.toasts.shown.is_empty(), "connecting worked");

    rt.state.step(
        0.0,
        Action::Machine(MachineAction::Add(
            "nobody@herdr-frontend-test.invalid".into(),
        )),
    );
    until(&mut rt, "machine.add to fail", |rt| {
        rt.state.machines.busy.is_empty()
    });
    let failure = rt
        .state
        .machines
        .failed
        .get("nobody@herdr-frontend-test.invalid")
        .expect("a failure");
    assert!(!failure.message.is_empty());
    assert!(
        rt.state
            .model
            .world()
            .machine(Some("herdr-frontend-test.invalid"))
            .is_none()
    );

    rt.state
        .step(0.0, Action::Machine(MachineAction::Rename("devbox".into())));
    rt.state
        .step(0.0, Action::Popup(model::PopupAction::Query("box2".into())));
    rt.state
        .step(0.0, Action::Popup(model::PopupAction::Choose));
    until(&mut rt, "the rename to show", |rt| {
        state_of(rt, "box2").is_some() && state_of(rt, "devbox").is_none()
    });
    until(&mut rt, "its space under the new name", |rt| {
        rt.state.model.world().space("box2/sp-r").is_some()
    });
    rt.state
        .step(0.0, Action::Machine(MachineAction::Remove("box2".into())));
    rt.state
        .step(0.0, Action::Popup(model::PopupAction::Choose));
    until(&mut rt, "box2 to be forgotten", |rt| {
        state_of(rt, "box2").is_none()
    });
    assert!(rt.state.model.world().space("box2/sp-r").is_none());
    let said: Vec<String> = rt
        .state
        .toasts
        .shown
        .iter()
        .map(|t| t.toast.title.clone())
        .collect();
    assert!(
        said.contains(&MachineCall::Remove("box2".into()).done()),
        "{said:?}"
    );
    drop(rt);
    drop(here);
    drop(there);
}

#[test]
fn a_programs_copy_on_another_machine_is_copied_here_once() {
    let Some(Relayed {
        here,
        there,
        address,
    }) = relayed()
    else {
        return;
    };
    let board = rune::clipboard::memory();
    let copied = || board.text().map(|text| text.to_string());
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.use_clipboard(&board);
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(here.transport())));
    until(&mut rt, "devbox's layout", |rt| {
        rt.state.model.world().space("devbox/sp-r").is_some()
    });
    rt.state.step(0.0, Action::ShowSpace("devbox/sp-r".into()));
    let attached = |rt: &Runtime<State>| {
        let viewer = rt.state.viewers.get(&address);
        viewer.is_some_and(|v| v.attach == Attach::Attached)
    };
    // The program is `cat`: what it's sent, it prints.
    let prints = |rt: &mut Runtime<State>, line: &str, shows: &str| {
        until(rt, "devbox's terminal", |rt| {
            attached(rt) && text_of(rt, &address).contains("remote-ready")
        });
        rt.state.viewers[&address].terminal.input(line);
        until(rt, shows, |rt| {
            text_of(rt, &address).matches(shows).count() >= 2
        });
        // A copy may come a frame behind the text after it.
        for _ in 0..3 {
            rt.invalidate();
            rt.frame(1.0 / 60.0);
        }
    };

    prints(&mut rt, "\x1b]52;c;dGhlcmU=\x1b\\copied-it\n", "copied-it");
    assert_eq!(copied().as_deref(), Some("there"));
    board.set_text("newer");

    here.restart();
    until(&mut rt, "the connection to drop", |rt| !attached(rt));
    prints(&mut rt, "reconnected\n", "reconnected");
    assert_eq!(copied().as_deref(), Some("newer"), "after a reconnect");

    let conn = Connection::open(&there.transport(), &ConnectOptions::default()).expect("connect");
    let layout = || {
        let name = "herdr-app".into();
        let get = DocGet {
            name,
            ..Default::default()
        };
        conn.call(get).wait().expect("doc.get on devbox")
    };
    let lay_out = |value| {
        let set = DocSet {
            name: "herdr-app".into(),
            value,
            version: layout().version,
            ..Default::default()
        };
        conn.call(set).wait().expect("doc.set on devbox");
    };
    let open = layout().value;
    lay_out(json!({"spaces": []}));
    until(&mut rt, "the tab to close", |rt| {
        !rt.state.viewers.contains_key(&address)
    });
    lay_out(open);
    prints(&mut rt, "opened-again\n", "opened-again");
    assert!(text_of(&rt, &address).contains("copied-it"));
    assert_eq!(copied().as_deref(), Some("newer"), "after opening it again");
    drop(rt);
    drop((here, there));
}

fn toasts(rt: &Runtime<State>) -> Vec<(String, String)> {
    let shown = rt.state.toasts.shown.iter();
    shown
        .map(|t| (t.toast.title.clone(), t.toast.body.clone()))
        .collect()
}

fn edit_address(rt: &mut Runtime<State>, machine: &str, to: &str) {
    rt.state
        .step(0.0, Action::Machine(MachineAction::Address(machine.into())));
    rt.state
        .step(0.0, Action::Popup(model::PopupAction::Query(to.into())));
    rt.state
        .step(0.0, Action::Popup(model::PopupAction::Choose));
    let mut kept = true;
    until(rt, "the edit to end", |rt| {
        let shown = rt.state.model.active_space().map(|s| s.id.as_str());
        kept &= shown == Some("devbox/sp-r");
        !rt.state.model.moving(machine)
    });
    assert!(kept, "its space stayed on screen all along");
}

#[test]
fn an_edited_address_moves_the_machine_with_its_layout_and_terminals() {
    let (Some(here), Some(there), Some(other)) = (
        IsolatedCore::new(),
        IsolatedCore::new(),
        IsolatedCore::new(),
    ) else {
        return;
    };
    let up = there.folder().join("old-address-works");
    std::fs::write(&up, "").unwrap();
    let old_way = there.folder().join("old-way");
    let script = format!(
        "#!/bin/sh\n[ -e '{}' ] || exit 1\nexec {} \"$@\"\n",
        up.display(),
        there.via()
    );
    std::fs::write(&old_way, script).unwrap();
    let old_way = format!("sh {}", old_way.display());
    let session = other.session().to_owned();
    for (name, via, extra) in [
        ("devbox", old_way.clone(), vec![]),
        ("spare", other.via(), vec!["--session", &session]),
    ] {
        let mut args = vec!["machine", "add", "--via", &via, "--name", name, "--json"];
        args.extend(extra);
        let added = here.hc(&args);
        assert!(
            added.status.success(),
            "hc machine add: {}{}",
            String::from_utf8_lossy(&added.stdout),
            String::from_utf8_lossy(&added.stderr)
        );
    }
    let conn = Connection::open(&here.transport(), &ConnectOptions::default()).expect("connect");
    let address = conn
        .call(TerminalRun {
            argv: ["/bin/sh", "-c", "printf 'remote-ready\\n'; exec cat"]
                .map(str::to_owned)
                .into(),
            on: Some("devbox".into()),
            keep: true,
            ..Default::default()
        })
        .wait()
        .expect("terminal.run on devbox")
        .terminal
        .address;
    let layout = || {
        conn.call(DocGet {
            name: "herdr-app".into(),
            on: Some("devbox".into()),
            ..Default::default()
        })
        .wait()
        .expect("doc.get on devbox")
    };
    let local = address.strip_prefix("devbox/").expect("a devbox address");
    conn.call(DocSet {
        name: "herdr-app".into(),
        value: json!({"spaces": [{
            "id": "sp-r", "name": "remote", "folder": "/tmp",
            "tabs": [tab("tb-r", "work", split("tb-r", "row", vec![pane("pn-r", local)]))],
        }]}),
        version: layout().version,
        on: Some("devbox".into()),
        ..Default::default()
    })
    .wait()
    .expect("doc.set on devbox");
    let before = layout();
    let listed = || {
        let list = conn.call(MachineList::default()).wait().expect("the list");
        let mut machines: Vec<_> = list.machines.into_iter().map(|m| m.machine).collect();
        machines.sort_by(|a, b| a.name.cmp(&b.name));
        machines
    };

    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(here.transport())));
    until(&mut rt, "devbox's layout", |rt| {
        rt.state.model.world().space("devbox/sp-r").is_some()
    });
    rt.state.step(0.0, Action::ShowSpace("devbox/sp-r".into()));
    until(&mut rt, "devbox's terminal to draw", |rt| {
        text_of(rt, &address).contains("remote-ready")
    });

    let was = listed();
    edit_address(&mut rt, "devbox", "false");
    assert_eq!(listed(), was, "an unreachable address changes nothing");
    let why = rt.state.model.not_moved("devbox").expect("why").to_owned();
    assert!(why.contains("cannot reach false"), "{why}");
    rt.state.step(0.0, Action::Popup(model::PopupAction::Close));

    let spare = format!("env ELSEWHERE=1 {}", other.via());
    edit_address(&mut rt, "devbox", &spare);
    assert_eq!(listed(), was, "another machine's address changes nothing");
    let why = rt.state.model.not_moved("devbox").expect("why").to_owned();
    assert!(why.contains("spare answers there"), "{why}");
    rt.state.step(0.0, Action::Popup(model::PopupAction::Close));
    assert_eq!(layout(), before);

    std::fs::remove_file(&up).unwrap();
    edit_address(&mut rt, "devbox", &there.via());
    assert!(
        toasts(&rt).contains(&("Changed devbox's address".into(), there.via())),
        "{:?}",
        toasts(&rt)
    );
    let now = listed();
    let mut wanted = was.clone();
    wanted[0].target = there.via();
    assert_eq!(now, wanted, "only the address changed");
    until(&mut rt, "devbox's terminal to draw again", |rt| {
        text_of(rt, &address).contains("remote-ready")
    });
    until(&mut rt, "the space to settle", |rt| {
        state_of(rt, "devbox") == Some(MachineState::Connected)
    });
    for _ in 0..50 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(layout(), before, "its layout was never written");
    assert_eq!(
        rt.state.model.active_space().map(|s| s.id.as_str()),
        Some("devbox/sp-r")
    );

    edit_address(&mut rt, "spare", &spare);
    wanted[1].target = spare;
    assert_eq!(wanted[1].session.as_deref(), Some(session.as_str()));
    assert_eq!(listed(), wanted, "its session is kept");
    drop(rt);
    drop(conn);
    drop(here);
    drop((there, other));
}
