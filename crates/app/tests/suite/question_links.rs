use std::path::PathBuf;

use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{self, exec_answers, machines_core};
use herdr_frontend::home::Home;
use herdr_frontend::link::{Fake, Offline};
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile, Request};
use herdr_frontend::window::Keeper;
use herdr_frontend::{SIZE, State, app};
use model::{Mode, Popup, PopupState};
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime, TouchPhase};

const PHONE: (f32, f32) = (402.0, 874.0);
const PAD: (f32, f32) = (1133.0, 744.0);

const HERE: &str = "t12";
const THERE: &str = "devbox/t1";

const MOCKUP: &str = "https://mock.dev/logs";

const CONTEXT: &str = "Compare [the mockup](https://mock.dev/logs) with https://mock.dev/old first.\n\n\
Read [the notes](docs/notes.md:4), then src/main.rs:7 or ask t13.\n\n\
```\ncurl https://api.dev/v1\n```";

const SHIFT: Mods = Mods {
    cmd: false,
    ctrl: false,
    alt: false,
    shift: true,
    logo: false,
};

const CMD: Mods = Mods {
    cmd: true,
    ctrl: false,
    alt: false,
    shift: false,
    logo: false,
};

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.state.settle();
}

fn asks(fake: &Fake, address: &str, questions: &[&str], context: &str) {
    let ids: Vec<String> = (1..=questions.len()).map(|n| format!("q{n}")).collect();
    let contexts: Vec<(&str, &str, &str)> =
        ids.iter().map(|id| ("s1", id.as_str(), context)).collect();
    fixtures::question_contexts(fake, &contexts);
    let now = herdr_frontend::state::wall_ms();
    let open: Vec<serde_json::Value> = questions
        .iter()
        .zip(&ids)
        .enumerate()
        .map(|(i, (question, id))| {
            let asked_ms = now - 60_000 * (20 - i as u64);
            serde_json::json!({"id": id, "question": question, "asked_ms": asked_ms, "store": "s1"})
        })
        .collect();
    fake.update(fixtures::pi(
        address,
        herdr_proto::StatusState::Idle,
        "π - logs - api",
        serde_json::json!({ "questions": open }),
    ));
}

fn popup(rt: &mut Runtime<State>) {
    rt.update(|s, tx| s.act(model::Action::Open(Popup::Questions), tx));
    frames(rt, 10);
    type_text(rt, "half");
    rt.take_url_requests();
    rt.state.take_mobile_requests();
}

fn desktop_at(
    size: (f32, f32),
    address: &str,
    questions: &[&str],
    context: &str,
) -> (Runtime<State>, Fake) {
    let fake = machines_core();
    let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
    rt.state.window_sized(size.0, size.1);
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(fake.clone()));
    frames(&mut rt, 3);
    asks(&fake, address, questions, context);
    frames(&mut rt, 3);
    popup(&mut rt);
    (rt, fake)
}

fn desktop(address: &str, question: &str) -> (Runtime<State>, Fake) {
    desktop_at(SIZE, address, &[question], CONTEXT)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("horde-qlinks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn touch(
    name: &str,
    device: Device,
    host_opens: bool,
    question: &str,
    context: &str,
) -> (Runtime<State>, Fake) {
    let size = if device == Device::Phone { PHONE } else { PAD };
    let fake = machines_core();
    let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
    rt.state = State::new(
        Box::new(Offline),
        Some(Home::at(scratch(name).join("home"))),
        Keeper::default(),
    );
    State::setup(&mut rt.state, std::sync::Arc::new(|| {}));
    rt.state.with_settings(Settings::fixture());
    let mut machines = Machines::default();
    machines.add("MacBook", "eli@macbook.local").unwrap();
    machines.last = Some("MacBook".into());
    let mut mobile = Mobile::new(device, machines, AppKey::default());
    mobile.host_opens_links = host_opens;
    rt.state.set_mobile(mobile);
    rt.state.window_sized(size.0, size.1);
    rt.set_safe_area([24.0, 0.0, 20.0, 0.0]);
    rt.state.connect(Box::new(fake.clone()));
    frames(&mut rt, 3);
    asks(&fake, HERE, &[question], context);
    frames(&mut rt, 3);
    popup(&mut rt);
    (rt, fake)
}

fn drawn(e: &ElementInfo) -> String {
    let text = e.text.clone().unwrap_or_default();
    text.replace(['\u{2066}', '\u{2069}'], "")
}

fn place(rt: &Runtime<State>, under: &str, words: &str) -> (f32, f32) {
    let e = rt
        .elements()
        .into_iter()
        .find(|e| e.path.contains(under) && !e.exiting && drawn(e).contains(words))
        .unwrap_or_else(|| panic!("no {words:?} under {under}"));
    let text = drawn(&e);
    let face = rt.state.face(2.0);
    let wide = under.starts_with("/context").then_some(e.rect[2] + 0.5);
    let lines = rune::text::measure_lines(&text, face.style(), wide);
    let at = text.find(words).unwrap() + words.len() / 2;
    let row = lines.iter().rposition(|(r, _)| r.start <= at).unwrap();
    let col = text[lines[row].0.start..at].chars().count();
    let (w, _) = face.cell_pt();
    let h = e.rect[3] / lines.len() as f32;
    (
        e.rect[0] + (col as f32 + 0.5) * w,
        e.rect[1] + (row as f32 + 0.5) * h,
    )
}

fn context(rt: &Runtime<State>, words: &str) -> (f32, f32) {
    place(rt, "/context/", words)
}

fn question(rt: &Runtime<State>, words: &str) -> (f32, f32) {
    place(rt, "/question", words)
}

fn hold(rt: &mut Runtime<State>, mods: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(mods));
    frames(rt, 2);
}

fn click(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x, y);
    frames(rt, 3);
}

fn cmd_click(rt: &mut Runtime<State>, at: (f32, f32)) {
    hold(rt, CMD);
    click(rt, at);
    hold(rt, Mods::default());
}

fn tap(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.touch(9, TouchPhase::Started, x, y, 0.0);
    rt.touch(9, TouchPhase::Ended, x, y, 0.05);
    frames(rt, 3);
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent {
            key: Key::Text(c.to_string()),
            mods: Mods::default(),
        });
        frames(rt, 1);
    }
}

fn showing(rt: &Runtime<State>) -> bool {
    matches!(rt.state.model.mode(), Mode::Popup(PopupState::List(l)) if l.popup == Popup::Questions)
}

fn shown(rt: &Runtime<State>) -> Option<String> {
    rt.state.model.questions().shown().map(|a| a.key.id.clone())
}

fn answering(rt: &mut Runtime<State>) {
    assert!(showing(rt), "the question stays open");
    assert_eq!(rt.state.answer.text, "half", "with its draft");
    type_text(rt, "!");
    assert_eq!(rt.state.answer.text, "half!", "and the keyboard");
}

fn file(rt: &Runtime<State>, fake: &Fake, address: &str, link: &str, answer: &str) {
    let cwd = rt.state.model.world().folder_of(address).unwrap_or("");
    let argv = model::links::Lookup::of(link).unwrap().argv(cwd);
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    exec_answers(fake, &argv, 0, answer);
}

fn opened(fake: &Fake) -> Vec<(Vec<String>, Option<String>)> {
    let runs = fake.core().runs();
    runs.iter()
        .map(|r| (r.argv.clone(), r.on.clone()))
        .collect()
}

fn draft_waits(rt: &mut Runtime<State>, id: &str) {
    assert!(showing(rt), "the question is back");
    assert_eq!(shown(rt).as_deref(), Some(id));
    assert_eq!(rt.state.answer.text, "half", "with its draft");
    type_text(rt, "!");
    assert_eq!(rt.state.answer.text, "half!", "and the keyboard");
}

fn act(rt: &mut Runtime<State>, action: model::Action) {
    rt.update(|s, tx| s.act(action, tx));
    frames(rt, 5);
}

fn file_in_front(rt: &Runtime<State>, asker: &str) -> String {
    assert!(!showing(rt), "the popup is out of the way");
    let terminal = rt.state.model.focused_terminal().expect("the file");
    assert_ne!(terminal, asker);
    let world = rt.state.model.world();
    let machine = |a: &str| a.split_once('/').map(|(m, _)| m.to_owned());
    assert_eq!(machine(terminal), machine(asker));
    let pane = world.pane_of(terminal).unwrap();
    assert!(
        rt.state
            .model
            .visible_terminals()
            .contains(&terminal.to_owned())
    );
    let slot = format!("pane-{}", pane.replace('/', ":"));
    assert_eq!(rt.presented_focus_key(), Some(slot.as_str()));
    pane
}

fn nvim(args: &[&str], on: Option<&str>) -> (Vec<String>, Option<String>) {
    let argv = std::iter::once("nvim").chain(args.iter().copied());
    (argv.map(str::to_owned).collect(), on.map(str::to_owned))
}

#[test]
fn a_click_on_a_web_link_in_the_context_opens_it_and_leaves_the_question_open() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    let at = context(&rt, "the mockup");
    click(&mut rt, at);
    assert_eq!(rt.take_url_requests(), [MOCKUP], "not the text it shows");
    let at = context(&rt, "https://mock.dev/old");
    click(&mut rt, at);
    assert_eq!(rt.take_url_requests(), ["https://mock.dev/old"]);
    let at = context(&rt, "first");
    click(&mut rt, at);
    assert!(rt.take_url_requests().is_empty(), "plain text");
    assert!(opened(&fake).is_empty());
    answering(&mut rt);
}

#[test]
fn a_double_click_opens_a_link_once_and_a_command_click_opens_it_too() {
    let (mut rt, _) = desktop(HERE, "Which one?");
    let (x, y) = context(&rt, "the mockup");
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }
    frames(&mut rt, 2);
    assert_eq!(rt.take_url_requests(), [MOCKUP]);
    rt.frame(1.0);
    cmd_click(&mut rt, (x, y));
    assert_eq!(rt.take_url_requests(), [MOCKUP]);
    rt.frame(1.0);
    hold(&mut rt, SHIFT);
    click(&mut rt, (x, y));
    hold(&mut rt, Mods::default());
    assert!(rt.take_url_requests().is_empty(), "shift selects");
}

#[test]
fn a_link_opens_from_the_line_it_wraps_onto() {
    let label = "the mockup of the logs page and of each machine's own log ".repeat(4);
    let path = format!("src/{}main.rs", "a-long-folder-name/".repeat(12));
    let text = format!(
        "Compare [{}](https://mock.dev/logs).\n\nSee {path} too.",
        label.trim()
    );
    for size in [SIZE, (760.0, 700.0)] {
        let (mut rt, fake) = desktop_at(size, HERE, &["Which one?"], &text);
        let first = context(&rt, "Compare");
        let end = context(&rt, "own log.");
        assert!(end.1 > first.1 + 10.0, "it wraps: {first:?} {end:?}");
        click(&mut rt, end);
        assert_eq!(rt.take_url_requests(), [MOCKUP]);

        file(&rt, &fake, HERE, &path, "0\tf\t/tmp/main.rs\n");
        let start = context(&rt, "See");
        let end = context(&rt, "main.rs");
        assert!(end.1 > start.1 + 10.0, "it wraps: {start:?} {end:?}");
        cmd_click(&mut rt, end);
        assert_eq!(opened(&fake), [nvim(&["--", "/tmp/main.rs"], None)]);
    }
}

#[test]
fn a_relative_link_opens_neovim_on_the_asking_agents_machine_in_its_folder() {
    for (address, on) in [(HERE, None), (THERE, Some("devbox"))] {
        let (mut rt, fake) = desktop(address, "Which one?");
        file(
            &rt,
            &fake,
            address,
            "docs/notes.md:4",
            "1\tf\t/srv/notes.md\n",
        );
        let at = context(&rt, "the notes");
        click(&mut rt, at);
        assert_eq!(
            opened(&fake),
            [nvim(&["+4", "--", "/srv/notes.md"], on)],
            "{address}"
        );
        assert!(rt.take_url_requests().is_empty(), "{address}");
        file_in_front(&rt, address);
        act(&mut rt, model::Action::PaneClose);
        assert_eq!(rt.state.model.focused_terminal(), Some(address));
        draft_waits(&mut rt, "q1");
    }
}

#[test]
fn text_a_command_click_opens_in_the_terminal_opens_with_one_here() {
    let (mut rt, fake) = desktop(THERE, "Which one?");
    file(&rt, &fake, THERE, "src/main.rs:7", "1\tf\t/srv/main.rs\n");
    let path = context(&rt, "src/main.rs:7");
    let url = context(&rt, "https://api.dev/v1");
    click(&mut rt, path);
    click(&mut rt, url);
    assert!(opened(&fake).is_empty(), "a plain click selects");
    assert!(rt.take_url_requests().is_empty());

    rt.pointer_move(path.0, path.1);
    frames(&mut rt, 1);
    assert_eq!(rt.state.hovered_context_link(), None);
    hold(&mut rt, CMD);
    assert!(rt.state.hovered_context_link().is_some(), "it lights up");
    hold(&mut rt, Mods::default());
    cmd_click(&mut rt, path);
    let main = nvim(&["+7", "--", "/srv/main.rs"], Some("devbox"));
    assert_eq!(opened(&fake), [main]);
    file_in_front(&rt, THERE);
    act(&mut rt, model::Action::PaneClose);
    cmd_click(&mut rt, url);
    assert_eq!(rt.take_url_requests(), ["https://api.dev/v1"]);
    draft_waits(&mut rt, "q1");
}

#[test]
fn a_link_that_leads_nowhere_says_so() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    let cwd = rt.state.model.world().folder_of(HERE).unwrap_or("");
    let argv = model::links::Lookup::of("docs/notes.md:4")
        .unwrap()
        .argv(cwd);
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    exec_answers(&fake, &argv, 1, "");
    let at = context(&rt, "the notes");
    click(&mut rt, at);
    let toast = &rt.state.toasts.shown.last().expect("a toast").toast;
    assert!(toast.body.starts_with("There's no docs/notes.md"));
    answering(&mut rt);
}

#[test]
fn a_question_opens_its_own_links_and_a_click_beside_them_shows_it() {
    let asked = "Build [the mockup](https://mock.dev/logs) or https://b.dev/n in src/a.rs?";
    let (mut rt, fake) = desktop_at(SIZE, HERE, &["First?", asked], CONTEXT);
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    for (words, url) in [
        ("the mockup", MOCKUP),
        ("https://b.dev/n", "https://b.dev/n"),
    ] {
        let at = question(&rt, words);
        click(&mut rt, at);
        assert_eq!(rt.take_url_requests(), [url]);
    }
    file(&rt, &fake, HERE, "src/a.rs?", "1\tf\t/tmp/src/a.rs\n");
    let path = question(&rt, "src/a.rs");
    cmd_click(&mut rt, path);
    assert_eq!(opened(&fake), [nvim(&["--", "/tmp/src/a.rs"], None)]);
    file_in_front(&rt, HERE);
    act(&mut rt, model::Action::PaneClose);
    assert_eq!(shown(&rt).as_deref(), Some("q1"), "a link isn't its row");
    draft_waits(&mut rt, "q1");

    let at = question(&rt, "Build");
    click(&mut rt, at);
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    let at = question(&rt, "First?");
    click(&mut rt, at);
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    click(&mut rt, path);
    assert_eq!(shown(&rt).as_deref(), Some("q2"), "a path takes ⌘");
}

#[test]
fn a_withdrawn_questions_links_still_open() {
    let (mut rt, fake) = desktop(HERE, "Build https://b.dev/n now?");
    exec_answers(
        &fake,
        &["pi-questions", "get", "s1", "q1"],
        0,
        r#"{"id":"q1","state":"withdrawn","reason":"Settled."}"#,
    );
    asks(&fake, HERE, &[], CONTEXT);
    frames(&mut rt, 10);
    let at = place(&rt, "/withdrawn-question", "https://b.dev/n");
    let at = (at.0 + 18.0, at.1 + 4.0);
    click(&mut rt, at);
    assert_eq!(rt.take_url_requests(), ["https://b.dev/n"]);

    let waits = |rt: &Runtime<State>| {
        assert!(showing(rt));
        assert_eq!(shown(rt).as_deref(), Some("q1"));
        assert!(rt.find("withdrawn").is_some(), "with the reason");
        assert_eq!(rt.state.answer.text, "half", "and the unsent draft");
    };
    notes_open(&mut rt, &fake, HERE);
    file_in_front(&rt, HERE);
    fake.update(fixtures::agent(
        "t10",
        "claude",
        herdr_proto::StatusState::Idle,
        "news meanwhile",
    ));
    frames(&mut rt, 3);
    act(&mut rt, model::Action::PaneClose);
    waits(&rt);

    let at = context(&rt, "t13");
    cmd_click(&mut rt, at);
    assert_eq!(rt.state.model.peeked(), Some("t13"));
    act(&mut rt, model::Action::ClosePeek);
    waits(&rt);
}

#[test]
fn a_drag_that_starts_on_a_link_selects_and_opens_nothing() {
    let (mut rt, _) = desktop(HERE, "Which one?");
    let (x, y) = context(&rt, "the mockup");
    rt.pointer_down(x, y);
    rt.frame(1.0 / 60.0);
    for step in 1..=10 {
        rt.pointer_move(x + 12.0 * step as f32, y);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(x + 120.0, y);
    frames(&mut rt, 2);
    let selected = rt.selected_text().expect("a selection");
    assert!(selected.contains("ckup"), "{selected}");
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn a_link_scrolled_out_of_sight_isnt_under_the_answer() {
    let lines: Vec<String> = (0..80).map(|i| format!("see src/file{i}.rs")).collect();
    let (mut rt, fake) = desktop_at(SIZE, HERE, &["Which one?"], &lines.join("\n\n"));
    let answer = rt.find("answer").expect("the answer");
    let field = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("answer"))
        .unwrap()
        .rect;
    hold(&mut rt, CMD);
    let mut y = field[1];
    while y < field[1] + field[3] {
        let mut x = field[0];
        while x < field[0] + 200.0 {
            click(&mut rt, (x, y));
            x += 25.0;
        }
        y += 6.0;
    }
    click(&mut rt, answer);
    hold(&mut rt, Mods::default());
    let looked = |c: &model::Request| matches!(c, model::Request::Exec(e) if e.argv[0] == "sh");
    assert!(!fake.core().calls.iter().any(looked));
    assert!(
        rt.state
            .toasts
            .shown
            .iter()
            .all(|t| t.toast.title != "Couldn't open the link")
    );
}

#[test]
fn links_open_at_every_zoom() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    file(&rt, &fake, HERE, "src/main.rs:7", "1\tf\t/tmp/main.rs\n");
    for steps in [3, -5] {
        rt.state.zoom_by(steps);
        frames(&mut rt, 10);
        let before = opened(&fake).len();
        let at = context(&rt, "src/main.rs:7");
        cmd_click(&mut rt, at);
        assert_eq!(opened(&fake).len(), before + 1, "zoom {}", rt.state.zoom());
        act(&mut rt, model::Action::PaneClose);
        let at = context(&rt, "the mockup");
        click(&mut rt, at);
        assert_eq!(rt.take_url_requests(), [MOCKUP], "zoom {}", rt.state.zoom());
        rt.frame(1.0);
    }
}

#[test]
fn a_command_click_on_a_terminals_name_peeks_at_it_and_closing_that_returns_to_the_question() {
    let (mut rt, _) = desktop_at(SIZE, HERE, &["First?", "Is t13 done?"], CONTEXT);
    rt.update(|s, tx| s.act(model::Action::Popup(model::PopupAction::Down), tx));
    frames(&mut rt, 2);
    type_text(&mut rt, "half");
    for at in [context(&rt, "t13"), question(&rt, "t13")] {
        click(&mut rt, at);
        assert_eq!(rt.state.model.peeked(), None);
        cmd_click(&mut rt, at);
        assert_eq!(rt.state.model.peeked(), Some("t13"));
        rt.update(|s, tx| s.act(model::Action::ClosePeek, tx));
        frames(&mut rt, 5);
        assert_eq!(rt.state.model.peeked(), None);
        assert_eq!(shown(&rt).as_deref(), Some("q2"));
        assert!(showing(&rt));
        assert_eq!(rt.state.answer.text, "half");
        rt.frame(1.0);
    }
    answering(&mut rt);
}

#[test]
fn the_question_comes_back_when_the_terminal_he_peeked_at_from_it_ends() {
    let (mut rt, fake) = desktop(HERE, "Is t13 done?");
    let at = question(&rt, "t13");
    cmd_click(&mut rt, at);
    assert_eq!(rt.state.model.peeked(), Some("t13"));
    let mut ended = fake.core().terminals["t13"].clone();
    ended.state = herdr_proto::TerminalState::Finished;
    ended.reason = Some(herdr_proto::Reason::Exited);
    fake.update(ended);
    frames(&mut rt, 5);
    assert_eq!(rt.state.model.peeked(), None);
    draft_waits(&mut rt, "q1");
}

fn asked_to_open(rt: &mut Runtime<State>) -> Vec<String> {
    let mut urls = rt.take_url_requests();
    for request in rt.state.take_mobile_requests() {
        if let Request::Open(link) = request {
            urls.push(link.url);
        }
    }
    urls
}

#[test]
fn a_tap_opens_links_on_iphone_ipad_and_android() {
    for (name, device, host_opens) in [
        ("iphone", Device::Phone, false),
        ("ipad", Device::Pad, false),
        ("android", Device::Phone, true),
    ] {
        let (mut rt, fake) = touch(name, device, host_opens, "Is https://b.dev/n ok?", CONTEXT);
        for (at, url) in [
            (context(&rt, "the mockup"), MOCKUP),
            (context(&rt, "https://api.dev/v1"), "https://api.dev/v1"),
            (question(&rt, "https://b.dev/n"), "https://b.dev/n"),
        ] {
            tap(&mut rt, at);
            assert_eq!(asked_to_open(&mut rt), [url], "{name}");
        }
        let at = context(&rt, "src/main.rs:7");
        tap(&mut rt, at);
        assert!(opened(&fake).is_empty(), "{name}: as in the terminal");

        file(&rt, &fake, HERE, "docs/notes.md:4", "1\tf\t/tmp/notes.md\n");
        let pane = rt.state.model.world().pane_of(HERE).unwrap();
        let tabs = |rt: &Runtime<State>| {
            let world = rt.state.model.world();
            world.space_of(&pane).unwrap().tabs.len()
        };
        let before = tabs(&rt);
        let at = context(&rt, "the notes");
        tap(&mut rt, at);
        assert_eq!(opened(&fake), [nvim(&["+4", "--", "/tmp/notes.md"], None)]);
        let own_tab = usize::from(device == Device::Phone);
        assert_eq!(
            tabs(&rt),
            before + own_tab,
            "{name}: where the terminal does"
        );
        let file = file_in_front(&rt, HERE);
        let closed = if device == Device::Phone {
            let world = rt.state.model.world();
            model::Action::CloseTabOf(world.tab_of(&file).unwrap().id.clone())
        } else {
            model::Action::PaneClose
        };
        act(&mut rt, closed);
        assert!(
            rt.state.wants_soft_keyboard(rt.presented_focus_key()),
            "{name}"
        );
        draft_waits(&mut rt, "q1");
    }
}

fn notes_open(rt: &mut Runtime<State>, fake: &Fake, asker: &str) {
    file(rt, fake, asker, "docs/notes.md:4", "1\tf\t/tmp/notes.md\n");
    let at = context(rt, "the notes");
    if rt.state.mobile.is_some() {
        tap(rt, at);
    } else {
        click(rt, at);
    }
}

fn pane_of(rt: &Runtime<State>, address: &str) -> String {
    rt.state.model.world().pane_of(address).unwrap()
}

#[test]
fn going_to_the_asking_agent_brings_the_question_back_once_with_the_file_still_open() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    notes_open(&mut rt, &fake, HERE);
    let file = file_in_front(&rt, HERE);
    type_text(&mut rt, "x");
    act(&mut rt, model::Action::FocusAgent("t13".into()));
    assert!(!showing(&rt), "another agent");
    act(&mut rt, model::Action::FocusPane(file.clone()));
    assert!(!showing(&rt), "back on the file");

    let slot = format!("/pane-{}/", pane_of(&rt, HERE));
    let agent = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("screen") && e.path.contains(&slot))
        .expect("the agent beside it")
        .rect;
    click(&mut rt, (agent[0] + 20.0, agent[1] + agent[3] - 20.0));
    draft_waits(&mut rt, "q1");
    act(&mut rt, model::Action::Popup(model::PopupAction::Close));
    act(&mut rt, model::Action::FocusPane(file));
    act(&mut rt, model::Action::FocusAgent(HERE.into()));
    assert!(!showing(&rt), "closing it means it");
}

#[test]
fn opening_the_question_again_by_hand_has_the_draft_and_it_returns_no_second_time() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    notes_open(&mut rt, &fake, HERE);
    file_in_front(&rt, HERE);
    act(&mut rt, model::Action::Open(Popup::Questions));
    draft_waits(&mut rt, "q1");
    act(&mut rt, model::Action::Popup(model::PopupAction::Close));
    act(&mut rt, model::Action::PaneClose);
    assert_eq!(rt.state.model.focused_terminal(), Some(HERE));
    assert!(!showing(&rt));
}

#[test]
fn opening_the_question_by_hand_over_a_peek_has_the_draft_and_it_returns_no_second_time() {
    let (mut rt, _) = desktop(HERE, "Is t13 done?");
    let at = question(&rt, "t13");
    cmd_click(&mut rt, at);
    assert_eq!(rt.state.model.peeked(), Some("t13"));
    act(&mut rt, model::Action::Open(Popup::Questions));
    draft_waits(&mut rt, "q1");
    act(&mut rt, model::Action::Popup(model::PopupAction::Close));
    assert_eq!(rt.state.model.peeked(), Some("t13"));
    act(&mut rt, model::Action::ClosePeek);
    assert_eq!(rt.state.model.peeked(), None);
    assert!(!showing(&rt));
}

#[test]
fn a_question_answered_elsewhere_meanwhile_doesnt_come_back() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    notes_open(&mut rt, &fake, HERE);
    asks(&fake, HERE, &[], CONTEXT);
    frames(&mut rt, 3);
    act(&mut rt, model::Action::PaneClose);
    assert_eq!(rt.state.model.focused_terminal(), Some(HERE));
    assert!(!showing(&rt));
}

#[test]
fn the_question_stays_up_until_the_file_is_there() {
    let (mut rt, fake) = desktop(HERE, "Which one?");
    fake.core().quiet = true;
    notes_open(&mut rt, &fake, HERE);
    assert!(showing(&rt), "still looking for it");
    fake.core().quiet = false;
    frames(&mut rt, 5);
    file_in_front(&rt, HERE);
    act(&mut rt, model::Action::PaneClose);
    draft_waits(&mut rt, "q1");
}

#[test]
fn on_iphone_closing_the_file_brings_the_question_back_over_the_session_he_was_in() {
    let (mut rt, fake) = touch("elsewhere", Device::Phone, false, "Which one?", CONTEXT);
    act(&mut rt, model::Action::Popup(model::PopupAction::Close));
    act(&mut rt, model::Action::FocusAgent("t10".into()));
    rt.frame(5.0);
    frames(&mut rt, 2);
    for by_agent in [false, true] {
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        frames(&mut rt, 3);
        let chip = format!("ag-{HERE}/body/line2/questions");
        let at = rt.find(&chip).expect("the chip");
        tap(&mut rt, at);
        frames(&mut rt, 10);
        assert_eq!(rt.state.answer.text, "half");
        notes_open(&mut rt, &fake, HERE);
        let file = file_in_front(&rt, HERE);
        assert!(
            rt.state.sidebar.shown().is_none(),
            "nor is the drawer over it"
        );
        let tab = rt.state.model.world().tab_of(&file).unwrap().id.clone();
        if by_agent {
            act(&mut rt, model::Action::FocusAgent(HERE.into()));
        } else {
            act(&mut rt, model::Action::CloseTabOf(tab));
            assert_eq!(rt.state.model.focused_terminal(), Some("t10"));
        }
        assert!(showing(&rt), "{by_agent}");
        assert_eq!(rt.state.answer.text, "half");
        act(&mut rt, model::Action::Popup(model::PopupAction::Close));
        rt.frame(1.0);
    }
}

#[test]
fn a_long_press_or_a_scroll_on_a_link_opens_nothing() {
    let long: Vec<String> = (0..60)
        .map(|i| format!("[Paragraph number {i}](https://mock.dev/{i})"))
        .collect();
    let (mut rt, _) = touch("press", Device::Phone, false, "Which?", &long.join("\n\n"));
    let (x, y) = context(&rt, "Paragraph number 4");
    rt.touch(1, TouchPhase::Started, x, y, 0.0);
    for _ in 0..50 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    rt.touch(1, TouchPhase::Ended, x, y, 0.9);
    frames(&mut rt, 3);
    assert!(rt.find("mobile-edit-menu").is_some(), "it selects");
    let other = context(&rt, "Paragraph number 1");
    tap(&mut rt, other);
    assert!(rt.find("mobile-edit-menu").is_none(), "a tap puts it away");
    assert!(asked_to_open(&mut rt).is_empty());

    let top = context(&rt, "Paragraph number 0").1;
    rt.touch(3, TouchPhase::Started, x, y, 2.0);
    for i in 1..=8 {
        let at = 2.0 + f64::from(i) * 0.02;
        rt.touch(3, TouchPhase::Moved, x, y - 8.0 * i as f32, at);
        frames(&mut rt, 1);
    }
    rt.touch(3, TouchPhase::Ended, x, y - 64.0, 2.4);
    frames(&mut rt, 5);
    assert!(
        context(&rt, "Paragraph number 0").1 < top - 20.0,
        "it scrolls"
    );
    assert!(asked_to_open(&mut rt).is_empty());
}
