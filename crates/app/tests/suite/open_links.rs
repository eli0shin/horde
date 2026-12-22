use herdr_frontend::fixtures::{exec_answers, machines_core};
use herdr_frontend::link::{Fake, Out};
use herdr_frontend::{SIZE, State, app};
use rune::{Env, Mods, PhysicalInput, Runtime};

const THERE: &str = "devbox/t2";
const HERE: &str = "t1";

const PI: &[u8] = b"\x1bc\x1b[?1000h\x1b[?1002h\x1b[?1006hsee \x1b]8;;https://example.com/pr\x1b\\the PR\x1b]8;;\x1b\\ and \x1b]8;;file:///srv/notes.md\x1b\\notes\x1b]8;;\x1b\\";

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
}

fn runtime(address: &str) -> (Runtime<State>, Fake) {
    runtime_in(address, "pi")
}

fn runtime_in(address: &str, program: &str) -> (Runtime<State>, Fake) {
    let fake = machines_core();
    if let Some(t) = fake.core().terminals.get_mut(address) {
        t.argv = vec![program.into()];
        t.foreground = None;
    }
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 3);
    if address == THERE {
        rt.state
            .step(0.0, model::Action::ShowSpace("devbox/sp-api".into()));
        rt.state
            .step(0.0, model::Action::ShowTab("devbox/tb-sh".into()));
        rt.state.settle();
        frames(&mut rt, 3);
    }
    assert!(
        rt.state.viewers.contains_key(address),
        "{address} is shown: {:?}",
        rt.state.viewers.keys().collect::<Vec<_>>()
    );
    fake.output(address, PI);
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    (rt, fake)
}

fn cell(rt: &Runtime<State>, address: &str, col: u16, row: u16) -> (f32, f32) {
    let pane = rt
        .state
        .model
        .world()
        .pane_of(address)
        .expect("a pane for it");
    let slot = format!("pane-{}/", pane.replace('/', ":"));
    let grid = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains(&slot))
        .unwrap_or_else(|| panic!("{address}'s grid"));
    let (w, h) = rt.state.face(2.0).cell_pt();
    (
        grid.rect[0] + (f32::from(col) + 0.5) * w,
        grid.rect[1] + (f32::from(row) + 0.5) * h,
    )
}

fn typed(fake: &Fake, address: &str, from: usize) -> String {
    let bytes: Vec<u8> = fake.sent_to(address)[from..]
        .iter()
        .filter_map(|o| match o {
            Out::Input(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    String::from_utf8(bytes).unwrap()
}

fn click(rt: &mut Runtime<State>, at: (f32, f32)) {
    rt.pointer_down(at.0, at.1);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(at.0, at.1);
    frames(rt, 3);
    rt.state.settle();
    frames(rt, 2);
}

fn focus(rt: &mut Runtime<State>, address: &str) {
    let at = cell(rt, address, 0, 10);
    click(rt, at);
    rt.take_url_requests();
}

#[test]
fn a_plain_click_on_a_link_on_another_machine_opens_it_here_and_the_program_hears_nothing() {
    let (mut rt, fake) = runtime(THERE);
    focus(&mut rt, THERE);
    let from = fake.sent_to(THERE).len();
    let at = cell(&rt, THERE, 6, 0);
    click(&mut rt, at);
    assert_eq!(rt.take_url_requests(), ["https://example.com/pr"]);
    assert_eq!(typed(&fake, THERE, from), "");

    let from = fake.sent_to(THERE).len();
    let at = cell(&rt, THERE, 1, 0);
    rt.pointer_down(at.0, at.1);
    frames(&mut rt, 2);
    rt.state.settle();
    assert_eq!(typed(&fake, THERE, from), "\x1b[<0;2;1M");
    rt.pointer_up(at.0, at.1);
    frames(&mut rt, 2);
}

#[test]
fn a_plain_click_on_an_ssh_link_on_another_machine_reaches_the_program() {
    let (mut rt, fake) = runtime(THERE);
    fake.output(
        THERE,
        b"\x1bc\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b]8;;ssh://eli@devbox\x1b\\devbox\x1b]8;;\x1b\\",
    );
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    focus(&mut rt, THERE);
    let from = fake.sent_to(THERE).len();
    let at = cell(&rt, THERE, 2, 0);
    click(&mut rt, at);
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(typed(&fake, THERE, from), "\x1b[<0;3;1M\x1b[<0;3;1m");
}

#[test]
fn a_double_click_on_a_link_on_another_machine_opens_it_once() {
    let (mut rt, fake) = runtime(THERE);
    focus(&mut rt, THERE);
    let from = fake.sent_to(THERE).len();
    let (x, y) = cell(&rt, THERE, 6, 0);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(rt.take_url_requests(), ["https://example.com/pr"]);
    assert_eq!(typed(&fake, THERE, from), "");
}

#[test]
fn a_plain_click_on_a_file_link_opens_neovim_beside_the_pane_on_its_machine() {
    for (address, on) in [(HERE, None), (THERE, Some("devbox"))] {
        let (mut rt, fake) = runtime(address);
        let lookup = model::links::Lookup::of("file:///srv/notes.md").unwrap();
        let cwd = rt.state.model.world().folder_of(address).unwrap_or("");
        let argv = lookup.argv(cwd);
        exec_answers(
            &fake,
            &argv.iter().map(String::as_str).collect::<Vec<_>>(),
            0,
            "0\tf\t/srv/notes.md\n",
        );
        focus(&mut rt, address);
        let pane = rt.state.model.world().pane_of(address).unwrap();
        let panes = |rt: &Runtime<State>| -> Vec<String> {
            let tab = rt.state.model.world().tab_of(&pane).unwrap();
            tab.root.panes().iter().map(|n| n.id.clone()).collect()
        };
        let before = panes(&rt);
        let from = fake.sent_to(address).len();
        let (x, y) = cell(&rt, address, 16, 0);
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        }
        frames(&mut rt, 3);
        rt.state.settle();
        frames(&mut rt, 2);
        assert!(rt.take_url_requests().is_empty(), "{address}");
        assert_eq!(typed(&fake, address, from), "", "{address}");
        let runs = fake.core().runs();
        let run = runs.last().expect("Neovim runs");
        assert_eq!(run.argv, ["nvim", "--", "/srv/notes.md"], "{address}");
        assert_eq!(run.on.as_deref(), on, "{address}");
        let after = panes(&rt);
        assert_eq!(
            after.len(),
            before.len() + 1,
            "{address}: a double-click opens one split"
        );
        let at = after.iter().position(|p| *p == pane).unwrap();
        assert!(!before.contains(&after[at + 1]), "{address}: on its right");
    }
}

#[test]
fn a_press_on_a_link_that_moves_off_it_is_the_programs_drag() {
    let (mut rt, fake) = runtime(THERE);
    focus(&mut rt, THERE);
    let from = fake.sent_to(THERE).len();
    let (x, y) = cell(&rt, THERE, 6, 0);
    rt.pointer_down(x, y);
    frames(&mut rt, 2);
    rt.state.settle();
    assert_eq!(typed(&fake, THERE, from), "", "the press is held");
    rt.pointer_move(x + 1.0, y);
    frames(&mut rt, 2);
    rt.state.settle();
    assert_eq!(typed(&fake, THERE, from), "");
    let (x2, y2) = cell(&rt, THERE, 8, 1);
    rt.pointer_move(x2, y2);
    frames(&mut rt, 2);
    rt.pointer_up(x2, y2);
    frames(&mut rt, 3);
    rt.state.settle();
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(
        typed(&fake, THERE, from),
        "\x1b[<0;7;1M\x1b[<32;9;2M\x1b[<0;9;2m",
        "the held press, the drag and the release"
    );
}

#[test]
fn a_modified_click_on_a_link_on_another_machine_is_as_before() {
    let (mut rt, fake) = runtime(THERE);
    focus(&mut rt, THERE);
    rt.physical_input(PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    frames(&mut rt, 2);
    let from = fake.sent_to(THERE).len();
    let at = cell(&rt, THERE, 6, 0);
    click(&mut rt, at);
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(typed(&fake, THERE, from), "");
    rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    frames(&mut rt, 2);
}

#[test]
fn a_plain_click_on_a_link_on_this_computer_reaches_the_program() {
    let (mut rt, fake) = runtime(HERE);
    focus(&mut rt, HERE);
    let from = fake.sent_to(HERE).len();
    let at = cell(&rt, HERE, 6, 0);
    click(&mut rt, at);
    assert!(rt.take_url_requests().is_empty());
    assert_eq!(typed(&fake, HERE, from), "\x1b[<0;7;1M\x1b[<0;7;1m");
}

fn relative_link(address: &str, program: &str, code: i32) -> (Runtime<State>, Fake, String) {
    let (mut rt, fake) = runtime_in(address, program);
    let cwd = rt.state.model.world().folder_of(address).unwrap_or("");
    let cwd = cwd.to_owned();
    let argv = model::links::Lookup::of("notes/a.md:42")
        .unwrap()
        .argv(&cwd);
    exec_answers(
        &fake,
        &argv.iter().map(String::as_str).collect::<Vec<_>>(),
        code,
        "1\tf\t/srv/notes/a.md\n",
    );
    fake.output(
        address,
        b"\x1bc\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b]8;;notes/a.md:42\x1b\\three open questions\x1b]8;;\x1b\\",
    );
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    focus(&mut rt, address);
    (rt, fake, cwd)
}

const CLICKED: &str = "\x1b[<0;3;1M\x1b[<0;3;1m";

#[test]
fn a_plain_click_on_a_relative_link_opens_neovim_at_its_line() {
    for address in [HERE, THERE] {
        let (mut rt, fake, _) = relative_link(address, "pi", 0);
        let from = fake.sent_to(address).len();
        let at = cell(&rt, address, 2, 0);
        click(&mut rt, at);
        assert_eq!(typed(&fake, address, from), "", "{address}");
        let runs = fake.core().runs();
        let run = runs.last().expect("Neovim runs");
        assert_eq!(
            run.argv,
            ["nvim", "+42", "--", "/srv/notes/a.md"],
            "{address}"
        );
    }
}

#[test]
fn a_relative_link_to_no_file_gives_the_program_its_click_and_says_so() {
    for address in [HERE, THERE] {
        let (mut rt, fake, cwd) = relative_link(address, "pi", 1);
        let from = fake.sent_to(address).len();
        let at = cell(&rt, address, 2, 0);
        click(&mut rt, at);
        rt.state.settle();
        frames(&mut rt, 2);
        assert_eq!(typed(&fake, address, from), CLICKED, "{address}");
        assert!(fake.core().runs().is_empty(), "{address}");
        let toast = &rt.state.toasts.shown.last().expect("a toast").toast;
        assert!(
            toast.body.starts_with("There's no notes/a.md") && toast.body.contains(&cwd),
            "{address}: {}",
            toast.body
        );
    }
}

#[test]
fn a_relative_link_in_neovim_is_neovims_to_click() {
    let (mut rt, fake, _) = relative_link(HERE, "nvim", 0);
    let from = fake.sent_to(HERE).len();
    let at = cell(&rt, HERE, 2, 0);
    click(&mut rt, at);
    assert_eq!(typed(&fake, HERE, from), CLICKED);
    assert!(fake.core().runs().is_empty());
}

#[test]
fn clicks_that_overlap_a_lookup_each_reach_the_program_when_the_file_is_missing() {
    let (mut rt, fake, _) = relative_link(THERE, "pi", 1);
    fake.core().exec = Some(Ok(herdr_proto::methods::ExecResult {
        code: Some(1),
        ..Default::default()
    }));
    fake.output(THERE, b" \x1b]8;;b.md\x1b\\other\x1b]8;;\x1b\\");
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);

    let first = cell(&rt, THERE, 2, 0);
    let other = cell(&rt, THERE, 23, 0);
    let from = fake.sent_to(THERE).len();
    fake.core().quiet = true;
    click(&mut rt, first);
    click(&mut rt, other);
    fake.core().quiet = false;
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    assert_eq!(
        typed(&fake, THERE, from),
        format!("{CLICKED}\x1b[<0;24;1M\x1b[<0;24;1m"),
        "two links"
    );

    rt.frame(1.0);
    let from = fake.sent_to(THERE).len();
    fake.core().quiet = true;
    rt.pointer_down(first.0, first.1);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(first.0, first.1);
    rt.frame(1.0 / 60.0);
    rt.state.settle();
    rt.pointer_down(first.0, first.1);
    fake.core().quiet = false;
    frames(&mut rt, 2);
    rt.state.settle();
    rt.pointer_up(first.0, first.1);
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(typed(&fake, THERE, from), CLICKED, "a double-click");
}

#[test]
fn a_held_click_never_lands_inside_a_later_drag() {
    let (mut rt, fake, _) = relative_link(THERE, "pi", 1);
    let link = cell(&rt, THERE, 2, 0);
    let from = fake.sent_to(THERE).len();
    fake.core().quiet = true;
    click(&mut rt, link);
    let start = cell(&rt, THERE, 1, 5);
    let end = cell(&rt, THERE, 9, 5);
    rt.pointer_down(start.0, start.1);
    frames(&mut rt, 2);
    fake.core().quiet = false;
    frames(&mut rt, 2);
    rt.state.settle();
    assert!(!rt.state.toasts.shown.is_empty(), "the lookup answered");
    rt.pointer_move(end.0, end.1);
    frames(&mut rt, 2);
    rt.pointer_up(end.0, end.1);
    frames(&mut rt, 3);
    rt.state.settle();
    assert_eq!(
        typed(&fake, THERE, from),
        "\x1b[<0;2;6M\x1b[<32;10;6M\x1b[<0;10;6m"
    );
}

#[test]
fn a_held_click_leaves_a_later_shift_drags_selection_alone() {
    let (mut rt, fake, _) = relative_link(THERE, "pi", 1);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let link = cell(&rt, THERE, 2, 0);
    let from = fake.sent_to(THERE).len();
    fake.core().quiet = true;
    click(&mut rt, link);
    rt.physical_input(PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    let start = cell(&rt, THERE, 6, 0);
    let end = cell(&rt, THERE, 12, 0);
    rt.pointer_down(start.0, start.1);
    rt.pointer_move(end.0, end.1);
    frames(&mut rt, 2);
    fake.core().quiet = false;
    frames(&mut rt, 2);
    rt.state.settle();
    assert!(!rt.state.toasts.shown.is_empty(), "the lookup answered");
    rt.pointer_up(end.0, end.1);
    frames(&mut rt, 3);
    rt.state.settle();
    frames(&mut rt, 2);
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("open q"),
        "copied"
    );
    assert_eq!(typed(&fake, THERE, from), "");
}
