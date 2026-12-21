use crate::support;

use std::collections::{BTreeMap, BTreeSet};

use herdr_proto::methods::TerminalLabel;
use herdr_proto::types::{MachineState, MachineView};
use herdr_proto::{StatusState, Terminal, TerminalState};
use herdr_shared::Displayed;
use herdr_shared::labels::SINCE;
use model::agents::{
    self, AgentRow, Branch, Empty, Input, List, Program, Row, Sort, SubRow, Tracker, Tree,
};
use model::{Action, Event, Model, Request, TerminalUpdate};
use serde_json::{Value, json};
use support::*;

use StatusState::*;

const NOW: u64 = 1_800_000_000_000;

fn program(t: &Terminal) -> Program {
    match t
        .status
        .as_ref()
        .map(|s| s.app.as_str())
        .filter(|a| !a.is_empty())
    {
        Some(app) => Program {
            key: app.into(),
            name: if app == "pi" { "Pi".into() } else { app.into() },
            agent: true,
        },
        None => Program {
            key: t.argv.first().cloned().unwrap_or_else(|| "shell".into()),
            name: t.argv.first().cloned().unwrap_or_else(|| "zsh".into()),
            agent: false,
        },
    }
}

struct Opts {
    sort: Sort,
    hidden: BTreeSet<String>,
    colors: BTreeMap<String, String>,
    now: u64,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            sort: Sort::Priority,
            hidden: BTreeSet::new(),
            colors: BTreeMap::new(),
            now: NOW,
        }
    }
}

fn build(tracker: &mut Tracker, m: &Model, o: &Opts) -> List {
    tracker.build(
        m,
        &Input {
            sort: o.sort,
            sort_value: Some(o.sort.as_str()),
            hidden_machines: &o.hidden,
            space_colors: &o.colors,
            now_ms: o.now,
            program: &program,
            peeked: None,
        },
    )
}

fn agent_of(app: &str, address: &str, state: StatusState) -> Terminal {
    let mut t = agent(address, state);
    t.status.as_mut().unwrap().app = app.into();
    t
}

fn named_tab(id: &str, name: &str, children: Vec<Value>) -> Value {
    let mut t = tab(id, children);
    t["name"] = json!(name);
    t
}

fn named_space(id: &str, name: &str, tabs: Vec<Value>) -> Value {
    let mut s = space(id, tabs);
    s["name"] = json!(name);
    s
}

fn lines(list: &List) -> Vec<String> {
    list.rows
        .iter()
        .map(|r| match r {
            Row::Header(h) => match h.count {
                Some(n) => format!("# {} {n}", h.label),
                None => format!("# {}", h.label),
            },
            Row::Agent(a) => format!(
                "{}{} [{}] {}",
                match a.line {
                    Some(Branch::Middle) => "├ ",
                    Some(Branch::Last) => "└ ",
                    None => "",
                },
                a.title,
                a.status.as_str(),
                a.label
            ),
            Row::Sub(s) => format!("  {}", s.name),
        })
        .collect()
}

fn agent_rows(list: &List) -> Vec<&AgentRow> {
    list.rows
        .iter()
        .filter_map(|r| match r {
            Row::Agent(a) => Some(a.as_ref()),
            _ => None,
        })
        .collect()
}

fn row<'a>(list: &'a List, address: &str) -> &'a AgentRow {
    agent_rows(list)
        .into_iter()
        .find(|a| a.address == address)
        .unwrap_or_else(|| panic!("no row for {address}"))
}

fn subs(list: &List) -> Vec<&SubRow> {
    list.rows
        .iter()
        .filter_map(|r| match r {
            Row::Sub(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn update(m: &mut Model, core: &mut Core, terminals: Vec<Terminal>) {
    for t in &terminals {
        core.terminals.insert(t.address.clone(), t.clone());
    }
    drive(
        m,
        core,
        Event::Terminals(TerminalUpdate {
            terminals,
            ..Default::default()
        }),
    );
}

fn two_spaces() -> Core {
    let doc = doc(vec![
        named_space(
            "sp1",
            "work",
            vec![
                tab("tb0", vec![pane("p0", "t0")]),
                named_tab("tb1", "api", vec![pane("p1", "t1")]),
                tab("tb2", vec![pane("p2", "t2")]),
            ],
        ),
        named_space(
            "sp2",
            "notes",
            vec![
                tab("tb3", vec![pane("p3", "t3")]),
                tab("tb4", vec![pane("p4", "t4")]),
            ],
        ),
    ]);
    Core::new(
        doc,
        vec![
            shell("t0", "/home/me/code/x"),
            agent_of("claude", "t1", Working),
            agent_of("codex", "t2", Blocked),
            shell("t3", "/home/me/code/x"),
            agent_of("claude", "t4", Idle),
        ],
    )
}

#[test]
fn priority_sorts_by_rank_into_sections_with_counts_and_numbers_every_row() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Needs you 1",
            "codex [blocked] 1",
            "# Working 1",
            "api [working] 2",
            "# Idle 1",
            "claude [idle] 3",
        ]
    );
    let headers: Vec<_> = list
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Header(h) => Some((h.first, h.status)),
            _ => None,
        })
        .collect();
    assert_eq!(
        headers,
        [
            (true, Some(Displayed::Blocked)),
            (false, Some(Displayed::Working)),
            (false, None),
        ]
    );
    assert_eq!(list.rows_order, ["t2", "t1", "t4"]);
    assert_eq!(list.nav, list.rows_order);
    let codex = row(&list, "t2");
    assert_eq!(codex.space.as_deref(), Some("work"));
    assert!(codex.compact);
    assert_eq!(codex.machine, None);
    let colors = list.space_colors.clone().expect("assigned");
    assert_eq!(colors["sp1"], "ansi6");
    assert_eq!(colors["sp2"], "ansi3");
    assert_eq!(codex.space_color.as_deref(), Some("#59bbb0"));
    assert_eq!(list.empty, None);

    update(&mut m, &mut core, vec![agent_of("claude", "t1", Blocked)]);
    let list = build(
        &mut tracker,
        &m,
        &Opts {
            now: NOW + 5_000,
            colors,
            ..Opts::default()
        },
    );
    assert_eq!(list.rows_order, ["t1", "t2", "t4"]);
    assert_eq!(list.space_colors, None, "nothing new to store");
}

#[test]
fn grouped_view_heads_each_space_in_model_order_and_leaves_the_space_out_of_rows() {
    let mut core = two_spaces();
    let m = connected(&mut core);
    let list = build(
        &mut Tracker::default(),
        &m,
        &Opts {
            sort: Sort::Grouped,
            ..Opts::default()
        },
    );
    assert_eq!(
        lines(&list),
        [
            "# work",
            "api [working] 1",
            "codex [blocked] 2",
            "# notes",
            "claude [idle] 3"
        ]
    );
    let api = row(&list, "t1");
    assert_eq!(api.space, None, "the header names it");
    assert!(!api.compact, "the full Needs you pill outside priority");
}

#[test]
fn pinned_agents_come_first_under_their_own_header() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    let mut pinned = agent_of("claude", "t4", Idle);
    pinned.labels.insert("herdr.pinned".into(), "1".into());
    update(&mut m, &mut core, vec![pinned]);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Pinned 1",
            "claude [idle] 1",
            "# Needs you 1",
            "codex [blocked] 2",
            "# Working 1",
            "api [working] 3",
        ]
    );
    let row = row(&list, "t4");
    assert!(row.pinned && !row.compact);
    assert_eq!(row.space.as_deref(), Some("notes"));
}

fn chief(app: &str, address: &str, state: StatusState) -> Terminal {
    let mut t = agent_of(app, address, state);
    t.labels.insert(agents::CHIEF_LABEL.into(), "1".into());
    t
}

#[test]
fn a_chief_of_staff_sits_above_pinned_and_needs_you_in_every_sort() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    let mut pinned = agent_of("claude", "t4", Idle);
    pinned.labels.insert("herdr.pinned".into(), "1".into());
    let mut pinned_chief = chief("pi", "t1", Working);
    pinned_chief
        .labels
        .insert("herdr.pinned".into(), "1".into());
    update(&mut m, &mut core, vec![pinned, pinned_chief]);
    let mut tracker = Tracker::default();
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "api [working] 1",
            "# Pinned 1",
            "claude [idle] 2",
            "# Needs you 1",
            "codex [blocked] 3",
        ]
    );
    assert!(matches!(&list.rows[1], Row::Header(h) if !h.first));
    let t1 = row(&list, "t1");
    assert!(t1.chief && !t1.compact);
    assert_eq!(t1.space.as_deref(), Some("work"));
    assert!(!row(&list, "t4").chief);

    let list = build(
        &mut tracker,
        &m,
        &Opts {
            sort: Sort::Grouped,
            ..Opts::default()
        },
    );
    assert_eq!(
        lines(&list),
        [
            "api [working] 1",
            "# Pinned",
            "claude [idle] 2",
            "# work",
            "codex [blocked] 3",
        ]
    );
    assert_eq!(row(&list, "t1").space.as_deref(), Some("work"));
}

#[test]
fn a_chief_of_staff_goes_back_to_its_place_once_its_label_is_gone() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    update(&mut m, &mut core, vec![chief("pi", "t4", Idle)]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(list.rows_order, ["t4", "t2", "t1"]);

    update(&mut m, &mut core, vec![agent_of("pi", "t4", Idle)]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(list.rows_order, ["t2", "t1", "t4"]);
    assert!(!row(&list, "t4").chief);

    update(&mut m, &mut core, vec![chief("claude", "t4", Idle)]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(list.rows_order, ["t2", "t1", "t4"], "only Pi is a Chief");
}

#[test]
fn chiefs_of_staff_go_local_first_then_remote_in_the_cores_machine_order() {
    let mut core = two_spaces();
    for (machine, id) in [("devbox", "t9"), ("work-mac", "t8")] {
        let address = format!("{machine}/{id}");
        core.terminals
            .insert(address.clone(), chief("pi", &address, Blocked));
        core.docs.insert(
            Some(machine.into()),
            (
                doc(vec![named_space(
                    &format!("sp-{id}"),
                    machine,
                    vec![tab(&format!("tb-{id}"), vec![pane(&format!("p-{id}"), id)])],
                )]),
                1,
            ),
        );
    }
    let mut m = connected(&mut core);
    let views = ["work-mac", "devbox"].map(|name| {
        let mut view = MachineView {
            state: MachineState::Connected,
            ..Default::default()
        };
        view.machine.name = name.into();
        view
    });
    drive(&mut m, &mut core, Event::Machines(views.to_vec()));
    update(&mut m, &mut core, vec![chief("pi", "t4", Idle)]);
    let mut tracker = Tracker::default();
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        list.rows_order,
        ["t4", "work-mac/t8", "devbox/t9", "t2", "t1"]
    );

    let hidden: BTreeSet<String> = ["work-mac".to_owned()].into();
    let list = build(
        &mut tracker,
        &m,
        &Opts {
            hidden,
            ..Opts::default()
        },
    );
    assert_eq!(list.rows_order, ["t4", "devbox/t9", "t2", "t1"]);
}

#[test]
fn hidden_machines_leave_the_list_and_say_so_when_nothing_is_left() {
    let mut core = two_spaces();
    let m = connected(&mut core);
    let hidden: BTreeSet<String> = [String::new()].into();
    let list = build(
        &mut Tracker::default(),
        &m,
        &Opts {
            hidden,
            ..Opts::default()
        },
    );
    assert!(list.rows.is_empty() && list.rows_order.is_empty());
    assert_eq!(list.empty, Some(Empty::AllHidden));
    let empty = Core::new(doc(vec![]), vec![]);
    let mut core = empty;
    let m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(list.empty, Some(Empty::NoAgents));
    assert!(
        Empty::NoAgents
            .message()
            .starts_with("No agent status yet.")
    );
}

#[test]
fn a_viewed_done_agent_stays_in_done_until_you_leave_it() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    update(&mut m, &mut core, vec![agent_of("claude", "t1", Idle)]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(row(&list, "t1").status, Displayed::Done);
    assert_eq!(list.rows_order, ["t2", "t1", "t4"]);
    drive(&mut m, &mut core, Action::FocusAgent("t1".into()));
    update(&mut m, &mut core, vec![agent_of("claude", "t1", Idle)]);
    let list = build(&mut tracker, &m, &Opts::default());
    let t1 = row(&list, "t1");
    assert_eq!(t1.status, Displayed::Idle);
    assert!(t1.focused);
    assert!(lines(&list).contains(&"# Done 1".to_owned()));
    assert_eq!(list.rows_order, ["t2", "t1", "t4"]);
    drive(&mut m, &mut core, Action::FocusAgent("t2".into()));
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        list.rows_order,
        ["t2", "t4", "t1"],
        "idle now: ties go by change sequence"
    );
    assert!(!lines(&list).iter().any(|l| l.starts_with("# Done")));
}

#[test]
fn sub_agents_nest_with_tree_lines_lift_their_parent_and_fold() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    let kid = |address: &str, parent: &str, state: StatusState, created: u64| Terminal {
        parent: Some(parent.into()),
        created_ms: created,
        name: Some(format!("{address}-name")),
        ..agent(address, state)
    };
    update(
        &mut m,
        &mut core,
        vec![
            kid("t5", "t4", Working, 1),
            kid("t6", "t4", Done, 2),
            kid("t7", "t5", Error, 3),
            Terminal {
                state: TerminalState::Finished,
                ..kid("t8", "t4", Working, 4)
            },
        ],
    );
    let mut tracker = Tracker::default();
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Needs you 2",
            "claude [idle] 1",
            "  t5-name",
            "  t7-name",
            "  t6-name",
            "codex [blocked] 2",
            "# Working 1",
            "api [working] 3",
        ],
        "t7's error lifts t4 to Needs you (its later change first); the finished one is left out"
    );
    let kids = subs(&list);
    assert_eq!(kids[0].lines, [Tree::Middle]);
    assert_eq!(kids[1].lines, [Tree::Pipe, Tree::Last]);
    assert_eq!(kids[2].lines, [Tree::Last]);
    assert_eq!(kids[0].status, Some(Displayed::Working));
    assert_eq!(
        kids[1].status,
        Some(Displayed::Blocked),
        "error counts as blocked"
    );
    assert_eq!(
        kids[2].status,
        Some(Displayed::Idle),
        "a sub-agent's done is idle"
    );
    assert!(kids.iter().all(|k| k.compact && !k.on));
    let fold = row(&list, "t4").fold.clone().expect("a fold control");
    assert!(fold.open);
    assert_eq!(fold.count, 3);
    assert_eq!(fold.top, Some(Displayed::Blocked));
    tracker.toggle_fold("t4");
    let list = build(&mut tracker, &m, &Opts::default());
    assert!(subs(&list).is_empty());
    assert!(!row(&list, "t4").fold.as_ref().unwrap().open);
    assert_eq!(list.rows_order, ["t4", "t2", "t1"]);
    tracker.toggle_fold("t4");
    assert_eq!(subs(&build(&mut tracker, &m, &Opts::default())).len(), 3);
}

fn pi(address: &str, state: StatusState, watch: Value) -> Terminal {
    let mut t = agent_of("pi", address, state);
    t.labels
        .insert(agents::WATCH_LABEL.into(), watch.to_string());
    t
}

fn orchestration() -> Core {
    let doc = doc(vec![
        named_space(
            "sp1",
            "main",
            vec![
                named_tab("tb1", "orchestrate", vec![pane("p1", "t1")]),
                named_tab("tb2", "worker a", vec![pane("p2", "t2")]),
            ],
        ),
        named_space(
            "sp2",
            "other",
            vec![
                named_tab("tb4", "worker b", vec![pane("p4", "t4")]),
                named_tab("tb5", "stray", vec![pane("p5", "t5")]),
            ],
        ),
    ]);
    Core::new(
        doc,
        vec![
            pi(
                "t1",
                Idle,
                json!({"role": "orchestrator", "orchestration": "o1", "ticket": "FCC-9", "prs": ["#12"]}),
            ),
            pi(
                "t2",
                Working,
                json!({"role": "worker", "orchestration": "o1", "prs": ["#12", "#13"], "paused": true}),
            ),
            pi("t4", Idle, json!({"role": "worker", "orchestration": "o1"})),
            pi(
                "t5",
                Idle,
                json!({"role": "worker", "orchestration": "gone"}),
            ),
        ],
    )
}

#[test]
fn pi_workers_nest_under_their_orchestrator_while_it_or_a_worker_is_focused() {
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    drive(&mut m, &mut core, Action::FocusAgent("t5".into()));
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Working 1",
            "orchestrate [idle] 1",
            "# Idle 1",
            "stray [idle] 2"
        ]
    );
    assert_eq!(list.rows_order, ["t1", "t5"]);
    assert_eq!(list.nav, ["t1", "t2", "t4", "t5"], "navigation keeps them");
    let o = row(&list, "t1");
    assert_eq!(o.workers, 2);
    assert_eq!(o.ticket.as_deref(), Some("FCC-9"));
    assert_eq!(o.prs.as_ref().map(|p| p.first.as_str()), Some("#12"));
    assert_eq!(
        o.fold, None,
        "an orchestrator opens with focus, not a fold control"
    );
    assert_eq!(row(&list, "t5").workers, 0, "its orchestrator isn't listed");

    drive(&mut m, &mut core, Action::FocusAgent("t4".into()));
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Working 1",
            "orchestrate [idle] 1",
            "├ worker a [working] 2",
            "└ worker b [idle] 3",
            "# Idle 1",
            "stray [idle] 4",
        ]
    );
    let a = row(&list, "t2");
    assert_eq!(a.space, None);
    assert_eq!(a.ticket, None);
    let prs = a.prs.clone().unwrap();
    assert_eq!((prs.first.as_str(), prs.more), ("#12", 1));
    assert_eq!(prs.tooltip, "#12, #13 · paused");
    assert!(prs.paused);
    assert_eq!(list.rows_order, ["t1", "t2", "t4", "t5"]);

    let mut not_pi = pi(
        "t2",
        Working,
        json!({"role": "worker", "orchestration": "o1"}),
    );
    not_pi.status.as_mut().unwrap().app = "claude".into();
    update(&mut m, &mut core, vec![not_pi]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(row(&list, "t1").workers, 1);
}

#[test]
fn an_orchestrator_row_says_so_with_or_without_workers() {
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    let list = build(&mut tracker, &m, &Opts::default());
    let o = row(&list, "t1");
    assert_eq!((o.orchestrator, o.workers), (true, 2));
    assert!(!row(&list, "t5").orchestrator);

    update(
        &mut m,
        &mut core,
        vec![
            pi(
                "t2",
                Working,
                json!({"role": "worker", "orchestration": "o2"}),
            ),
            pi("t4", Idle, json!({})),
        ],
    );
    let list = build(&mut tracker, &m, &Opts::default());
    let o = row(&list, "t1");
    assert_eq!((o.orchestrator, o.workers), (true, 0));
    for plain in ["t2", "t4", "t5"] {
        let r = row(&list, plain);
        assert_eq!((r.orchestrator, r.workers), (false, 0), "{plain}");
    }
}

#[test]
fn an_orchestrations_terminals_carry_its_trunk_and_their_workers() {
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let kid = |address: &str, parent: &str, created: u64| Terminal {
        parent: Some(parent.into()),
        created_ms: created,
        name: Some(format!("{address}-name")),
        ..agent(address, Idle)
    };
    update(
        &mut m,
        &mut core,
        vec![
            kid("t6", "t1", 1),
            kid("t7", "t2", 2),
            kid("t8", "t7", 3),
            kid("t9", "t2", 4),
            kid("t10", "t4", 5),
        ],
    );
    drive(&mut m, &mut core, Action::FocusAgent("t4".into()));
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    let guides: Vec<(&str, &[Tree])> = subs(&list)
        .into_iter()
        .map(|k| (k.address.as_str(), k.lines.as_slice()))
        .collect();
    use Tree::*;
    assert_eq!(
        guides,
        [
            ("t6", &[Middle][..]),
            ("t7", &[Pipe, Middle][..]),
            ("t8", &[Pipe, Pipe, Last][..]),
            ("t9", &[Pipe, Last][..]),
            ("t10", &[Blank, Last][..]),
        ],
        "the orchestrator's terminal is followed by its workers; the last worker's trunk ends"
    );
}

fn edges(list: &List) -> Vec<String> {
    agent_rows(list)
        .iter()
        .map(|a| format!("{}:{}", a.address, a.edge.map_or("-", |s| s.as_str())))
        .collect()
}

#[test]
fn an_orchestrator_has_its_sections_border_and_its_workers_none() {
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    drive(&mut m, &mut core, Action::FocusAgent("t4".into()));
    let worker = |address: &str, state| {
        pi(
            address,
            state,
            json!({"role": "worker", "orchestration": "o1"}),
        )
    };

    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Working 1",
            "orchestrate [idle] 1",
            "├ worker a [working] 2",
            "└ worker b [idle] 3",
            "# Idle 1",
            "stray [idle] 4",
        ]
    );
    assert_eq!(edges(&list), ["t1:working", "t2:-", "t4:-", "t5:-"]);

    update(&mut m, &mut core, vec![worker("t2", Blocked)]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(lines(&list)[..2], ["# Needs you 1", "orchestrate [idle] 1"]);
    assert_eq!(row(&list, "t2").status, Displayed::Blocked);
    assert_eq!(edges(&list), ["t1:blocked", "t2:-", "t4:-", "t5:-"]);

    update(&mut m, &mut core, vec![worker("t2", Done)]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Idle 2",
            "stray [idle] 1",
            "orchestrate [idle] 2",
            "├ worker a [done] 3",
            "└ worker b [idle] 4",
        ]
    );
    assert_eq!(edges(&list), ["t5:-", "t1:-", "t2:-", "t4:-"]);

    let orchestrator = |state| {
        pi(
            "t1",
            state,
            json!({"role": "orchestrator", "orchestration": "o1"}),
        )
    };
    update(&mut m, &mut core, vec![orchestrator(Working)]);
    update(
        &mut m,
        &mut core,
        vec![orchestrator(Idle), worker("t2", Working)],
    );
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(lines(&list)[..2], ["# Done 1", "orchestrate [done] 1"]);
    assert_eq!(edges(&list), ["t1:done", "t2:-", "t4:-", "t5:-"]);

    let stray = pi(
        "t5",
        Working,
        json!({"role": "worker", "orchestration": "gone"}),
    );
    update(&mut m, &mut core, vec![stray]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(row(&list, "t5").edge, Some(Displayed::Working));
}

fn asking(address: &str, role: &str, orchestration: &str, ids: &[&str]) -> Terminal {
    let questions: Vec<Value> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| json!({"id": id, "question": format!("Ship {id}?"), "asked_ms": NOW + i as u64}))
        .collect();
    pi(
        address,
        Idle,
        json!({"role": role, "orchestration": orchestration, "questions": questions}),
    )
}

fn asked(tracker: &mut Tracker) -> Vec<(String, String, String)> {
    tracker
        .take_asked()
        .into_iter()
        .map(|a| {
            let toast = a.toast();
            assert_eq!(toast.level, model::Level::Error);
            (a.address, toast.title, toast.body)
        })
        .collect()
}

#[test]
fn an_orchestrator_with_open_questions_ranks_under_needs_you_with_its_own_mark() {
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    drive(&mut m, &mut core, Action::FocusAgent("t5".into()));
    update(
        &mut m,
        &mut core,
        vec![
            asking("t1", "orchestrator", "o1", &["q1", "q2"]),
            asking("t5", "worker", "gone", &["q1"]),
        ],
    );
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Needs you 1",
            "orchestrate [idle] 1",
            "# Idle 1",
            "stray [idle] 2"
        ]
    );
    let o = row(&list, "t1");
    assert_eq!((o.questions, o.status), (2, Displayed::Idle));
    assert_eq!(o.edge, Some(Displayed::Blocked));
    assert_eq!(
        (row(&list, "t5").questions, row(&list, "t5").edge),
        (0, None),
        "workers never ask"
    );
    assert!(
        list.published["inputs"]
            .as_str()
            .unwrap()
            .contains("\nt1:idle:0:?2"),
        "the questions sign the sort"
    );

    update(
        &mut m,
        &mut core,
        vec![asking("t5", "orchestrator", "o2", &["q1"])],
    );
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        edges(&list),
        ["t5:blocked", "t1:blocked"],
        "one without workers takes the yellow edge too"
    );
    let grouped = Opts {
        sort: Sort::Grouped,
        ..Default::default()
    };
    let list = build(&mut tracker, &m, &grouped);
    assert_eq!(row(&list, "t5").questions, 1);
    assert_eq!(row(&list, "t5").edge, Some(Displayed::Blocked));

    update(
        &mut m,
        &mut core,
        vec![asking("t1", "orchestrator", "o1", &[])],
    );
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        lines(&list),
        [
            "# Needs you 1",
            "stray [idle] 1",
            "# Working 1",
            "orchestrate [idle] 2"
        ],
        "back to its working worker's section"
    );
    assert_eq!(row(&list, "t1").questions, 0);
    assert_eq!(row(&list, "t1").edge, Some(Displayed::Working));
}

#[test]
fn each_question_new_to_a_label_is_asked_once_and_none_on_the_first_listing() {
    let mut core = orchestration();
    core.terminals
        .insert("t1".into(), asking("t1", "orchestrator", "o1", &["q1"]));
    let mut tracker = Tracker::default();
    let mut m = Model::new(HOME);
    build(&mut tracker, &m, &Opts::default());
    m = connected(&mut core);
    build(&mut tracker, &m, &Opts::default());
    assert_eq!(asked(&mut tracker), [], "the first listing is quiet");

    update(
        &mut m,
        &mut core,
        vec![asking("t1", "orchestrator", "o1", &["q1", "q2", "q3"])],
    );
    build(&mut tracker, &m, &Opts::default());
    let want = |id: &str| {
        (
            "t1".to_owned(),
            "orchestrate asks you".to_owned(),
            format!("Ship {id}?"),
        )
    };
    assert_eq!(asked(&mut tracker), [want("q2"), want("q3")]);
    build(&mut tracker, &m, &Opts::default());
    assert_eq!(asked(&mut tracker), [], "once each");

    update(
        &mut m,
        &mut core,
        vec![asking("t1", "orchestrator", "o1", &["q3"])],
    );
    build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        asked(&mut tracker),
        [],
        "an answer or a withdrawal says nothing"
    );

    update(
        &mut m,
        &mut core,
        vec![asking("t1", "orchestrator", "o9", &["q3"])],
    );
    build(&mut tracker, &m, &Opts::default());
    assert_eq!(
        asked(&mut tracker),
        [want("q3")],
        "ids are per orchestration"
    );
}

#[test]
fn an_ordinary_session_asks_as_an_orchestrator_does_under_its_own_name_and_store() {
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    drive(&mut m, &mut core, Action::FocusAgent("t5".into()));
    let ordinary = |ids: &[&str]| {
        let questions: Vec<Value> = ids
            .iter()
            .map(|id| json!({"id": id, "question": format!("Ship {id}?"), "asked_ms": NOW, "store": "session-s5"}))
            .collect();
        pi("t5", Idle, json!({"questions": questions}))
    };
    update(&mut m, &mut core, vec![ordinary(&[])]);
    build(&mut tracker, &m, &Opts::default());
    update(&mut m, &mut core, vec![ordinary(&["q1"])]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(lines(&list)[..2], ["# Needs you 1", "stray [idle] 1"]);
    let row = row(&list, "t5");
    assert_eq!((row.questions, row.edge), (1, Some(Displayed::Blocked)));
    assert_eq!(
        asked(&mut tracker),
        [("t5".into(), "stray asks you".into(), "Ship q1?".into())]
    );
    let keys: Vec<(String, String, String)> = model::questions::asking(&list)
        .into_iter()
        .map(|a| (a.name, a.key.store, a.key.id))
        .collect();
    assert_eq!(keys, [("stray".into(), "session-s5".into(), "q1".into())]);

    let promoted = pi(
        "t1",
        Idle,
        json!({"role": "orchestrator", "orchestration": "o1", "questions": [
            {"id": "q1", "question": "Before?", "asked_ms": NOW, "store": "session-s1"},
            {"id": "q2", "question": "After?", "asked_ms": NOW + 1},
        ]}),
    );
    update(&mut m, &mut core, vec![promoted]);
    let list = build(&mut tracker, &m, &Opts::default());
    let keys: Vec<(String, String)> = model::questions::asking(&list)
        .into_iter()
        .filter(|a| a.address == "t1")
        .map(|a| (a.key.store, a.key.id))
        .collect();
    assert_eq!(
        keys,
        [
            ("session-s1".into(), "q1".into()),
            ("o1".into(), "q2".into())
        ],
        "a promoted orchestrator's earlier questions keep their store"
    );
}

#[test]
fn titles_prefer_names_then_live_titles_and_never_a_bare_tab_number() {
    let doc = doc(vec![named_space(
        "sp1",
        "work",
        vec![
            tab("tb1", vec![pane("p1", "t1")]),
            tab("tb2", vec![pane("p2", "t2")]),
            tab("tb3", vec![pane("p3", "t3")]),
            tab("tb4", vec![pane("p4", "t4")]),
        ],
    )]);
    let titled = |address: &str, app: &str, title: &str| Terminal {
        title: title.into(),
        ..agent_of(app, address, Idle)
    };
    let mut core = Core::new(
        doc,
        vec![
            titled("t1", "claude", "✳ Fix the flaky test"),
            titled("t2", "pi", "π - write docs - x"),
            titled("t3", "codex", "/home/me/code/x"),
            titled("t4", "codex", "me@host"),
        ],
    );
    let m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(
        row(&list, "t1").title,
        "Fix the flaky test",
        "leading marks go"
    );
    assert_eq!(
        row(&list, "t2").title,
        "write docs",
        "the Pi session's name"
    );
    assert_eq!(row(&list, "t3").title, "3");
    assert_eq!(row(&list, "t4").title, "4");

    let doc = doc_one();
    let mut core = Core::new(doc, vec![titled("t3", "codex", "/home/me")]);
    let m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t3").title, "codex");
}

fn doc_one() -> Value {
    doc(vec![named_space(
        "sp1",
        "work",
        vec![tab("tb3", vec![pane("p3", "t3")])],
    )])
}

fn since_label(core: &Core, address: &str) -> Option<String> {
    core.terminals[address].labels.get(SINCE).cloned()
}

fn since_writes(core: &Core) -> Vec<(String, String)> {
    core.calls
        .iter()
        .filter_map(|c| match c {
            Request::Label(TerminalLabel {
                terminal, labels, ..
            }) => Some((terminal.clone(), labels.get(SINCE)?.clone())),
            _ => None,
        })
        .collect()
}

fn report_at(m: &mut Model, core: &mut Core, address: &str, state: StatusState, ms: u64) {
    let t = core.terminals.get_mut(address).expect("a terminal");
    let status = t.status.as_mut().expect("an agent");
    if status.state == Working && state != Working {
        t.turn += 1;
    }
    status.state = state;
    t.status_ms = Some(ms);
    let t = t.clone();
    drive(
        m,
        core,
        Event::Terminals(TerminalUpdate {
            terminals: vec![t],
            ..Default::default()
        }),
    );
}

fn changed_at(core: &mut Core, address: &str, ms: u64) {
    core.terminals
        .get_mut(address)
        .expect("a terminal")
        .status_ms = Some(ms);
}

#[test]
fn an_agents_time_is_when_the_core_saw_it_change_not_when_this_client_first_did() {
    let mut core = two_spaces();
    changed_at(&mut core, "t1", NOW - 25 * 60_000);
    changed_at(&mut core, "t4", NOW - 3 * 3_600_000);
    let mut m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t4").ago.as_deref(), Some("3h"));
    assert_eq!(row(&list, "t1").ago.as_deref(), Some("25m"));
    assert_eq!(row(&list, "t2").ago, None, "the core gave no time");
    assert_eq!(
        since_label(&core, "t4"),
        Some(format!("idle 0 {}", NOW - 3 * 3_600_000))
    );
    assert_eq!(
        since_label(&core, "t1"),
        Some(format!("working 0 {}", NOW - 25 * 60_000))
    );
    assert_eq!(since_label(&core, "t2"), None);

    report_at(&mut m, &mut core, "t4", Working, NOW - 10 * 60_000);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t4").ago.as_deref(), Some("10m"));
    assert_eq!(
        since_label(&core, "t4"),
        Some(format!("working 0 {}", NOW - 10 * 60_000))
    );
}

#[test]
fn the_label_is_written_once_per_change_and_another_client_reads_it() {
    let mut core = two_spaces();
    changed_at(&mut core, "t1", NOW - 60 * 60_000);
    let mut m = connected(&mut core);
    let t1 = |core: &Core| {
        since_writes(core)
            .into_iter()
            .filter(|(t, _)| t == "t1")
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
    };
    assert_eq!(t1(&core), [format!("working 0 {}", NOW - 60 * 60_000)]);
    drive(&mut m, &mut core, Event::Tick);
    assert_eq!(t1(&core).len(), 1, "once per change");

    report_at(&mut m, &mut core, "t1", Idle, NOW - 30 * 60_000);
    report_at(&mut m, &mut core, "t1", Done, NOW - 20 * 60_000);
    assert_eq!(
        t1(&core),
        [
            format!("working 0 {}", NOW - 60 * 60_000),
            format!("idle 1 {}", NOW - 30 * 60_000)
        ],
        "done is still done-or-idle"
    );
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t1").status, Displayed::Done);
    assert_eq!(row(&list, "t1").ago.as_deref(), Some("30m"));
    drive(&mut m, &mut core, Action::FocusAgent("t1".into()));
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t1").status, Displayed::Idle);
    assert_eq!(row(&list, "t1").ago.as_deref(), Some("30m"), "looked at");

    let writes = since_writes(&core).len();
    let other = connected(&mut core);
    let later = Opts {
        now: NOW + 60 * 60_000,
        ..Opts::default()
    };
    let list = build(&mut Tracker::default(), &other, &later);
    assert_eq!(row(&list, "t1").ago.as_deref(), Some("1h"));
    assert_eq!(
        since_writes(&core).len(),
        writes,
        "nothing new for the other client to write"
    );
}

#[test]
fn a_core_restart_that_reports_idle_again_keeps_the_earlier_time() {
    let mut core = two_spaces();
    changed_at(&mut core, "t1", NOW - 5 * 3_600_000);
    changed_at(&mut core, "t4", NOW - 2 * 3_600_000);
    connected(&mut core);
    let labelled = since_writes(&core).len();
    for t in ["t1", "t4"] {
        let t = core.terminals.get_mut(t).unwrap();
        if t.status.as_ref().unwrap().state == Working {
            t.turn += 1;
        }
        t.status.as_mut().unwrap().state = Idle;
        t.status_ms = Some(NOW - 60_000);
    }
    let m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t4").ago.as_deref(), Some("2h"), "kept");
    assert_eq!(row(&list, "t1").ago.as_deref(), Some("1m"), "working then");
    assert_eq!(
        since_writes(&core)[labelled..],
        [("t1".to_owned(), format!("idle 1 {}", NOW - 60_000))]
    );
}

#[test]
fn a_whole_turn_while_no_client_watched_takes_the_cores_new_time() {
    let mut core = two_spaces();
    changed_at(&mut core, "t4", NOW - 5 * 3_600_000);
    connected(&mut core);
    let labelled = since_writes(&core).len();
    let t4 = core.terminals.get_mut("t4").unwrap();
    t4.turn += 1;
    t4.status_ms = Some(NOW - 3_600_000);
    let m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(row(&list, "t4").ago.as_deref(), Some("1h"));
    assert_eq!(
        since_writes(&core)[labelled..],
        [("t4".to_owned(), format!("idle 1 {}", NOW - 3_600_000))]
    );
}

#[test]
fn agents_sort_within_a_section_by_their_labelled_time() {
    let mut core = two_spaces();
    for (address, state, ms) in [
        ("t1", Working, NOW - 2 * 3_600_000),
        ("t2", Working, NOW - 3_600_000),
    ] {
        let t = core.terminals.get_mut(address).unwrap();
        t.status.as_mut().unwrap().state = state;
        t.status_ms = Some(NOW - 60_000);
        t.labels.insert(SINCE.into(), format!("working 0 {ms}"));
    }
    let mut m = connected(&mut core);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(list.rows_order, ["t2", "t1", "t4"]);
    assert_eq!(row(&list, "t1").ago.as_deref(), Some("2h"));
    let relabel = core.label_elsewhere("t1", SINCE, &format!("working 0 {}", NOW - 60_000));
    drive(&mut m, &mut core, relabel);
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(list.rows_order, ["t1", "t2", "t4"]);
}

#[test]
fn the_published_order_signs_its_inputs() {
    let mut core = two_spaces();
    let mut m = connected(&mut core);
    drive(&mut m, &mut core, Action::FocusAgent("t1".into()));
    let list = build(&mut Tracker::default(), &m, &Opts::default());
    assert_eq!(
        list.published,
        json!({
            "inputs": "priority\nt1\nt1:working:0\nt2:blocked:0\nt4:idle:0",
            "addresses": ["t2", "t1", "t4"],
        })
    );
    assert!(row(&list, "t1").focused);
}

#[test]
fn rows_past_thirty_six_get_two_letter_labels() {
    let tabs: Vec<Value> = (0..40)
        .map(|i| {
            tab(
                &format!("tb{i}"),
                vec![pane(&format!("p{i}"), &format!("t{i}"))],
            )
        })
        .collect();
    let terminals = (0..40)
        .map(|i| agent_of("claude", &format!("t{i}"), Idle))
        .collect();
    let mut core = Core::new(doc(vec![named_space("sp1", "big", tabs)]), terminals);
    let m = connected(&mut core);
    let list = build(
        &mut Tracker::default(),
        &m,
        &Opts {
            sort: Sort::Grouped,
            ..Opts::default()
        },
    );
    let labels: Vec<&str> = agent_rows(&list).iter().map(|a| a.label.as_str()).collect();
    assert_eq!(
        &labels[..11],
        ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "aa"]
    );
    assert!(list.wide_labels);
}

#[test]
fn remote_agents_name_their_machine_and_hide_with_it() {
    let mut core = two_spaces();
    let mut far = agent_of("claude", "devbox/t9", Working);
    far.status_ms = Some(NOW - 60_000);
    core.terminals.insert("devbox/t9".into(), far);
    core.docs.insert(
        Some("devbox".into()),
        (
            doc(vec![named_space(
                "sp9",
                "far",
                vec![tab("tb9", vec![pane("p9", "t9")])],
            )]),
            1,
        ),
    );
    let mut m = connected(&mut core);
    let mut view = MachineView {
        state: MachineState::Connected,
        ..Default::default()
    };
    view.machine.name = "devbox".into();
    assert_eq!(since_label(&core, "devbox/t9"), None, "not reachable yet");
    drive(&mut m, &mut core, Event::Machines(vec![view]));
    assert_eq!(
        since_label(&core, "devbox/t9"),
        Some(format!("working 0 {}", NOW - 60_000))
    );
    let mut tracker = Tracker::default();
    let list = build(&mut tracker, &m, &Opts::default());
    let far = row(&list, "devbox/t9");
    assert_eq!(far.ago.as_deref(), Some("1m"));
    assert_eq!(far.machine.as_deref(), Some("devbox"));
    assert_eq!(far.space.as_deref(), Some("far"));
    assert_eq!(list.rows_order, ["t2", "devbox/t9", "t1", "t4"]);
    let hidden: BTreeSet<String> = ["devbox".to_owned()].into();
    let list = build(
        &mut tracker,
        &m,
        &Opts {
            hidden,
            ..Opts::default()
        },
    );
    assert_eq!(list.rows_order, ["t2", "t1", "t4"]);
    assert_eq!(Sort::parse(Some("grouped")), Sort::Grouped);
    assert_eq!(Sort::parse(Some("other")), Sort::Priority);
    assert_eq!(Sort::parse(None), Sort::Priority);
}

#[test]
fn the_pr_finder_lists_agents_watching_a_pr_in_the_lists_order() {
    use model::prs;
    let mut core = orchestration();
    let mut m = connected(&mut core);
    let mut tracker = Tracker::default();
    drive(&mut m, &mut core, Action::FocusAgent("t5".into()));
    let list = build(&mut tracker, &m, &Opts::default());
    let rows = |list: &List, q: &str| -> Vec<String> {
        prs::rows(list, q)
            .iter()
            .map(|r| {
                let labels: Vec<&str> = r.matched.iter().map(|p| p.label.as_str()).collect();
                format!("{} {}", r.card.title, labels.join(","))
            })
            .collect()
    };
    assert_eq!(rows(&list, ""), ["orchestrate #12", "worker a #12,#13"]);
    let first = &prs::rows(&list, "")[0];
    assert_eq!(first.card.workers, 2);
    assert_eq!(
        first.card.watch.as_ref().and_then(|w| w.ticket.as_deref()),
        Some("FCC-9")
    );
    assert_eq!(first.card.space_name, "main");
    assert!(first.card.space_color.is_some());
    assert_eq!(first.matched[0].repo, "main");
    assert_eq!(rows(&list, "13"), ["worker a #13"]);
    assert_eq!(rows(&list, "main 12"), ["orchestrate #12", "worker a #12"]);
    assert!(rows(&list, "nope").is_empty());

    let watching = pi(
        "t5",
        Idle,
        json!({"role": "worker", "orchestration": "gone", "prs": ["#2032", "tool#7"],
               "refs": ["org/ffs-mono-repo#2032", "another/tool#7"]}),
    );
    update(&mut m, &mut core, vec![watching]);
    let list = build(&mut tracker, &m, &Opts::default());
    assert_eq!(rows(&list, "fmr"), ["stray #2032"]);
    assert_eq!(rows(&list, "tool#7"), ["stray tool#7"]);
    assert_eq!(
        rows(&list, "")[1],
        "stray #2032,tool#7",
        "listed in the list's order: t5's row comes right after the orchestrator"
    );

    let hidden = Opts {
        hidden: [String::new()].into(),
        ..Opts::default()
    };
    let list = build(&mut tracker, &m, &hidden);
    assert!(prs::rows(&list, "").is_empty());
}
