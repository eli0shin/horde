use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::support::IsolatedCore;
use herdr_client::{ConnectOptions, Connection};
use herdr_frontend::link::{Link, Live, News};
use herdr_proto::methods::{TerminalGet, TerminalRun};

const WAIT: Duration = Duration::from_secs(30);

fn connect(core: &IsolatedCore) -> Connection {
    Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect")
}

fn kept_shell(conn: &Connection, core: &IsolatedCore) -> String {
    conn.call(TerminalRun {
        argv: vec!["/bin/sh".into()],
        cwd: Some(core.folder().display().to_string()),
        keep: true,
        ..Default::default()
    })
    .wait()
    .expect("terminal.run")
    .terminal
    .address
}

fn record(conn: &Connection, address: &str) -> herdr_proto::Terminal {
    conn.call(TerminalGet {
        terminal: address.into(),
        ..Default::default()
    })
    .wait()
    .expect("terminal.get")
}

fn pid(conn: &Connection, address: &str) -> u32 {
    record(conn, address).pid.expect("a live terminal's pid")
}

fn horde_connects(live: &mut Live) {
    live.start(Arc::new(|| {}));
    let deadline = Instant::now() + WAIT;
    let mut news = Vec::new();
    while !news.iter().any(|n| matches!(n, News::Connected(_))) {
        assert!(Instant::now() < deadline, "timed out connecting");
        std::thread::sleep(Duration::from_millis(20));
        live.poll(&mut news);
    }
}

#[cfg(target_os = "macos")]
fn parent(pid: u32) -> u32 {
    let out = std::process::Command::new("/bin/ps")
        .args(["-o", "ppid=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("a parent pid")
}

#[cfg(target_os = "macos")]
#[test]
fn a_kept_terminal_from_an_earlier_login_reopens_under_the_current_holder_and_this_logins_stay() {
    use crate::support::eventually;
    use herdr_proto::methods::ServerStatus;

    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let before = connect(&core);
    let stranded = kept_shell(&before, &core);
    let here = kept_shell(&before, &core);
    let stranded_pid = pid(&before, &stranded);
    let here_pid = pid(&before, &here);
    drop(before);
    core.restart();

    let mut live = Live::new(core.transport()).with_earlier_login(move |pid| pid == stranded_pid);
    horde_connects(&mut live);

    let conn = connect(&core);
    let reopened = eventually(WAIT, "the earlier login's terminal to reopen", || {
        let t = record(&conn, &stranded);
        (t.is_live() && t.pid.is_some_and(|p| p != stranded_pid)).then_some(t)
    });
    let holder = conn
        .call(ServerStatus::default())
        .wait()
        .expect("server.status")
        .holder
        .expect("a current holder");
    assert_eq!(parent(reopened.pid.unwrap()), holder.pid);
    let kept = record(&conn, &here);
    assert!(kept.is_live());
    assert_eq!(kept.pid, Some(here_pid));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn off_macos_no_terminal_is_ended_for_coming_from_an_earlier_login() {
    let Some(core) = IsolatedCore::new() else {
        return;
    };
    let conn = connect(&core);
    let shell = kept_shell(&conn, &core);
    let shell_pid = pid(&conn, &shell);

    let mut live = Live::new(core.transport()).with_earlier_login(|_| true);
    horde_connects(&mut live);
    std::thread::sleep(Duration::from_secs(1));

    let after = record(&conn, &shell);
    assert!(after.is_live());
    assert_eq!(after.pid, Some(shell_pid));
}
