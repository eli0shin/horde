use crate::support;

use herdr_proto::ErrorKind;
use herdr_shared::labels::{OPEN_PICTURE, OWNER};
use model::pictures::PIECE;
use model::{Event, Mode, Model, PopupState, Request, TerminalUpdate};
use support::*;

const LIST: &str = "/tmp/pi pictures/list.json";

fn pictures(core: &mut Core, machine: Option<&str>, at: usize, all: &[(&str, Vec<u8>)]) {
    let paths: Vec<&str> = all.iter().map(|(path, _)| *path).collect();
    let list = serde_json::json!({"pictures": paths, "at": at}).to_string();
    let machine = machine.map(str::to_owned);
    core.files
        .insert((machine.clone(), LIST.into()), list.into_bytes());
    for (path, bytes) in all {
        core.files
            .insert((machine.clone(), (*path).into()), bytes.clone());
    }
}

fn three() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("/tmp/a.png", b"first".to_vec()),
        ("/tmp/b.png", b"second".to_vec()),
        ("/tmp/c.png", b"third".to_vec()),
    ]
}

fn one_pane() -> Core {
    Core::new(
        doc(vec![space("sp1", vec![tab("tb1", vec![pane("p1", "t1")])])]),
        vec![shell("t1", "/home/me/code/one")],
    )
}

fn owner(core: &mut Core, id: &str, address: &str) -> Model {
    let mut m = connected(core);
    m.set_window_id(id);
    core.label_elsewhere(address, OWNER, "mac-1");
    let event = Event::Terminals(TerminalUpdate {
        terminals: vec![core.terminals[address].clone()],
        ..Default::default()
    });
    drive(&mut m, core, event);
    m
}

fn ask(m: &mut Model, core: &mut Core, address: &str, nonce: &str) {
    let asked = core.label_elsewhere(address, OPEN_PICTURE, &format!("{nonce} {LIST}"));
    drive(m, core, asked);
}

fn showing(m: &Model) -> bool {
    matches!(m.mode(), Mode::Popup(PopupState::Picture))
}

fn picture(m: &Model) -> Result<String, String> {
    let shown = m.pictures().expect("open").picture().expect("read");
    shown
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .map_err(str::to_owned)
}

fn read(core: &Core) -> Vec<(String, Option<String>)> {
    core.calls
        .iter()
        .filter_map(|c| match c {
            Request::Exec(e) if e.argv[0] == "dd" => {
                Some((e.argv[1]["if=".len()..].to_owned(), e.on.clone()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_clicked_picture_opens_and_the_arrows_go_to_the_others() {
    let mut core = one_pane();
    pictures(&mut core, None, 1, &three());
    let mut m = owner(&mut core, "mac-1", "t1");

    ask(&mut m, &mut core, "t1", "n1");
    assert!(showing(&m));
    assert_eq!(picture(&m), Ok("second".into()));

    for (keys, bytes) in [
        ("right", "third"),
        ("right", "third"),
        ("left", "second"),
        ("left", "first"),
        ("left", "first"),
        ("l", "second"),
    ] {
        key(&mut m, &mut core, keys, true);
        assert_eq!(picture(&m), Ok(bytes.into()), "{keys}");
    }
}

#[test]
fn q_and_escape_close_it_and_the_terminal_has_the_keyboard_again() {
    for close in ["q", "escape", "cmd-w"] {
        let mut core = one_pane();
        pictures(&mut core, None, 0, &three());
        let mut m = owner(&mut core, "mac-1", "t1");
        ask(&mut m, &mut core, "t1", "n1");
        assert!(showing(&m));
        key(&mut m, &mut core, close, true);
        assert_eq!(m.mode(), &Mode::Normal, "{close}");
        assert_eq!(m.pictures(), None, "{close}");
        assert!(m.world().is_live("t1"));
    }
}

#[test]
fn only_the_owner_opens_it_and_only_when_the_label_changes() {
    let mut core = one_pane();
    pictures(&mut core, None, 0, &three());
    let mut mac = owner(&mut core, "mac-1", "t1");
    let mut other = owner(&mut core, "linux-2", "t1");

    let asked = core.label_elsewhere("t1", OPEN_PICTURE, &format!("n1 {LIST}"));
    drive(&mut other, &mut core, asked.clone());
    assert!(!showing(&other));
    drive(&mut mac, &mut core, asked);
    assert!(showing(&mac));

    key(&mut mac, &mut core, "q", true);
    let news = core.label_elsewhere("t1", "x", "1");
    drive(&mut mac, &mut core, news);
    assert!(!showing(&mac), "the label is as it was");
    ask(&mut mac, &mut core, "t1", "n2");
    assert!(showing(&mac), "the same picture again");

    let mut late = owner(&mut core, "mac-1", "t1");
    assert!(!showing(&late), "it was there already");
    let snapshot = core.snapshot();
    drive(&mut late, &mut core, snapshot);
    assert!(!showing(&late));
}

#[test]
fn a_session_on_another_machine_has_its_files_read_there() {
    let mut core = one_pane();
    core.terminals.insert(
        "devbox/t9".into(),
        shell("devbox/t9", "/home/me/code/elsewhere"),
    );
    pictures(&mut core, Some("devbox"), 0, &three()[..1]);
    let mut m = owner(&mut core, "mac-1", "devbox/t9");
    ask(&mut m, &mut core, "devbox/t9", "n1");
    assert_eq!(picture(&m), Ok("first".into()));
    let devbox = Some("devbox".to_owned());
    assert_eq!(
        read(&core),
        [
            (LIST.to_owned(), devbox.clone()),
            ("/tmp/a.png".to_owned(), devbox)
        ]
    );
}

#[test]
fn a_big_picture_comes_in_pieces_and_whole() {
    for size in [PIECE - 1, PIECE, 3 * PIECE + 7] {
        let mut core = one_pane();
        let big: Vec<u8> = (0..size).map(|i| (i / 7) as u8).collect();
        pictures(&mut core, None, 0, &[("/tmp/big.png", big.clone())]);
        let mut m = owner(&mut core, "mac-1", "t1");
        ask(&mut m, &mut core, "t1", "n1");
        let shown = m.pictures().and_then(|p| p.picture()).unwrap().unwrap();
        assert!(shown[..] == big[..], "{size}");
        assert_eq!(read(&core).len(), 1 + size / PIECE + 1, "{size}");
    }
}

#[test]
fn only_the_pictures_next_to_it_are_read_and_held() {
    let mut core = one_pane();
    let all: Vec<(&str, Vec<u8>)> = ["/a", "/b", "/c", "/d", "/e"]
        .into_iter()
        .map(|p| (p, p.as_bytes().to_vec()))
        .collect();
    pictures(&mut core, None, 1, &all);
    let mut m = owner(&mut core, "mac-1", "t1");
    ask(&mut m, &mut core, "t1", "n1");
    let paths = |core: &Core| -> Vec<String> { read(core).into_iter().map(|r| r.0).collect() };
    assert_eq!(paths(&core), [LIST, "/b", "/c", "/a"]);
    key(&mut m, &mut core, "right", true);
    assert_eq!(paths(&core), [LIST, "/b", "/c", "/a", "/d"]);
    let held: Vec<&str> = m.pictures().unwrap().loaded().map(|(p, _)| p).collect();
    assert_eq!(held, ["/b", "/c", "/d"]);
}

#[test]
fn a_picture_that_cannot_be_read_says_why_and_is_tried_again() {
    let mut core = one_pane();
    pictures(&mut core, None, 0, &three());
    let gone = (None, "/tmp/b.png".to_owned());
    core.files.remove(&gone);
    let mut m = owner(&mut core, "mac-1", "t1");
    ask(&mut m, &mut core, "t1", "n1");
    core.files.insert(gone.clone(), b"back".to_vec());
    key(&mut m, &mut core, "right", true);
    assert_eq!(picture(&m), Ok("back".into()));

    core.files.clear();
    ask(&mut m, &mut core, "t1", "n2");
    assert_eq!(picture(&m), Err("No such file or directory".into()));
    core.files
        .insert((None, LIST.into()), b"{\"pictures\": [], \"at\": 0}".into());
    ask(&mut m, &mut core, "t1", "n3");
    assert_eq!(picture(&m), Err("the list of pictures is empty".into()));
}

#[test]
fn an_answer_for_a_closed_picture_does_nothing() {
    let mut core = one_pane();
    pictures(&mut core, None, 0, &three());
    let mut m = owner(&mut core, "mac-1", "t1");
    core.exec_held = true;
    ask(&mut m, &mut core, "t1", "n1");
    assert_eq!(m.pictures().unwrap().picture(), None, "still reading");
    key(&mut m, &mut core, "q", true);
    core.exec_held = false;
    ask(&mut m, &mut core, "t1", "n2");
    assert_eq!(picture(&m), Ok("first".into()));
}

#[test]
fn a_new_connection_reads_what_the_old_one_did_not_answer() {
    let mut core = one_pane();
    pictures(&mut core, None, 0, &three());
    let mut m = owner(&mut core, "mac-1", "t1");
    core.exec_held = true;
    ask(&mut m, &mut core, "t1", "n1");
    drive(&mut m, &mut core, Event::Lost);
    core.exec_held = false;
    drive(&mut m, &mut core, Event::Connected);
    let snapshot = core.snapshot();
    drive(&mut m, &mut core, snapshot);
    assert_eq!(picture(&m), Ok("first".into()));

    core.exec = Err(error(ErrorKind::Unavailable, "not connected"));
    let files = std::mem::take(&mut core.files);
    core.exec_by = files
        .keys()
        .map(|(_, path)| (piece_of(path), core.exec.clone()))
        .collect();
    ask(&mut m, &mut core, "t1", "n2");
    assert_eq!(picture(&m), Err("not connected".into()));
    core.files = files;
    core.exec_by.clear();
    drive(&mut m, &mut core, Event::Connected);
    assert_eq!(picture(&m), Ok("first".into()), "tried again");
}

fn piece_of(path: &str) -> Vec<String> {
    let bs = format!("bs={PIECE}");
    ["dd", &format!("if={path}"), &bs, "skip=0", "count=1"]
        .map(str::to_owned)
        .to_vec()
}
