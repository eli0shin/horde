use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures;
use herdr_frontend::link::{Fake, Offline};
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile, Round, Side, Strip};
use herdr_frontend::window::Keeper;
use herdr_frontend::{State, app};
use herdr_proto::types::MachineState;
use rune::{ElementInfo, Env, Runtime};

const SHORT: &str = "MacBook";
const LONG: &str = "elioshinskys-macbook-pro-14-inch-2026";

pub(crate) struct Pose {
    pub(crate) name: &'static str,
    pub(crate) size: (f32, f32),
    pub(crate) safe: [f32; 4],
    pub(crate) strip: Option<Strip>,
}

const fn beside(side: Side, top: f32, clear: f32, round: Round) -> Option<Strip> {
    Some(Strip::Side {
        side,
        edge: 27.667,
        top,
        clear,
        bottom: 20.0,
        round,
    })
}

const SHARP: Round = Round {
    top: 0.0,
    bottom: 0.0,
};

pub(crate) const POSES: [Pose; 8] = [
    Pose {
        name: "phone-upright",
        size: (402.0, 874.0),
        safe: [62.0, 0.0, 34.0, 0.0],
        strip: None,
    },
    Pose {
        name: "phone-sideways",
        size: (874.0, 402.0),
        safe: [0.0, 62.0, 21.0, 62.0],
        strip: None,
    },
    Pose {
        name: "duo-closed-upright",
        size: (466.0, 678.0),
        safe: [0.0, 84.0, 34.0, 0.0],
        strip: beside(Side::Right, 148.333, 15.0, SHARP),
    },
    Pose {
        name: "duo-closed-sideways",
        size: (678.0, 466.0),
        safe: [0.0, 0.0, 34.0, 84.0],
        strip: beside(
            Side::Left,
            82.0,
            0.0,
            Round {
                top: 59.0,
                bottom: 0.0,
            },
        ),
    },
    Pose {
        name: "duo-open-upright",
        size: (669.0, 951.0),
        safe: [82.0, 0.0, 34.0, 0.0],
        strip: Some(Strip::Top {
            clock: 48.0,
            right: 144.0,
            round: Round {
                top: 55.0,
                bottom: 55.0,
            },
        }),
    },
    Pose {
        name: "duo-open-sideways",
        size: (951.0, 669.0),
        safe: [0.0, 84.0, 34.0, 0.0],
        strip: beside(
            Side::Right,
            95.667,
            15.0,
            Round {
                top: 55.0,
                bottom: 55.0,
            },
        ),
    },
    Pose {
        name: "pad-upright",
        size: (744.0, 1133.0),
        safe: [24.0, 0.0, 20.0, 0.0],
        strip: None,
    },
    Pose {
        name: "pad-sideways",
        size: (1133.0, 744.0),
        safe: [24.0, 0.0, 20.0, 0.0],
        strip: None,
    },
];

fn runtime(pose: &Pose, fake: &Fake, machine: &str) -> Runtime<State> {
    let mut rt = unconnected(pose, machine);
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt);
    rt
}

pub(crate) fn unconnected(pose: &Pose, machine: &str) -> Runtime<State> {
    let phone = pose.name.starts_with("phone") || pose.name.starts_with("duo");
    let device = if phone { Device::Phone } else { Device::Pad };
    let mut rt = app().headless_runtime(pose.size, Env::new(true, 2.0));
    rt.state = State::new(Box::new(Offline), None, Keeper::default());
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
    let mut machines = Machines::default();
    machines.add(machine, "eli@macbook.local").unwrap();
    machines.last = Some(machine.into());
    rt.state
        .set_mobile(Mobile::new(device, machines, AppKey::default()));
    rt.state.window_sized(pose.size.0, pose.size.1);
    rt.set_safe_area(pose.safe);
    rt.update(|s, _| s.mobile_strip(pose.strip));
    frames(&mut rt);
    rt
}

pub(crate) fn frames(rt: &mut Runtime<State>) {
    for _ in 0..4 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
}

pub(crate) fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    let mut elements = rt.elements().into_iter();
    elements.find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn shows(rt: &mut Runtime<State>) -> bool {
    frames(rt);
    let [dot, word] =
        ["tab-reconnecting-dot", "tab-reconnecting"].map(|key| element(rt, key).is_some());
    assert_eq!(dot, word);
    word
}

/// `many_tabs_core`'s tabs on a machine the core reaches, under `name`.
fn relayed(name: &str) -> Fake {
    let fake = fixtures::many_tabs_core();
    let mut core = fake.core();
    core.machines = vec![fixtures::machine(name, name, MachineState::Connected)];
    let doc = core.docs.remove(&None).unwrap();
    core.docs.insert(Some(name.into()), doc);
    let own = std::mem::take(&mut core.terminals);
    let theirs = own.into_values().map(|t| {
        let address = format!("{name}/{}", t.address);
        (address.clone(), herdr_proto::Terminal { address, ..t })
    });
    core.terminals = theirs.collect();
    drop(core);
    fake
}

fn turn(fake: &Fake, state: MachineState) {
    let mut machines = fake.core().machines.clone();
    machines[0].state = state;
    fake.set_machines(machines);
}

fn in_the_top_bar(rt: &Runtime<State>, what: &str) {
    let placed = |key: &str| {
        let found = element(rt, key).unwrap_or_else(|| panic!("{what}: no {key}"));
        (found.rect, found)
    };
    let (bar, _) = placed("tabs");
    let (dot, drawn) = placed("tab-reconnecting-dot");
    let (word, reads) = placed("tab-reconnecting");
    let (name, named) = placed("tab-machine-name");
    let (tabs, _) = placed("tab-scroll");
    assert_eq!(reads.text.as_deref(), Some("reconnecting"));
    assert!(reads.text_style.is_some());
    assert_eq!(reads.text_style, named.text_style, "{what}");
    assert_eq!(reads.text_color, named.text_color, "{what}");
    assert_eq!(
        drawn.fill,
        rune::color::hex("#FF9F0A").unwrap(),
        "{what}: orange"
    );
    let end = |r: [f32; 4]| r[0] + r[2];
    assert!(end(tabs) <= dot[0], "{what}: {tabs:?} {dot:?}");
    assert!(end(dot) < word[0], "{what}: {dot:?} {word:?}");
    assert!(end(word) < name[0], "{what}: {word:?} {name:?}");
    assert!(end(name) <= end(bar) - 10.0, "{what}: {name:?} in {bar:?}");
    let middle = |r: [f32; 4]| r[1] + r[3] / 2.0;
    assert!((middle(word) - middle(name)).abs() < 0.6, "{what}");
    assert!((middle(word) - middle(dot)).abs() < 0.6, "{what}");
    assert!(!reads.text_cut, "{what}: the whole word, {word:?}");
    assert!(name[2] > 30.0, "{what}: some of the name, {name:?}");
    assert!(tabs[2] > 60.0, "{what}: some of the tabs, {tabs:?}");
}

#[test]
fn it_shows_from_the_connection_dropping_until_the_tab_is_back() {
    for pose in &POSES {
        for machine in [SHORT, LONG] {
            let what = format!("{} {machine}", pose.name);
            let fake = fixtures::many_tabs_core();
            let mut rt = runtime(pose, &fake, machine);
            assert!(!shows(&mut rt), "{what}: connected");
            let before = element(&rt, "tab-machine").unwrap().rect;

            fake.lose_connection();
            assert!(shows(&mut rt), "{what}: dropped");
            in_the_top_bar(&rt, &what);

            fake.core().hold_attaches = true;
            fake.come_back();
            assert!(shows(&mut rt), "{what}: the tab isn't back yet");
            fake.core().finish_attaches();
            assert!(!shows(&mut rt), "{what}: back");
            assert_eq!(element(&rt, "tab-machine").unwrap().rect, before, "{what}");
        }
    }
}

#[test]
fn it_shows_while_the_core_reaches_for_the_tabs_machine() {
    for pose in &POSES {
        for machine in ["devbox", LONG] {
            let what = format!("{} through {machine}", pose.name);
            let fake = relayed(machine);
            let mut rt = runtime(pose, &fake, SHORT);
            assert_eq!(
                element(&rt, "tab-machine-name").unwrap().text.as_deref(),
                Some(machine)
            );
            assert!(!shows(&mut rt), "{what}: connected");
            for state in [MachineState::Connecting, MachineState::Unreachable] {
                turn(&fake, state.clone());
                assert!(shows(&mut rt), "{what}: {state:?}");
                in_the_top_bar(&rt, &what);
            }
            for state in [MachineState::NeedsLogin, MachineState::NeedsUpdate] {
                turn(&fake, state.clone());
                assert!(!shows(&mut rt), "{what}: {state:?} waits for him");
            }
            turn(&fake, MachineState::Connected);
            assert!(!shows(&mut rt), "{what}: back");
        }
    }
}

#[test]
fn another_machine_out_of_reach_doesnt_show_it() {
    let fake = fixtures::many_tabs_core();
    fake.core().machines = vec![fixtures::machine(
        "devbox",
        "devbox",
        MachineState::Unreachable,
    )];
    let mut rt = runtime(&POSES[0], &fake, SHORT);
    assert!(!shows(&mut rt));
}

#[test]
fn a_slow_connection_shows_it_only_once_horde_gives_up_on_it() {
    for pose in &POSES {
        let fake = fixtures::many_tabs_core();
        let mut rt = runtime(pose, &fake, LONG);
        fake.wait(true);
        assert!(!shows(&mut rt), "{}: slow", pose.name);
        fake.replace(true);
        assert!(shows(&mut rt), "{}: dead", pose.name);
        in_the_top_bar(&rt, pose.name);
        fake.wait(false);
        fake.replace(false);
        assert!(!shows(&mut rt), "{}: it answered", pose.name);
    }
}

#[test]
fn a_tab_opened_or_come_back_to_on_a_working_connection_doesnt_show_it() {
    let fake = fixtures::many_tabs_core();
    let mut rt = runtime(&POSES[0], &fake, SHORT);
    fake.core().hold_attaches = true;
    rt.update(|s, tx| s.act(model::Action::ShowTab("tb-07".into()), tx));
    assert!(!shows(&mut rt), "its first attach is on the way");
    fake.core().finish_attaches();
    frames(&mut rt);
    fake.core().hold_attaches = true;
    rt.state.pause();
    rt.state.resume();
    assert!(!shows(&mut rt), "back in Horde");
}

#[test]
fn a_tab_whose_terminal_refuses_shows_it_until_it_attaches() {
    let fake = fixtures::many_tabs_core();
    let mut rt = runtime(&POSES[0], &fake, SHORT);
    fake.core().refuse_attaches = Some("no answer".into());
    fake.drop_connection();
    assert!(shows(&mut rt));
    fake.core().refuse_attaches = None;
    for _ in 0..60 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    assert!(!shows(&mut rt));
}

#[test]
fn a_peek_at_another_machine_out_of_reach_doesnt_show_it() {
    let fake = fixtures::many_tabs_core();
    let peeked = "devbox/t99";
    {
        let mut core = fake.core();
        let devbox = fixtures::machine("devbox", "devbox", MachineState::Unreachable);
        core.machines = vec![devbox];
        core.terminals
            .insert(peeked.into(), fixtures::terminal(peeked, 80, 24));
    }
    let mut rt = runtime(&POSES[0], &fake, SHORT);
    fake.core().refuse_attaches = Some("unavailable".into());
    rt.update(|s, tx| s.act(model::Action::Peek(peeked.into()), tx));
    assert!(!shows(&mut rt));
    assert_eq!(rt.state.model.peeked(), Some(peeked));
    let tried = fake.core().attaches.iter().any(|a| a.terminal == peeked);
    assert!(tried, "its attach was refused");
}
