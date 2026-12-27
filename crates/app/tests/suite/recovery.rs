use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::support::IsolatedCore;
use herdr_client::{ConnectOptions, Connection, Transport};
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{demo_core, pane, split, tab};
use herdr_frontend::link::{Fake, Live, Out};
use herdr_frontend::state::Attach;
use herdr_frontend::{SIZE, State, app};
use herdr_proto::methods::{DocGet, DocSet, TerminalGet, TerminalRun};
use rune::{Env, Ime, Key, KeyEvent, Mods, Runtime};
use serde_json::json;

const FRAME: f64 = 1.0 / 60.0;

fn runtime() -> (Runtime<State>, Fake) {
    let fake = demo_core();
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    pass(&mut rt, 0.1);
    (rt, fake)
}

fn pass(rt: &mut Runtime<State>, secs: f64) {
    for _ in 0..(secs / FRAME).ceil() as usize {
        rt.invalidate();
        rt.frame(FRAME);
    }
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        let key = match c {
            '\r' => Key::Enter,
            c => Key::Text(c.to_string()),
        };
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(FRAME);
    }
}

fn typed(fake: &Fake, from: usize) -> String {
    let bytes: Vec<u8> = fake.sent_to("t1")[from..]
        .iter()
        .filter_map(|out| match out {
            Out::Input(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn attaches(fake: &Fake, address: &str) -> usize {
    let core = fake.core();
    core.attaches
        .iter()
        .filter(|a| a.terminal == address)
        .count()
}

fn toasts(rt: &Runtime<State>) -> Vec<&str> {
    let shown = &rt.state.toasts.shown;
    shown.iter().map(|t| t.toast.title.as_str()).collect()
}

#[test]
fn a_terminal_whose_attach_was_refused_is_tried_until_it_answers() {
    let (mut rt, fake) = runtime();
    fake.core().refuse_attaches = Some("devbox didn't answer within 30 s".into());
    fake.drop_connection();
    pass(&mut rt, 0.1);
    let before = attaches(&fake, "t1");
    type_text(&mut rt, "ls");
    pass(&mut rt, 10.0);
    let tries = attaches(&fake, "t1") - before;
    assert!((3..=6).contains(&tries), "{tries} tries in 10 s");

    let from = fake.sent_to("t1").len();
    fake.core().refuse_attaches = None;
    pass(&mut rt, 5.5);
    assert_eq!(rt.state.viewers["t1"].attach, Attach::Attached);
    assert_eq!(typed(&fake, from), "ls");
    let sent = fake.sent_to("t1");
    let sized = sent[from..]
        .iter()
        .position(|o| matches!(o, Out::Resize { .. }));
    let letters = sent[from..].iter().position(|o| matches!(o, Out::Input(_)));
    assert!(sized < letters, "{:?}", &sent[from..]);
    fake.output("t1", b"\x1bcback");
    pass(&mut rt, 0.2);
    let screen = rt.state.viewers["t1"].pane.as_ref().unwrap();
    assert!(screen.snapshot.text().contains("back"));
}

#[test]
fn letters_typed_before_a_terminal_answers_reach_it_and_the_mouse_doesnt() {
    let (mut rt, fake) = runtime();
    fake.output("t1", b"\x1b[?1000h\x1b[?1006h");
    pass(&mut rt, 0.1);
    fake.core().hold_attaches = true;
    fake.drop_connection();
    pass(&mut rt, 0.1);
    let from = fake.sent_to("t1").len();
    type_text(&mut rt, "a");
    rt.ime(Ime::Commit("é".into()));
    let (x, y) = rt.find("pane-pn-1").expect("the pane");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    type_text(&mut rt, "b\r");
    pass(&mut rt, 0.2);
    assert_eq!(typed(&fake, from), "");
    fake.core().finish_attaches();
    pass(&mut rt, 0.2);
    assert_eq!(typed(&fake, from), "aéb\r");
    assert_eq!(toasts(&rt), [""; 0]);
}

#[test]
fn letters_typed_while_the_connection_isnt_answering_wait_for_it() {
    let (mut rt, fake) = runtime();
    let from = fake.sent_to("t1").len();
    fake.wait(true);
    pass(&mut rt, 0.1);
    type_text(&mut rt, "one");
    pass(&mut rt, 0.1);
    assert_eq!(typed(&fake, from), "");
    fake.wait(false);
    type_text(&mut rt, " two");
    pass(&mut rt, 0.1);
    assert_eq!(typed(&fake, from), "one two");

    fake.wait(true);
    type_text(&mut rt, " three");
    fake.drop_connection();
    pass(&mut rt, 0.2);
    assert_eq!(typed(&fake, from), "one two three");
    assert_eq!(toasts(&rt), [""; 0]);
}

#[test]
fn letters_typed_for_a_program_that_restarted_dont_reach_the_new_one() {
    let (mut rt, fake) = runtime();
    let from = fake.sent_to("t1").len();
    fake.wait(true);
    type_text(&mut rt, "rm");
    fake.core().hold_attaches = true;
    fake.restart("t1", 8);
    fake.wait(false);
    pass(&mut rt, 0.1);
    type_text(&mut rt, "ls");
    pass(&mut rt, 0.1);
    assert_eq!(typed(&fake, from), "");
    fake.core().finish_attaches();
    pass(&mut rt, 0.2);
    assert_eq!(typed(&fake, from), "ls", "typed for the new one");
}

#[test]
fn letters_kept_through_a_reconnect_reach_only_the_program_they_were_typed_for() {
    for (after, expected) in [(7, "ls\r"), (8, "")] {
        let fake = demo_core();
        let runs = |pid| fake.core().terminals.get_mut("t1").unwrap().pid = Some(pid);
        runs(7);
        let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
        rt.state.connect(Box::new(fake.clone()));
        rt.state.settle();
        pass(&mut rt, 0.1);
        let from = fake.sent_to("t1").len();
        fake.wait(true);
        type_text(&mut rt, "ls\r");
        runs(after);
        fake.drop_connection();
        pass(&mut rt, 0.2);
        assert_eq!(typed(&fake, from), expected);
        type_text(&mut rt, "id");
        pass(&mut rt, 0.1);
        assert_eq!(typed(&fake, from), format!("{expected}id"));
    }
}

#[test]
fn a_button_let_go_while_the_connection_isnt_answering_is_let_go_in_the_program() {
    const PRESS: &str = "\x1b[<0;";
    let (mut rt, fake) = runtime();
    fake.output("t1", b"\x1b[?1002h\x1b[?1006h");
    pass(&mut rt, 0.1);
    let (x, y) = rt.find("pane-pn-1").expect("the pane");

    for reconnects in [false, true] {
        let from = fake.sent_to("t1").len();
        rt.pointer_down(x, y);
        pass(&mut rt, 0.1);
        assert!(typed(&fake, from).starts_with(PRESS));
        let from = fake.sent_to("t1").len();
        fake.wait(true);
        pass(&mut rt, 0.1);
        rt.pointer_move(x + 40.0, y);
        rt.pointer_up(x + 40.0, y);
        type_text(&mut rt, "q");
        pass(&mut rt, 0.1);
        assert_eq!(typed(&fake, from), "");
        if reconnects {
            fake.drop_connection();
        } else {
            fake.wait(false);
        }
        pass(&mut rt, 0.2);
        let sent = typed(&fake, from);
        assert!(sent.starts_with(PRESS) && sent.ends_with("mq"), "{sent:?}");
        assert_eq!(sent.matches(PRESS).count(), 1, "{sent:?}");
    }

    fake.output("t1", b"\x1b[?1002h\x1b[?1006h");
    pass(&mut rt, 0.1);
    let from = fake.sent_to("t1").len();
    fake.wait(true);
    pass(&mut rt, 0.1);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    pass(&mut rt, 0.1);
    fake.wait(false);
    pass(&mut rt, 0.2);
    assert_eq!(typed(&fake, from), "", "a whole click isn't kept");
}

#[derive(Default)]
pub struct Wire {
    dials: AtomicUsize,
    dead: AtomicUsize,
    pub stalled: AtomicBool,
    pub bytes_per_second: AtomicUsize,
}

pub struct Proxy {
    path: std::path::PathBuf,
    pub wire: Arc<Wire>,
    children: Arc<Mutex<Vec<std::process::Child>>>,
}

impl Proxy {
    pub fn new(core: &IsolatedCore) -> Proxy {
        Proxy::delayed(core, Duration::ZERO)
    }

    pub fn delayed(core: &IsolatedCore, each_way: Duration) -> Proxy {
        let Transport::Hc(hc) = core.transport() else {
            unreachable!("the isolated core goes through hc")
        };
        let path = core.folder().join("wire.sock");
        let listener = UnixListener::bind(&path).expect("the proxy listens");
        let wire = Arc::new(Wire::default());
        let children = Arc::new(Mutex::new(Vec::new()));
        let (shared, kept) = (wire.clone(), children.clone());
        std::thread::spawn(move || {
            while let Ok((near, _)) = listener.accept() {
                let dial = shared.dials.fetch_add(1, Ordering::SeqCst) + 1;
                let mut command = hc.command(["connect"]);
                command
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());
                let mut child = herdr_client::process::spawn(&mut command).expect("hc connect");
                let closing = near.try_clone().unwrap();
                let (up, down) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
                kept.lock().unwrap().push(child);
                let answers = near.try_clone().unwrap();
                carry(near, late(up, each_way), dial, shared.clone(), || {});
                let wire = shared.clone();
                carry(
                    down,
                    late(answers, each_way),
                    dial,
                    shared.clone(),
                    move || {
                        if dial > wire.dead.load(Ordering::SeqCst) {
                            let _ = closing.shutdown(std::net::Shutdown::Both);
                        }
                    },
                );
            }
        });
        Proxy {
            path,
            wire,
            children,
        }
    }

    pub fn transport(&self) -> Transport {
        Transport::Socket(self.path.clone())
    }

    pub fn cut(&self) {
        for child in self.children.lock().unwrap().iter_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.cut();
    }
}

struct Late(std::sync::mpsc::Sender<(Instant, Vec<u8>)>);

fn late(mut to: impl Write + Send + 'static, by: Duration) -> Box<dyn Write + Send> {
    if by.is_zero() {
        return Box::new(to);
    }
    let (tx, rx) = std::sync::mpsc::channel::<(Instant, Vec<u8>)>();
    std::thread::spawn(move || {
        for (sent, bytes) in rx {
            std::thread::sleep((sent + by).saturating_duration_since(Instant::now()));
            if to.write_all(&bytes).and_then(|()| to.flush()).is_err() {
                break;
            }
        }
    });
    Box::new(Late(tx))
}

impl Write for Late {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let sent = self.0.send((Instant::now(), bytes.to_vec()));
        sent.map_err(|_| std::io::ErrorKind::BrokenPipe)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn carry(
    mut from: impl Read + Send + 'static,
    mut to: impl Write + Send + 'static,
    dial: usize,
    wire: Arc<Wire>,
    ended: impl FnOnce() + Send + 'static,
) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 {
                break;
            }
            while wire.stalled.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            if dial > wire.dead.load(Ordering::SeqCst)
                && to.write_all(&buf[..n]).and_then(|()| to.flush()).is_err()
            {
                break;
            }
            let rate = wire.bytes_per_second.load(Ordering::SeqCst);
            if rate > 0 {
                std::thread::sleep(Duration::from_secs_f64(n as f64 / rate as f64));
            }
        }
        ended();
    });
}

fn until(rt: &mut Runtime<State>, what: &str, mut done: impl FnMut(&Runtime<State>) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done(rt) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(16));
        rt.invalidate();
        rt.frame(0.016);
    }
}

fn screen(rt: &Runtime<State>, address: &str) -> String {
    let pane = rt.state.viewers.get(address).and_then(|v| v.pane.as_ref());
    pane.map(|p| p.snapshot.text()).unwrap_or_default()
}

fn typing_through(core: &IsolatedCore, proxy: &Proxy) -> (Runtime<State>, String) {
    let conn = Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect");
    let address = conn
        .call(TerminalRun {
            argv: ["/bin/sh", "-c", "stty -echo; echo ready; exec cat"]
                .map(String::from)
                .into(),
            cwd: Some(core.folder().display().to_string()),
            keep: true,
            ..Default::default()
        })
        .wait()
        .expect("terminal.run")
        .terminal
        .address;
    let read = DocGet {
        name: "herdr-app".into(),
        ..Default::default()
    };
    let version = conn.call(read).wait().expect("doc.get").version;
    conn.call(DocSet {
        name: "herdr-app".into(),
        value: json!({"spaces": [{
            "id": "sp-1", "name": "wire", "folder": core.folder().display().to_string(),
            "tabs": [tab("tb-1", "work", split("tb-1", "row", vec![pane("pn-a", &address)]))],
        }]}),
        version,
        ..Default::default()
    })
    .wait()
    .expect("doc.set");
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(Live::new(proxy.transport())));
    until(&mut rt, "the terminal", |rt| {
        screen(rt, &address).contains("ready") && rt.state.in_use() == Some(&address)
    });
    (rt, address)
}

#[test]
fn a_connection_that_goes_dead_is_replaced_in_seconds_with_the_letters_typed_meanwhile() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let proxy = Proxy::new(&core);
    let (mut rt, address) = typing_through(&core, &proxy);
    proxy.wire.dead.store(1, Ordering::SeqCst);
    let died = Instant::now();
    type_text(&mut rt, "x");
    until(&mut rt, "the silence to be noticed", |rt| rt.state.waiting);
    assert!(died.elapsed() < Duration::from_secs(6));
    type_text(&mut rt, "kept\r");
    until(&mut rt, "it to be replaced", |rt| rt.state.reconnecting());
    until(&mut rt, "the letters to arrive", |rt| {
        screen(rt, &address).contains("kept")
    });
    assert!(
        died.elapsed() < Duration::from_secs(15),
        "took {:?}",
        died.elapsed()
    );
    assert!(!rt.state.reconnecting());
    assert_eq!(screen(&rt, &address).matches("kept").count(), 1);
    assert_eq!(toasts(&rt), [""; 0]);
    assert_eq!(proxy.wire.dials.load(Ordering::SeqCst), 2);
}

#[test]
fn a_connection_that_comes_back_first_is_kept_with_every_letter() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let proxy = Proxy::new(&core);
    let (mut rt, address) = typing_through(&core, &proxy);
    proxy.wire.stalled.store(true, Ordering::SeqCst);
    type_text(&mut rt, "be");
    until(&mut rt, "the silence to be noticed", |rt| rt.state.waiting);
    type_text(&mut rt, "fore\r");
    until(&mut rt, "a second connection", |rt| {
        proxy.wire.dials.load(Ordering::SeqCst) >= 2 && rt.state.reconnecting()
    });
    proxy.wire.stalled.store(false, Ordering::SeqCst);
    until(&mut rt, "every letter", |rt| {
        screen(rt, &address).contains("before")
    });
    until(&mut rt, "typing to go straight out", |rt| {
        !rt.state.waiting && !rt.state.reconnecting()
    });
    assert_eq!(screen(&rt, &address).matches("before").count(), 1);
    assert_eq!(toasts(&rt), [""; 0]);
}

fn type_while_cut_off(rt: &mut Runtime<State>, proxy: &Proxy, text: &str) {
    proxy.wire.dead.store(1, Ordering::SeqCst);
    proxy.wire.stalled.store(true, Ordering::SeqCst);
    type_text(rt, "x");
    until(rt, "the silence to be noticed", |rt| rt.state.waiting);
    type_text(rt, text);
}

#[test]
fn letters_typed_for_a_kept_program_killed_meanwhile_never_run_in_its_new_shell() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let proxy = Proxy::new(&core);
    let (mut rt, address) = typing_through(&core, &proxy);
    let ran = core.folder().join("ran");
    type_while_cut_off(&mut rt, &proxy, &format!("touch {}\r", ran.display()));

    let conn = Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect");
    let program = || {
        let get = TerminalGet {
            terminal: address.clone(),
            ..Default::default()
        };
        conn.call(get).wait().expect("terminal.get").pid
    };
    let before = program().expect("a program");
    let killed = std::process::Command::new("kill")
        .args(["-9", &before.to_string()])
        .status()
        .expect("kill");
    assert!(killed.success());
    until(&mut rt, "the core to start a shell there", |_| {
        program().is_some_and(|pid| pid != before)
    });
    proxy.wire.stalled.store(false, Ordering::SeqCst);
    until(&mut rt, "the new shell", |rt| {
        proxy.wire.dials.load(Ordering::SeqCst) >= 2
            && !rt.state.waiting
            && rt.state.in_use() == Some(&address)
    });
    let seen = core.folder().join("seen");
    type_text(&mut rt, &format!("touch {}\r", seen.display()));
    until(&mut rt, "the shell to run what's typed now", |_| {
        seen.exists()
    });
    assert!(!ran.exists(), "the new shell ran the old program's letters");
}

#[test]
fn letters_typed_through_a_planned_core_restart_reach_the_same_program() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let proxy = Proxy::new(&core);
    let (mut rt, address) = typing_through(&core, &proxy);
    type_while_cut_off(&mut rt, &proxy, "kept\r");
    core.restart();
    proxy.wire.stalled.store(false, Ordering::SeqCst);
    until(&mut rt, "the letters to arrive", |rt| {
        screen(rt, &address).contains("kept")
    });
    assert_eq!(screen(&rt, &address).matches("kept").count(), 1);
}
