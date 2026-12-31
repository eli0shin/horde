use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{chart, machines_core, open_pictures};
use herdr_frontend::link::{Fake, Out};
use herdr_frontend::{SIZE, State, app};
use herdr_shared::labels::OWNER;
use rune::{Cursor, ElementInfo, Env, Key, KeyEvent, MagnifyEvent, Mods, Runtime, WheelEvent};

const HERE: &str = "t1";
const THERE: &str = "devbox/t2";

const MARGIN: f32 = 24.0;

const CMD: Mods = Mods {
    shift: false,
    cmd: true,
    alt: false,
    ctrl: false,
    logo: true,
};

type Rect = [f32; 4];

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
}

fn settle(rt: &mut Runtime<State>) {
    rt.state.settle();
    frames(rt, 2);
}

fn runtime() -> (Runtime<State>, Fake) {
    let fake = machines_core();
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.window_sized(SIZE.0, SIZE.1);
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(fake.clone()));
    settle(&mut rt);
    for address in [HERE, THERE] {
        let mut t = fake.core().terminals[address].clone();
        let window = rt.state.model.window_id().to_owned();
        t.labels.insert(OWNER.into(), window);
        fake.update(t);
    }
    settle(&mut rt);
    (rt, fake)
}

fn three() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("/tmp/wide.png", chart(2000, 500, [122, 162, 247])),
        ("/tmp/tall.png", chart(300, 1800, [158, 206, 106])),
        ("/tmp/small.png", chart(120, 80, [247, 118, 142])),
    ]
}

fn opened(address: &str, at: usize) -> (Runtime<State>, Fake) {
    let (mut rt, fake) = runtime();
    open_pictures(&fake, address, "n1", at, &three());
    settle(&mut rt);
    (rt, fake)
}

fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn image(rt: &Runtime<State>) -> Rect {
    element(rt, "picture-image").expect("a picture").rect
}

fn note(rt: &Runtime<State>) -> Option<String> {
    element(rt, "picture-note").and_then(|e| e.text)
}

fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

fn plain(rt: &mut Runtime<State>, key: Key) {
    press(rt, key, Mods::default());
}

fn cmd(rt: &mut Runtime<State>, c: char) {
    press(rt, Key::Command(c), CMD);
}

fn drag(rt: &mut Runtime<State>, from: (f32, f32), by: (f32, f32)) {
    rt.pointer_down(from.0, from.1);
    rt.frame(1.0 / 60.0);
    for part in 1..=4 {
        let part = part as f32 / 4.0;
        rt.pointer_move(from.0 + by.0 * part, from.1 + by.1 * part);
        rt.frame(1.0 / 60.0);
    }
    rt.pointer_up(from.0 + by.0, from.1 + by.1);
    settle(rt);
}

fn near(a: Rect, b: Rect) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.6)
}

fn fitted(rt: &Runtime<State>, w: f32, h: f32) -> Rect {
    let (vw, vh) = (SIZE.0, SIZE.1);
    let zoom = rt.state.zoom();
    let room = (vw - 2.0 * MARGIN * zoom, vh - 2.0 * MARGIN * zoom);
    let scale = (room.0 / w).min(room.1 / h).min(zoom);
    let (w, h) = (w * scale, h * scale);
    [(vw - w) / 2.0, (vh - h) / 2.0, w, h]
}

fn center(r: Rect) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// The picture's own point under `at`, as a share of its size.
fn under(r: Rect, at: (f32, f32)) -> (f32, f32) {
    ((at.0 - r[0]) / r[2], (at.1 - r[1]) / r[3])
}

fn same_point(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.005 && (a.1 - b.1).abs() < 0.005
}

#[test]
fn a_picture_opens_fitted_and_the_arrows_show_the_others() {
    let (mut rt, _) = opened(HERE, 0);
    let wide = fitted(&rt, 2000.0, 500.0);
    assert!(near(image(&rt), wide), "{:?} is not {wide:?}", image(&rt));

    plain(&mut rt, Key::Right);
    assert!(near(image(&rt), fitted(&rt, 300.0, 1800.0)));
    plain(&mut rt, Key::Right);
    let small = fitted(&rt, 120.0, 80.0);
    assert!(near(image(&rt), small), "a small one isn't blown up");
    plain(&mut rt, Key::Right);
    assert!(near(image(&rt), small), "it was the last one");
    plain(&mut rt, Key::Left);
    plain(&mut rt, Key::Left);
    assert!(near(image(&rt), wide));
}

#[test]
fn a_session_on_another_machine_opens_its_picture_here() {
    let (rt, _) = opened(THERE, 1);
    assert!(near(image(&rt), fitted(&rt, 300.0, 1800.0)));
}

#[test]
fn the_keys_that_zoom_the_window_zoom_the_picture_instead() {
    let (mut rt, _) = opened(HERE, 0);
    let window = rt.state.zoom();
    let fit = image(&rt);
    cmd(&mut rt, '=');
    let larger = image(&rt);
    assert!((larger[2] / fit[2] - std::f32::consts::SQRT_2).abs() < 0.01);
    assert!(same_point(
        under(larger, center(fit)),
        under(fit, center(fit))
    ));
    cmd(&mut rt, '=');
    cmd(&mut rt, '-');
    assert!(near(image(&rt), larger));
    cmd(&mut rt, '0');
    assert!(near(image(&rt), fit));
    cmd(&mut rt, '-');
    assert!(near(image(&rt), fit), "it never gets smaller than the fit");
    assert_eq!(rt.state.zoom(), window);

    plain(&mut rt, Key::Text("q".into()));
    cmd(&mut rt, '=');
    assert!(rt.state.zoom() > window, "the window's again");
}

#[test]
fn zoomed_in_and_back_out_a_picture_fits_a_window_of_another_size() {
    let out = |rt: &mut Runtime<State>, by_scroll: bool| match by_scroll {
        false => cmd(rt, '-'),
        true => {
            let at = center(image(rt));
            rt.wheel_event(WheelEvent::new(0.0, -300.0).at(at.0, at.1).mods(CMD));
            settle(rt);
        }
    };
    for by_scroll in [false, true] {
        let (mut rt, _) = opened(HERE, 0);
        cmd(&mut rt, '=');
        out(&mut rt, by_scroll);
        out(&mut rt, by_scroll);
        let size = (SIZE.0 * 0.6, SIZE.1 * 0.6);
        rt.set_viewport(size, 2.0);
        rt.state.window_sized(size.0, size.1);
        settle(&mut rt);
        let shown = image(&rt);
        cmd(&mut rt, '0');
        assert!(near(shown, image(&rt)), "by scroll: {by_scroll}");
    }
}

#[test]
fn a_pinch_and_cmd_scroll_zoom_about_the_pointer() {
    let (mut rt, _) = opened(HERE, 0);
    let fit = image(&rt);
    let at = (fit[0] + fit[2] * 0.3, fit[1] + fit[3] * 0.6);
    rt.pointer_move(at.0, at.1);
    let before = under(fit, at);

    if cfg!(target_os = "macos") {
        rt.magnify_event(MagnifyEvent::new(1.0).at(at.0, at.1));
        settle(&mut rt);
        let pinched = image(&rt);
        assert!((pinched[2] / fit[2] - 2.0).abs() < 0.01);
        assert!((under(pinched, at).0 - before.0).abs() < 0.005);
        cmd(&mut rt, '0');
    }

    for mods in [
        CMD,
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    ] {
        rt.wheel_event(WheelEvent::new(0.0, 30.0).at(at.0, at.1).mods(mods));
        settle(&mut rt);
        let zoomed = image(&rt);
        assert!(zoomed[2] > fit[2] * 1.1, "{mods:?}");
        assert!((under(zoomed, at).0 - before.0).abs() < 0.005);
        rt.wheel_event(WheelEvent::new(0.0, -30.0).at(at.0, at.1).mods(mods));
        settle(&mut rt);
        assert!(near(image(&rt), fit), "{mods:?}");
    }
}

#[test]
fn a_zoomed_picture_moves_by_dragging_and_scrolling_and_stays_in_the_window() {
    let (mut rt, _) = opened(HERE, 0);
    let fit = image(&rt);
    drag(&mut rt, center(fit), (80.0, 0.0));
    assert!(near(image(&rt), fit), "all of it shows already");

    for _ in 0..4 {
        cmd(&mut rt, '=');
    }
    let from = image(&rt);
    let at = center(fit);
    drag(&mut rt, at, (-60.0, -20.0));
    let dragged = image(&rt);
    assert!((dragged[0] - (from[0] - 60.0)).abs() < 0.6);

    rt.wheel_event(WheelEvent::new(45.0, 0.0).at(at.0, at.1));
    settle(&mut rt);
    let scrolled = image(&rt);
    assert!((scrolled[0] - (dragged[0] + 45.0)).abs() < 0.6);

    drag(&mut rt, at, (9000.0, 0.0));
    let edge = image(&rt)[0];
    assert!((0.0..=40.0).contains(&edge), "its left edge shows: {edge}");

    plain(&mut rt, Key::Right);
    plain(&mut rt, Key::Left);
    assert!(near(image(&rt), fit), "another picture starts fitted");
}

#[test]
fn the_pointer_shows_what_a_drag_does() {
    let (mut rt, _) = opened(HERE, 0);
    let at = center(image(&rt));
    rt.pointer_move(at.0, at.1);
    frames(&mut rt, 2);
    assert_eq!(rt.cursor(), Cursor::Default);
    for _ in 0..4 {
        cmd(&mut rt, '=');
    }
    assert_eq!(rt.cursor(), Cursor::Grab);
    rt.pointer_down(at.0, at.1);
    rt.pointer_move(at.0 + 30.0, at.1);
    frames(&mut rt, 2);
    assert_eq!(rt.cursor(), Cursor::Grabbing);
    rt.pointer_up(at.0 + 30.0, at.1);
    frames(&mut rt, 2);
    assert_eq!(rt.cursor(), Cursor::Grab);
}

fn press_outside(rt: &mut Runtime<State>) {
    rt.pointer_down(8.0, SIZE.1 - 8.0);
    rt.pointer_up(8.0, SIZE.1 - 8.0);
    settle(rt);
}

#[test]
fn it_closes_and_the_terminal_has_the_keyboard_again() {
    let q = |rt: &mut Runtime<State>| plain(rt, Key::Text("q".into()));
    let escape = |rt: &mut Runtime<State>| plain(rt, Key::Escape);
    let zoomed_escape = |rt: &mut Runtime<State>| {
        cmd(rt, '=');
        plain(rt, Key::Escape);
    };
    let outside = |rt: &mut Runtime<State>| {
        press_outside(rt);
        assert!(
            element(rt, "picture").is_some(),
            "the double-click that opened it leaves it open"
        );
        frames(rt, 40);
        press_outside(rt);
    };
    type Close<'a> = &'a dyn Fn(&mut Runtime<State>);
    for (how, close) in [
        ("q", &q as Close),
        ("escape", &escape),
        ("escape while zoomed", &zoomed_escape),
        ("a press outside it", &outside),
    ] {
        let (mut rt, fake) = opened(HERE, 0);
        let on = center(image(&rt));
        rt.pointer_down(on.0, on.1);
        rt.pointer_up(on.0, on.1);
        settle(&mut rt);
        assert!(
            element(&rt, "picture").is_some(),
            "a click on it closes nothing"
        );
        let sent = |fake: &Fake| {
            let input = |o: &Out| matches!(o, Out::Input(_));
            fake.sent_to(HERE).iter().filter(|o| input(o)).count()
        };
        let before = sent(&fake);
        close(&mut rt);
        assert!(element(&rt, "picture").is_none(), "{how}");
        assert_eq!(sent(&fake), before, "{how} reaches no terminal");
        plain(&mut rt, Key::Text("x".into()));
        assert_eq!(sent(&fake), before + 1, "{how}");
    }
}

#[test]
fn a_slow_picture_says_so_and_a_broken_one_says_why() {
    let (mut rt, fake) = runtime();
    fake.core().hold_files = true;
    open_pictures(&fake, HERE, "n1", 0, &three());
    settle(&mut rt);
    assert!(element(&rt, "picture").is_some());
    assert_eq!(note(&rt), None, "nothing flashes by");
    frames(&mut rt, 40);
    let loading = Some("Loading the picture…");
    assert_eq!(note(&rt).as_deref(), loading);
    cmd(&mut rt, '=');
    fake.release_next_file();
    settle(&mut rt);
    let read = rt.state.model.pictures().unwrap().shown().to_owned();
    assert_eq!(read, "/tmp/wide.png", "the list is in");
    assert_eq!(note(&rt).as_deref(), loading, "it stays");
    fake.release_files();
    settle(&mut rt);
    assert!(near(image(&rt), fitted(&rt, 2000.0, 500.0)));

    let broken = [("/tmp/broken.png", b"not a picture".to_vec())];
    open_pictures(&fake, HERE, "n2", 0, &broken);
    settle(&mut rt);
    let said = note(&rt).expect("why");
    assert!(said.starts_with("Can't open the picture: "), "{said}");

    let gone = [("/tmp/gone.png", Vec::new())];
    open_pictures(&fake, HERE, "n3", 0, &gone);
    fake.core().files.remove(&(None, "/tmp/gone.png".into()));
    settle(&mut rt);
    assert_eq!(
        note(&rt).as_deref(),
        Some("Can't open the picture: No such file or directory")
    );
}
