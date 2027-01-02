use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::support::IsolatedCore;
use herdr_client::{ConnectOptions, Connection};
use herdr_frontend::fixtures::machines_core;
use herdr_frontend::link::{Fake, Link, Live, News, Opened, Out, PutFailed, Upload};
use herdr_frontend::{SIZE, State, app};
use herdr_proto::methods::TerminalRun;
use rune::{ClipboardContent, Env, Runtime};

const THERE: &str = "devbox/t2";

fn runtime() -> (Runtime<State>, Fake) {
    let fake = machines_core();
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 3);
    rt.state
        .step(0.0, model::Action::ShowSpace("devbox/sp-api".into()));
    rt.state.settle();
    frames(&mut rt, 3);
    assert!(
        rt.state.viewers.contains_key(THERE),
        "devbox/t2 is shown: {:?} {:?}",
        rt.state.viewers.keys().collect::<Vec<_>>(),
        rt.state.model.world().space("devbox/sp-api").is_some()
    );
    (rt, fake)
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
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

fn files(names: &[&str]) -> ClipboardContent {
    ClipboardContent::default().with_files(names.iter().map(|n| PathBuf::from(format!("/tmp/{n}"))))
}

fn toasts(rt: &Runtime<State>) -> Vec<(String, String)> {
    rt.state
        .toasts
        .shown
        .iter()
        .map(|t| (t.toast.title.clone(), t.toast.body.clone()))
        .collect()
}

#[test]
fn a_terminal_on_another_machine_gets_the_paths_where_its_files_landed() {
    let (mut rt, fake) = runtime();
    let from = fake.sent_to(THERE).len();
    rt.update(|s: &mut State, _| s.paste_content(THERE, &files(&["a.png", "b c.txt"])));
    frames(&mut rt, 3);
    assert_eq!(
        fake.core().puts,
        [(
            THERE.to_owned(),
            vec![
                Upload::File("/tmp/a.png".into()),
                Upload::File("/tmp/b c.txt".into())
            ]
        )]
    );
    let pasted = typed(&fake, THERE, from);
    assert!(
        pasted.contains("/there/a.png '/there/b c.txt' "),
        "{pasted:?}"
    );
    assert_eq!(toasts(&rt), [], "a quick upload shows no toast");
}

#[test]
fn a_file_that_cant_go_says_why_and_the_others_are_still_pasted() {
    let (mut rt, fake) = runtime();
    {
        let mut core = fake.core();
        core.put_fails
            .insert("gone.mov".into(), "herdr-core didn't answer in time".into());
        core.put_fails
            .insert("photos".into(), "it's a folder".into());
    }
    let from = fake.sent_to(THERE).len();
    rt.update(|s: &mut State, _| s.paste_content(THERE, &files(&["a.png", "gone.mov", "photos"])));
    frames(&mut rt, 3);
    let pasted = typed(&fake, THERE, from);
    assert!(pasted.contains("/there/a.png "), "{pasted:?}");
    assert!(!pasted.contains("gone.mov"), "{pasted:?}");
    assert_eq!(
        toasts(&rt),
        [
            (
                "Couldn't send gone.mov to devbox".to_owned(),
                "Herdr-core didn't answer in time".to_owned()
            ),
            (
                "Couldn't send photos to devbox".to_owned(),
                "It's a folder".to_owned()
            ),
        ]
    );
}

#[test]
fn an_upload_that_takes_a_while_shows_how_far_it_got_until_it_lands() {
    let (mut rt, fake) = runtime();
    fake.core().hold_puts = true;
    let from = fake.sent_to(THERE).len();
    let upload = Upload::Bytes {
        name: "shot.png".into(),
        data: vec![7u8; 3 << 20].into(),
    };
    rt.update(|s: &mut State, _| s.send(THERE, vec![upload]));
    frames(&mut rt, 3);
    assert_eq!(toasts(&rt), [], "not before it has gone on a while");
    frames(&mut rt, 40);
    assert_eq!(
        toasts(&rt),
        [(
            "Sending shot.png to devbox".to_owned(),
            "1.5 of 3.0 MB".to_owned()
        )]
    );
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("1.5 of 3.0 MB")),
        "the toast draws"
    );
    frames(&mut rt, 600);
    assert_eq!(toasts(&rt).len(), 1);
    assert_eq!(typed(&fake, THERE, from), "");

    fake.core().finish_puts();
    frames(&mut rt, 3);
    assert_eq!(toasts(&rt), [], "it goes once the file is there");
    assert!(typed(&fake, THERE, from).contains("/there/shot.png "));
}

#[test]
fn stop_ends_the_send_its_toast_is_about_and_pastes_what_came_whole() {
    let (mut rt, fake) = runtime();
    fake.core().hold_puts = true;
    let from = fake.sent_to(THERE).len();
    let upload = |name: &str| Upload::Bytes {
        name: name.into(),
        data: vec![7u8; 3 << 20].into(),
    };
    rt.update(|s: &mut State, _| s.send(THERE, vec![upload("a.mov"), upload("b.mov")]));
    frames(&mut rt, 40);
    assert_eq!(toasts(&rt).len(), 1);
    let id = rt.state.toasts.shown[0].id;
    let key = format!("toast-{id}-stop");
    let elements = rt.elements();
    let stop = elements.iter().find(|e| e.path.ends_with(&key));
    let [x, y, w, h] = stop.expect("a Stop button").rect;
    assert!(
        w.round() >= 44.0 && h.round() >= 44.0,
        "a finger hits it: {w} by {h}"
    );
    rt.pointer_down(x + w / 2.0, y + h / 2.0);
    rt.pointer_up(x + w / 2.0, y + h / 2.0);
    frames(&mut rt, 60);
    assert_eq!(fake.core().stopped_puts, [1]);
    assert_eq!(toasts(&rt), [], "it goes at once and stays away");

    fake.core().finish_puts();
    frames(&mut rt, 3);
    assert!(typed(&fake, THERE, from).contains("/there/a.mov /there/b.mov "));
    assert_eq!(toasts(&rt), []);
}

#[test]
fn a_stopped_send_says_nothing_when_the_app_lets_its_core_go() {
    let (mut rt, fake) = runtime();
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "a.mov".into(),
        data: vec![7u8; 3 << 20].into(),
    };
    rt.update(|s: &mut State, _| s.send(THERE, vec![upload]));
    frames(&mut rt, 40);
    let id = rt.state.toasts.shown[0].id;
    rt.state.stop_send(id);
    rt.state.disconnect("in the background");
    frames(&mut rt, 60);
    assert_eq!(toasts(&rt), []);
}

#[test]
fn a_click_beside_stop_only_puts_the_toast_away() {
    let (mut rt, fake) = runtime();
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "a.mov".into(),
        data: vec![7u8; 3 << 20].into(),
    };
    rt.update(|s: &mut State, _| s.send(THERE, vec![upload]));
    frames(&mut rt, 40);
    let id = rt.state.toasts.shown[0].id;
    let title = format!("toast-{id}-title");
    let elements = rt.elements();
    let title = elements.iter().find(|e| e.path.ends_with(&title)).unwrap();
    let [x, y, _, h] = title.rect;
    rt.pointer_down(x + 5.0, y + h / 2.0);
    rt.pointer_up(x + 5.0, y + h / 2.0);
    frames(&mut rt, 60);
    assert_eq!(toasts(&rt), []);
    assert_eq!(fake.core().stopped_puts, Vec::<u64>::new());
}

#[test]
fn a_terminal_on_this_computer_gets_its_paths_with_nothing_sent() {
    let (mut rt, fake) = runtime();
    rt.update(|s: &mut State, _| {
        assert!(s.on_this_device("t1"));
        assert!(!s.on_this_device(THERE));
        s.paste_content("t1", &files(&["a.png"]));
    });
    frames(&mut rt, 3);
    assert!(fake.core().puts.is_empty());
}

const WAIT: Duration = Duration::from_secs(60);

fn live(core: &IsolatedCore) -> Live {
    live_waking(core, || {})
}

fn live_waking(core: &IsolatedCore, wake: impl Fn() + Send + Sync + 'static) -> Live {
    let mut link = Live::new(core.transport());
    link.start(Arc::new(wake));
    let deadline = Instant::now() + WAIT;
    loop {
        let mut news = Vec::new();
        link.poll(&mut news);
        if news.iter().any(|n| matches!(n, News::Connected(_))) {
            return link;
        }
        assert!(Instant::now() < deadline, "timed out connecting");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn put(
    link: &mut Live,
    address: &str,
    uploads: Vec<Upload>,
) -> (Vec<u64>, Vec<String>, Vec<PutFailed>) {
    link.put(1, address, uploads);
    let deadline = Instant::now() + WAIT;
    let mut sent = Vec::new();
    loop {
        let mut news = Vec::new();
        link.poll(&mut news);
        for item in news {
            match item {
                News::Sending { id: 1, sent: n, .. } => sent.push(n),
                News::Put {
                    id: 1,
                    paths,
                    failed,
                    ..
                } => return (sent, paths, failed),
                _ => {}
            }
        }
        assert!(Instant::now() < deadline, "timed out sending");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn shell(conn: &Connection, on: Option<&str>) -> String {
    conn.call(TerminalRun {
        argv: vec!["/bin/sh".into(), "-c".into(), "exec cat".into()],
        on: on.map(str::to_owned),
        ..Default::default()
    })
    .wait()
    .expect("terminal.run")
    .terminal
    .address
}

fn pattern(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

#[test]
fn files_land_beside_the_terminal_in_pieces_here_and_on_another_machine() {
    let Some(here) = IsolatedCore::new() else {
        return;
    };
    let Some(there) = IsolatedCore::new() else {
        return;
    };
    let added = here.hc(&[
        "machine",
        "add",
        "--via",
        &there.via(),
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
    let local = shell(&conn, None);
    let remote = shell(&conn, Some("devbox"));
    assert!(remote.starts_with("devbox/"), "{remote}");
    let mut link = live(&here);

    let scratch = std::env::temp_dir().join(format!("herdr-send-files-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let file = scratch.join("shot.png");
    let data = pattern(600 << 10);
    std::fs::write(&file, &data).unwrap();
    let folder = scratch.join("photos");
    std::fs::create_dir(&folder).unwrap();
    let (sent, paths, failed) = put(
        &mut link,
        &local,
        vec![Upload::File(file.clone()), Upload::File(folder)],
    );
    assert_eq!(paths.len(), 1, "{failed:?}");
    assert!(paths[0].ends_with("/shot.png"), "{}", paths[0]);
    assert!(
        paths[0].starts_with(&*here.folder().to_string_lossy()),
        "{}",
        paths[0]
    );
    assert_eq!(std::fs::read(&paths[0]).unwrap(), data);
    assert_eq!(sent, [0, 256 << 10, 512 << 10, 600 << 10]);
    assert_eq!(
        failed,
        [PutFailed {
            name: "photos".into(),
            why: "it's a folder".into(),
            lost: false,
        }]
    );

    let (_, again, _) = put(&mut link, &local, vec![Upload::File(file.clone())]);
    assert_ne!(again, paths);
    assert_eq!(std::fs::read(&again[0]).unwrap(), data);

    let image = pattern(5000);
    let (sent, paths, failed) = put(
        &mut link,
        &remote,
        vec![Upload::Bytes {
            name: "herdr-paste-1.png".into(),
            data: image.clone().into(),
        }],
    );
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(sent.last(), Some(&5000));
    assert!(
        paths[0].starts_with(&*there.folder().to_string_lossy()),
        "lands in devbox's own folder: {}",
        paths[0]
    );
    assert_eq!(std::fs::read(&paths[0]).unwrap(), image);

    let recording = scratch.join("recording.mov");
    let data = pattern((8 << 20) + 700_001);
    std::fs::write(&recording, &data).unwrap();
    for (address, core) in [(&local, &here), (&remote, &there)] {
        let opened = Upload::Open {
            name: "opened.mov".into(),
            file: Opened::new(std::fs::File::open(&recording).unwrap()),
        };
        let (sent, paths, failed) = put(
            &mut link,
            address,
            vec![Upload::File(recording.clone()), opened],
        );
        assert!(failed.is_empty(), "{failed:?}");
        assert!(paths[0].ends_with("/recording.mov"), "{}", paths[0]);
        assert!(paths[1].ends_with("/opened.mov"), "{}", paths[1]);
        for path in &paths {
            assert!(
                path.starts_with(&*core.folder().to_string_lossy()),
                "{path}"
            );
            assert!(std::fs::read(path).unwrap() == data, "{path} came whole");
        }
        assert!(sent.len() > 60, "each piece moves it on: {}", sent.len());
        assert!(sent.windows(2).all(|w| w[0] <= w[1]), "{sent:?}");
        assert_eq!(sent.last(), Some(&(2 * data.len() as u64)));
    }

    let (_, paths, failed) = put(&mut link, "t999", vec![Upload::File(file)]);
    assert!(paths.is_empty());
    assert_eq!(failed.len(), 1);
    assert!(!failed[0].why.is_empty());

    drop(link);
    drop(conn);
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
fn a_big_file_that_fails_on_the_way_leaves_nothing_behind() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let conn = Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect");
    let terminal = shell(&conn, None);
    let mut link = live(&core);
    let small = Upload::Bytes {
        name: "small.txt".into(),
        data: b"small".as_slice().into(),
    };
    let (_, paths, _) = put(&mut link, &terminal, vec![small]);
    let small = PathBuf::from(&paths[0]);
    let landed = small.with_file_name("cut.mov");

    let source = std::env::temp_dir().join(format!("herdr-cut-{}.mov", std::process::id()));
    let cut = std::fs::File::create(&source).unwrap();
    cut.set_len(64 << 20).unwrap();
    let upload = Upload::Open {
        name: "cut.mov".into(),
        file: Opened::new(std::fs::File::open(&source).unwrap()),
    };
    std::fs::remove_file(&source).unwrap();
    link.put(1, &terminal, vec![upload]);
    let deadline = Instant::now() + WAIT;
    let failed = loop {
        let mut news = Vec::new();
        link.poll(&mut news);
        let mut ended = None;
        for item in news {
            match item {
                News::Sending { sent, .. } if sent > 0 => cut.set_len(0).unwrap(),
                News::Put { paths, failed, .. } => {
                    assert_eq!(paths, Vec::<String>::new());
                    ended = Some(failed);
                }
                _ => {}
            }
        }
        if let Some(failed) = ended {
            break failed;
        }
        assert!(Instant::now() < deadline, "timed out sending");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        failed,
        [PutFailed {
            name: "cut.mov".into(),
            why: "it got shorter while it was being sent".into(),
            lost: false,
        }]
    );
    while landed.exists() {
        assert!(Instant::now() < deadline, "the part that came is removed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(small.exists());
}

#[test]
fn a_stopped_send_keeps_what_came_and_says_which_files_came_whole() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let conn = Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect");
    let terminal = shell(&conn, None);
    let mut link = live(&core);
    let upload = |name: &str, data: Vec<u8>| Upload::Bytes {
        name: name.into(),
        data: data.into(),
    };
    let whole = pattern(300 << 10);
    let long = pattern(64 << 20);
    link.put(
        1,
        &terminal,
        vec![
            upload("whole.txt", whole.clone()),
            upload("long.mov", long.clone()),
            upload("after.txt", whole.clone()),
        ],
    );
    let deadline = Instant::now() + WAIT;
    let (paths, failed) = 'sent: loop {
        let mut news = Vec::new();
        link.poll(&mut news);
        for item in news {
            match item {
                News::Sending { sent, .. } if sent > whole.len() as u64 => link.stop_put(1),
                News::Put { paths, failed, .. } => break 'sent (paths, failed),
                _ => {}
            }
        }
        assert!(Instant::now() < deadline, "timed out stopping");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(failed, []);
    assert_eq!(paths.len(), 1, "{paths:?}");
    let landed = PathBuf::from(&paths[0]);
    assert!(std::fs::read(&landed).unwrap() == whole);
    let part = std::fs::read(landed.with_file_name("long.mov")).expect("the part stays");
    assert!(
        !part.is_empty() && part.len() < long.len(),
        "{}",
        part.len()
    );
    assert!(long.starts_with(&part));
    assert!(!landed.with_file_name("after.txt").exists());
}

#[test]
fn a_piece_that_fails_after_stop_removes_nothing_and_is_no_failure() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let conn = Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect");
    let terminal = shell(&conn, None);
    let pipe = core.folder().join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let landed = Arc::new(std::sync::OnceLock::<PathBuf>::new());
    let (blocked, blocks) = std::sync::mpsc::channel();
    // Between two pieces the file becomes a pipe, so the next piece waits there for a reader.
    let mut link = live_waking(&core, {
        let landed = landed.clone();
        move || {
            let sender = std::thread::current().name() == Some("hc-put");
            if let Some(landed) = landed.get().filter(|p| sender && p.exists())
                && std::fs::rename(&pipe, landed).is_ok()
            {
                let _ = blocked.send(());
            }
        }
    });
    let upload = |name: &str, size: usize| Upload::Bytes {
        name: name.into(),
        data: pattern(size).into(),
    };
    let (_, paths, _) = put(&mut link, &terminal, vec![upload("small.txt", 5)]);
    let long = PathBuf::from(&paths[0]).with_file_name("long.mov");
    landed.set(long.clone()).unwrap();
    link.put(1, &terminal, vec![upload("long.mov", 1 << 20)]);
    blocks.recv_timeout(WAIT).expect("the first piece landed");
    let mut reader = std::fs::File::open(&long).unwrap();
    link.stop_put(1);
    std::fs::remove_file(&long).unwrap();
    std::fs::write(&long, "what came").unwrap();
    std::io::copy(&mut reader, &mut std::io::sink()).unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        let mut news = Vec::new();
        link.poll(&mut news);
        if let Some(News::Put { paths, failed, .. }) =
            news.into_iter().find(|n| matches!(n, News::Put { .. }))
        {
            assert_eq!((paths, failed), (vec![], vec![]));
            break;
        }
        assert!(Instant::now() < deadline, "timed out stopping");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (_, paths, _) = put(&mut link, &terminal, vec![upload("next.txt", 600 << 10)]);
    assert_eq!(paths.len(), 1);
    assert_eq!(std::fs::read_to_string(&long).unwrap(), "what came");
}
