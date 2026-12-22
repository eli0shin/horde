use crate::support;

use base64::Engine as _;
use herdr_proto::ErrorKind;
use herdr_proto::methods::ExecResult;
use model::{Action, Effect, Event, Level, links};
use support::*;

fn one_pane() -> Core {
    Core::new(
        doc(vec![space("sp1", vec![tab("tb1", vec![pane("p1", "t1")])])]),
        vec![shell("t1", "/home/me/code/one")],
    )
}

fn printed(stdout: &str) -> Result<ExecResult, herdr_proto::RpcError> {
    Ok(ExecResult {
        code: Some(0),
        stdout: base64::engine::general_purpose::STANDARD.encode(stdout),
        ..Default::default()
    })
}

fn click(m: &mut model::Model, core: &mut Core, address: &str, link: &str) -> Vec<Effect> {
    drive(
        m,
        core,
        Action::OpenLink {
            address: address.into(),
            link: link.into(),
            click: Some(7),
        },
    )
}

fn toasts(fx: &[Effect]) -> Vec<&str> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Toast(t) => Some(t.body.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_url_goes_to_the_opener() {
    let mut core = one_pane();
    let mut m = connected(&mut core);
    let fx = click(&mut m, &mut core, "t1", "https://example.com/x?a=1");
    assert!(fx.contains(&Effect::Open("https://example.com/x?a=1".into())));
    assert!(core.execs().is_empty());
}

#[test]
fn a_file_uri_is_a_path_on_the_panes_machine() {
    let mut core = one_pane();
    let mut m = connected(&mut core);
    core.exec = printed("0\tf\t/home/me/code/one/src/main.rs\n");
    let fx = click(
        &mut m,
        &mut core,
        "t1",
        "file:///home/me/code/one/src/main%20x.rs",
    );
    assert!(!fx.iter().any(|e| matches!(e, Effect::Open(_))));
    let (argv, on) = core.execs().pop().unwrap();
    assert_eq!(on, None);
    assert_eq!(argv[5..], ["/home/me/code/one/src/main x.rs"]);
    let run = core.runs().pop().expect("Neovim in a split");
    assert_eq!(run.argv, ["nvim", "--", "/home/me/code/one/src/main.rs"]);

    let calls = core.execs().len();
    let fx = click(&mut m, &mut core, "t1", "file://elsewhere/tmp/a.rs");
    assert!(!fx.iter().any(|e| matches!(e, Effect::Open(_))));
    assert_eq!(core.execs().len(), calls);
    assert_eq!(
        toasts(&fx),
        ["Horde can't read the file link file://elsewhere/tmp/a.rs"]
    );
}

#[test]
fn a_source_file_opens_in_neovim_to_the_right_at_its_place() {
    let mut core = one_pane();
    let mut m = connected(&mut core);
    core.exec = printed("1\tf\t/home/me/code/one/src/main.rs\n");
    click(&mut m, &mut core, "t1", "src/main.rs:42:7");
    let (argv, on) = core.execs().pop().unwrap();
    assert_eq!(on, None);
    assert_eq!(argv[..3], ["sh", "-c", links::FIND]);
    assert_eq!(
        argv[3..],
        ["sh", "/home/me/code/one", "src/main.rs:42:7", "src/main.rs"]
    );
    let run = core.runs().pop().expect("a terminal for Neovim");
    assert_eq!(
        run.argv,
        [
            "nvim",
            "+call cursor(42, 7)",
            "--",
            "/home/me/code/one/src/main.rs"
        ]
    );
    assert_eq!(run.cwd.as_deref(), Some("/home/me/code/one"));
    let doc = core.doc(None);
    let panes: Vec<String> = doc
        .tab("tb1")
        .unwrap()
        .root
        .panes()
        .iter()
        .map(|n| n.id.clone())
        .collect();
    assert_eq!(panes.len(), 2);
    assert_eq!(
        panes[0], "p1",
        "the new pane is to the right of the clicked one"
    );
}

#[test]
fn on_the_phone_a_source_file_opens_in_a_new_tab_after_the_panes_own() {
    let mut core = Core::new(
        doc(vec![space(
            "sp1",
            vec![
                tab("tb1", vec![pane("p1", "t1")]),
                tab("tb2", vec![pane("p2", "t2")]),
            ],
        )]),
        vec![
            shell("t1", "/home/me/code/one"),
            shell("t2", "/home/me/code/two"),
        ],
    );
    let mut m = connected(&mut core);
    m.set_links_open_tabs(true);
    core.exec = printed("0\tf\t/home/me/code/one/src/main.rs\n");
    click(
        &mut m,
        &mut core,
        "t1",
        "file:///home/me/code/one/src/main.rs",
    );
    let run = core.runs().pop().expect("a terminal for Neovim");
    assert_eq!(run.argv, ["nvim", "--", "/home/me/code/one/src/main.rs"]);
    assert_eq!(run.cwd.as_deref(), Some("/home/me/code/one"));
    let doc = core.doc(None);
    let tabs = &doc.spaces[0].tabs;
    assert_eq!(tabs.len(), 3);
    assert_eq!((tabs[0].id.as_str(), tabs[2].id.as_str()), ("tb1", "tb2"));
    assert_eq!(
        tabs[0].root.panes().len(),
        1,
        "the clicked tab keeps one pane"
    );
    let opened = tabs[1].root.panes()[0].id.clone();
    assert_eq!(m.focused_pane(), Some(opened), "the new tab is shown");
}

#[test]
fn folders_and_other_files_here_go_to_the_opener() {
    let mut core = one_pane();
    let mut m = connected(&mut core);
    core.exec = printed("0\td\t/home/me/code/one/src\n");
    let fx = click(&mut m, &mut core, "t1", "src/");
    assert!(fx.contains(&Effect::Open("/home/me/code/one/src".into())));
    core.exec = printed("0\tf\t/home/me/shot.png\n");
    let fx = click(&mut m, &mut core, "t1", "~/shot.png");
    assert!(fx.contains(&Effect::Open("/home/me/shot.png".into())));
    assert!(core.runs().is_empty());
}

#[test]
fn a_path_found_nowhere_and_a_failed_lookup_say_so() {
    let mut core = one_pane();
    let mut m = connected(&mut core);
    core.exec = exited(1);
    let fx = click(&mut m, &mut core, "t1", "src/gone.rs:4");
    assert!(!fx.iter().any(|e| matches!(e, Effect::Open(_))));
    assert_eq!(
        toasts(&fx),
        ["There's no src/gone.rs in /home/me/code/one on This computer"]
    );
    assert!(fx.contains(&Effect::HeldClick {
        click: 7,
        send: true,
    }));
    let fx = click(&mut m, &mut core, "t1", "file:///srv/gone.rs");
    assert_eq!(toasts(&fx), ["There's no /srv/gone.rs on This computer"]);
    assert!(core.runs().is_empty());

    core.exec = Ok(ExecResult {
        timed_out: true,
        ..Default::default()
    });
    let fx = click(&mut m, &mut core, "t1", "src/main.rs");
    assert_eq!(toasts(&fx), ["Looking for it took longer than 10 s"]);
    assert!(fx.contains(&Effect::HeldClick {
        click: 7,
        send: false,
    }));

    core.exec = Err(error(ErrorKind::Unavailable, "machine is gone"));
    let fx = click(&mut m, &mut core, "t1", "src/main.rs");
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::Toast(t) if t.level == Level::Error && t.body == "machine is gone"
    )));
}

#[test]
fn a_remote_pane_looks_up_and_opens_there_with_no_opener() {
    let mut core = one_pane();
    core.docs.insert(
        Some("devbox".into()),
        (
            doc(vec![space("sp9", vec![tab("tb9", vec![pane("p9", "t9")])])]),
            4,
        ),
    );
    core.terminals
        .insert("devbox/t9".into(), shell("devbox/t9", "/srv"));
    let mut m = connected(&mut core);
    let mut devbox = herdr_proto::types::MachineView {
        state: herdr_proto::types::MachineState::Connected,
        ..Default::default()
    };
    devbox.machine.name = "devbox".into();
    drive(&mut m, &mut core, Event::Machines(vec![devbox]));

    core.exec = printed("0\tf\t/srv/app.py\n");
    click(&mut m, &mut core, "devbox/t9", "app.py");
    let (argv, on) = core.execs().pop().unwrap();
    assert_eq!(on.as_deref(), Some("devbox"));
    assert_eq!(argv[4], "/srv");
    let run = core.runs().pop().unwrap();
    assert_eq!(run.on.as_deref(), Some("devbox"));
    assert_eq!(run.argv, ["nvim", "--", "/srv/app.py"]);

    core.exec = printed("0\tf\t/srv/notes.md\n");
    click(&mut m, &mut core, "devbox/t9", "file:///srv/notes.md");
    let (argv, _) = core.execs().pop().unwrap();
    assert_eq!(argv[5..], ["/srv/notes.md"]);

    core.exec = printed("0\tf\t/srv/plot.png\n");
    let runs = core.runs().len();
    let fx = click(&mut m, &mut core, "devbox/t9", "plot.png");
    assert!(!fx.iter().any(|e| matches!(e, Effect::Open(_))));
    assert_eq!(
        toasts(&fx),
        ["/srv/plot.png is on devbox, and isn't a kind of file Horde opens in Neovim"]
    );
    assert_eq!(core.runs().len(), runs);
}

#[test]
fn in_the_ios_app_a_path_on_the_core_has_no_opener_and_a_url_opens_on_the_device() {
    let mut core = one_pane();
    let mut m = connected(&mut core);
    assert!(m.runs_here("t1"));
    m.set_local_name(Some("MacBook".into()));
    assert!(!m.runs_here("t1"));
    assert!(!m.runs_here("devbox/t9"));

    core.exec = printed("0\tf\t/home/me/shot.png\n");
    let fx = click(&mut m, &mut core, "t1", "~/shot.png");
    assert!(!fx.iter().any(|e| matches!(e, Effect::Open(_))));
    core.exec = printed("1\tf\t/home/me/code/one/src/main.rs\n");
    click(&mut m, &mut core, "t1", "src/main.rs");
    assert!(core.runs().pop().is_some());

    let fx = click(&mut m, &mut core, "t1", "https://example.com/");
    assert!(fx.contains(&Effect::Open("https://example.com/".into())));
}

#[test]
fn a_link_keeps_its_line_in_every_spelling() {
    let place = |line, col| Some(links::Place { line, col });
    for (link, spelling, at) in [
        ("README.md:42", "README.md", place(42, None)),
        ("../x.md:42:7", "../x.md", place(42, Some(7))),
        ("src/a.rs#L42", "src/a.rs", place(42, None)),
        ("src/a.rs#L42-L50", "src/a.rs", place(42, None)),
        ("src/a.rs#L42C7", "src/a.rs", place(42, Some(7))),
        ("notes/a.md#the-plan", "notes/a.md", None),
        ("notes/a%20b.md", "notes/a b.md", None),
        ("file:///srv/a.rs#L42", "/srv/a.rs", place(42, None)),
    ] {
        let lookup = links::Lookup::of(link).unwrap();
        assert_eq!(lookup.spellings.last().unwrap(), spelling, "{link}");
        assert_eq!(*lookup.places.last().unwrap(), at, "{link}");
    }
}

#[test]
fn a_path_is_a_link_with_no_scheme_even_with_a_line() {
    for path in [
        "notes/a.md",
        "../x.md",
        "README.md",
        "README.md:42",
        "Makefile:42",
        "~/x",
    ] {
        assert!(links::is_path(path) && !links::is_url(path), "{path}");
    }
    for other in [
        "",
        "#heading",
        "https://example.com:8080",
        "mailto:me@example.com",
        "tel:123",
        "file:///etc/hosts",
    ] {
        assert!(!links::is_path(other), "{other}");
    }
}

#[test]
fn urls_are_links_with_a_scheme_other_than_file() {
    assert!(links::is_url("https://example.com"));
    assert!(links::is_url("mailto:me@example.com"));
    assert!(!links::is_url("FILE:///etc/hosts"));
    assert!(!links::is_url("src/main.rs:12"));
    assert!(!links::is_url("~/x"));
}

#[test]
fn the_device_opens_web_and_mail_links_only() {
    assert!(links::device_opens("https://example.com"));
    assert!(links::device_opens("HTTP://example.com"));
    assert!(links::device_opens("mailto:me@example.com"));
    for other in [
        "ssh://devbox",
        "git://x/y",
        "tel:123",
        "file:///etc/hosts",
        "src/main.rs",
    ] {
        assert!(!links::device_opens(other), "{other}");
    }
}
