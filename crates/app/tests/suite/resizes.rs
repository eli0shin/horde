use std::time::Duration;

use crate::on_screen::{OTHER, PHONE, Rig, idle, resizes, show, text_of, type_text, until};
use crate::recovery::Proxy;
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::demo_core;
use herdr_frontend::link::{Fake, Out};
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile};
use herdr_frontend::state::HOLDS_FOR;
use herdr_frontend::{State, app};
use herdr_shared::labels::OWNER;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

const FRAME: f64 = 1.0 / 60.0;

const HOLD_FRAMES: usize = (HOLDS_FOR / FRAME) as usize + 2;

const CELLULAR: Duration = Duration::from_millis(230);

const WIFI: Duration = Duration::from_millis(12);

const CLOSED: (f32, f32) = (466.0, 678.0);

const OPEN: (f32, f32) = (951.0, 669.0);

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(FRAME);
    }
}

fn phone(round_trip: Duration) -> (Runtime<State>, Fake) {
    let fake = demo_core();
    fake.core().round_trip = Some(round_trip);
    let mut rt = app().headless_runtime(PHONE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.set_mobile(Mobile::new(
        Device::Phone,
        Machines::default(),
        AppKey::default(),
    ));
    rt.state.window_sized(PHONE.0, PHONE.1);
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    rt.update(|s, tx| s.mobile_sidebar(false, tx));
    frames(&mut rt, 60);
    (rt, fake)
}

fn sent_sizes(fake: &Fake, address: &str, from: usize) -> Vec<(u16, u16)> {
    let sent = fake.sent_to(address);
    let sizes = sent[from..].iter().filter_map(|out| match out {
        Out::Resize { cols, rows } => Some((*cols, *rows)),
        _ => None,
    });
    sizes.collect()
}

fn grid(rt: &Runtime<State>, address: &str) -> (u16, u16) {
    let (_, rect, _) = rt
        .state
        .shown_panes()
        .into_iter()
        .find(|(_, _, a)| a.as_deref() == Some(address))
        .expect("a pane on screen");
    let grid = rt.state.grid_for(rect);
    (grid.columns, grid.rows)
}

fn sized(rt: &mut Runtime<State>, (w, h): (f32, f32), keyboard: f32) {
    rt.set_viewport((w, h), 2.0);
    rt.set_keyboard_inset(keyboard);
    rt.state.window_sized(w, h);
}

type Step = ((f32, f32), f32);

const TURNING: [Step; 4] = [
    ((PHONE.1, PHONE.0), 336.0),
    ((PHONE.1, PHONE.0), 0.0),
    ((PHONE.1, PHONE.0), 200.0),
    ((PHONE.1, PHONE.0), 220.0),
];

const UNFOLDING: [Step; 5] = [
    (CLOSED, 0.0),
    ((600.0, 676.0), 0.0),
    ((760.0, 673.0), 0.0),
    ((880.0, 671.0), 0.0),
    (OPEN, 0.0),
];

const KEYBOARD_UP: [Step; 3] = [(PHONE, 216.0), (PHONE, 291.0), (PHONE, 336.0)];

fn play(rt: &mut Runtime<State>, steps: &[Step]) {
    for &(size, keyboard) in steps {
        sized(rt, size, keyboard);
        frames(rt, 3);
    }
}

#[test]
fn turning_and_unfolding_on_a_slow_connection_send_only_the_size_they_end_at() {
    for (what, steps) in [("turning", &TURNING[..]), ("unfolding", &UNFOLDING)] {
        let (mut rt, fake) = phone(CELLULAR);
        let from = fake.sent_to("t1").len();
        play(&mut rt, steps);
        assert_eq!(sent_sizes(&fake, "t1", from), [], "{what}: still changing");
        frames(&mut rt, HOLD_FRAMES);
        let end = grid(&rt, "t1");
        assert_eq!(sent_sizes(&fake, "t1", from), [end], "{what}");
        frames(&mut rt, 60);
        assert_eq!(sent_sizes(&fake, "t1", from), [end], "{what}: and no more");
    }
}

#[test]
fn the_keyboards_size_is_sent_at_once_and_of_more_after_it_only_the_last() {
    let (mut rt, fake) = phone(CELLULAR);
    let from = fake.sent_to("t1").len();
    sized(&mut rt, PHONE, 216.0);
    frames(&mut rt, 2);
    let first = grid(&rt, "t1");
    assert_eq!(sent_sizes(&fake, "t1", from), [first]);
    play(&mut rt, &KEYBOARD_UP);
    assert_eq!(sent_sizes(&fake, "t1", from), [first], "still changing");
    frames(&mut rt, HOLD_FRAMES);
    let up = grid(&rt, "t1");
    assert_eq!(sent_sizes(&fake, "t1", from), [first, up]);
    frames(&mut rt, 60);
    sized(&mut rt, PHONE, 0.0);
    frames(&mut rt, 2);
    let down = grid(&rt, "t1");
    assert_eq!(sent_sizes(&fake, "t1", from), [first, up, down]);
}

#[test]
fn a_size_soon_after_coming_back_holds() {
    let (mut rt, fake) = phone(CELLULAR);
    rt.state.pause();
    rt.state.resume();
    frames(&mut rt, 2);
    let back = grid(&rt, "t1");
    let from = fake.sent_to("t1").len();
    play(&mut rt, &KEYBOARD_UP);
    assert_eq!(sent_sizes(&fake, "t1", from), [], "still changing");
    frames(&mut rt, HOLD_FRAMES);
    assert_ne!(grid(&rt, "t1"), back);
    assert_eq!(sent_sizes(&fake, "t1", from), [grid(&rt, "t1")]);
}

#[test]
fn on_a_fast_connection_a_size_is_sent_at_once() {
    let (mut rt, fake) = phone(WIFI);
    let from = fake.sent_to("t1").len();
    sized(&mut rt, PHONE, 216.0);
    frames(&mut rt, 2);
    let first = grid(&rt, "t1");
    assert_eq!(sent_sizes(&fake, "t1", from), [first]);
    play(&mut rt, &KEYBOARD_UP);
    frames(&mut rt, 3);
    let sizes = sent_sizes(&fake, "t1", from);
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    assert_eq!(sizes.last(), Some(&grid(&rt, "t1")));
}

#[test]
fn turning_back_before_the_size_was_sent_sends_nothing() {
    let (mut rt, fake) = phone(CELLULAR);
    let from = fake.sent_to("t1").len();
    play(&mut rt, &[((PHONE.1, PHONE.0), 0.0), (PHONE, 0.0)]);
    frames(&mut rt, 60);
    assert_eq!(sent_sizes(&fake, "t1", from), []);
}

#[test]
fn letters_typed_while_a_size_holds_go_out_at_once() {
    let (mut rt, fake) = phone(CELLULAR);
    let from = fake.sent_to("t1").len();
    sized(&mut rt, (PHONE.1, PHONE.0), 0.0);
    frames(&mut rt, 2);
    rt.key(KeyEvent {
        key: Key::Text("x".into()),
        mods: Mods::default(),
    });
    frames(&mut rt, 1);
    rt.state.settle();
    let sent = fake.sent_to("t1")[from..].to_vec();
    assert_eq!(sent, [Out::Input(b"x".to_vec())]);
    frames(&mut rt, HOLD_FRAMES);
    assert_eq!(sent_sizes(&fake, "t1", from), [grid(&rt, "t1")]);
}

#[test]
fn coming_back_attaches_at_the_phones_size_and_never_shows_another() {
    let (mut rt, mut fake) = phone(CELLULAR);
    show(&mut rt, "tb-logs");
    show(&mut rt, "tb-work");
    frames(&mut rt, 60);
    let here = grid(&rt, "t1");
    for reconnects in [false, true] {
        rt.state.pause();
        if reconnects {
            rt.state.disconnect("in the background");
            fake = demo_core();
            for address in ["t1", "t4"] {
                let mut core = fake.core();
                let t = core.terminals.get_mut(address).unwrap();
                (t.cols, t.rows) = OTHER;
            }
            rt.state.connect(Box::new(fake.clone()));
        } else {
            for address in ["t1", "t4"] {
                fake.resize_elsewhere(address, OTHER.0, OTHER.1);
            }
        }
        let from = fake.sent_to("t1").len();
        let attaches = fake.core().attaches.len();
        rt.state.resume();
        for _ in 0..60 {
            frames(&mut rt, 1);
            let shown = &rt.state.viewers["t1"].pane.as_ref().unwrap().snapshot;
            assert_eq!((shown.cols, shown.rows), here, "reconnects: {reconnects}");
        }
        let asked: Vec<_> = fake.core().attaches[attaches..]
            .iter()
            .filter(|a| a.terminal == "t1")
            .map(|a| (a.cols, a.rows, a.resumed))
            .collect();
        assert_eq!(asked, [(here.0, here.1, false)]);
        assert!(sent_sizes(&fake, "t1", from).iter().all(|s| *s == here));
        let core = fake.core();
        let hidden = &core.terminals["t4"];
        assert_eq!((hidden.cols, hidden.rows), OTHER, "it isn't on screen");
    }
}

#[test]
fn only_opening_horde_takes_a_size_before_it_is_in_front() {
    for opened in [false, true] {
        let (mut rt, fake) = phone(CELLULAR);
        let here = grid(&rt, "t1");
        rt.update(|s, tx| State::on_focus(s, false, tx));
        if opened {
            rt.state.pause();
        }
        fake.resize_elsewhere("t1", OTHER.0, OTHER.1);
        frames(&mut rt, 3);
        let attaches = fake.core().attaches.len();
        if opened {
            rt.state.resume();
            rt.update(|s, tx| State::on_focus(s, false, tx));
        } else {
            fake.drop_connection();
        }
        frames(&mut rt, 10);
        let size = |fake: &Fake| {
            let core = fake.core();
            assert!(core.attaches[attaches..].iter().any(|a| a.terminal == "t1"));
            (core.terminals["t1"].cols, core.terminals["t1"].rows)
        };
        assert_eq!(size(&fake), if opened { here } else { OTHER });
        rt.update(|s, tx| State::on_focus(s, true, tx));
        frames(&mut rt, 3);
        assert_eq!(size(&fake), here, "in front, opened: {opened}");
    }
}

#[test]
fn letters_for_a_tab_left_before_it_attached_dont_take_its_size() {
    let (mut rt, fake) = phone(CELLULAR);
    show(&mut rt, "tb-logs");
    show(&mut rt, "tb-work");
    rt.state.pause();
    fake.resize_elsewhere("t4", OTHER.0, OTHER.1);
    rt.state.resume();
    frames(&mut rt, 3);
    fake.core().refuse_attaches = Some("no answer".into());
    show(&mut rt, "tb-logs");
    rt.key(KeyEvent {
        key: Key::Text("x".into()),
        mods: Mods::default(),
    });
    frames(&mut rt, 1);
    rt.state.settle();
    show(&mut rt, "tb-work");
    let attaches = fake.core().attaches.len();
    fake.core().refuse_attaches = None;
    frames(&mut rt, 120);
    let core = fake.core();
    let asked: Vec<_> = core.attaches[attaches..]
        .iter()
        .filter(|a| a.terminal == "t4")
        .map(|a| (a.cols, a.rows, a.resumed))
        .collect();
    assert_eq!(asked, [(OTHER.0, OTHER.1, true)]);
}

const REDRAWER: &str = r#"
draw() {
    set -- $(stty size)
    printf '\033[H\033[2Jdrawn at %sx%s.' "$2" "$1"
}
trap draw WINCH
stty -echo
printf '\033[?1049h'
draw
while :; do sleep 1 & wait $!; done
"#;

fn drawn_at((cols, rows): (u16, u16)) -> String {
    format!("drawn at {cols}x{rows}.")
}

#[test]
fn over_a_slow_wire_turning_and_coming_back_each_redraw_the_program_once() {
    let Some(rig) = Rig::new(false) else {
        return;
    };
    let shown = rig.run(REDRAWER);
    let hidden = rig.run(REDRAWER);
    rig.tabs(&[&shown, &hidden]);
    let proxy = Proxy::delayed(&rig.core, CELLULAR / 2);
    let mut rt = rig.phone_through(proxy.transport());
    show(&mut rt, "tb-1");
    until(&mut rt, "the other tab", |rt| {
        text_of(rt, &hidden).contains("drawn at")
    });
    show(&mut rt, "tb-0");
    until(&mut rt, "the program at the phone's size", |rt| {
        text_of(rt, &shown).contains(&drawn_at(grid(rt, &shown)))
    });
    idle(&mut rt);

    let mut events = rig.events();
    play(&mut rt, &TURNING);
    let turned = grid(&rt, &shown);
    until(&mut rt, "the program at the turned phone's size", |rt| {
        text_of(rt, &shown).contains(&drawn_at(turned))
    });
    idle(&mut rt);
    assert_eq!(resizes(&mut events, &shown), [turned]);

    let on_the_mac = [&shown, &hidden].map(|address| {
        let stream = rig.other_device(address);
        stream.resize(OTHER.0, OTHER.1);
        stream
    });
    rt.state.pause();
    until(&mut rt, "the other device to have both", |_| {
        rig.size(&shown) == OTHER && rig.size(&hidden) == OTHER
    });
    idle(&mut rt);
    resizes(&mut events, &shown);
    rt.state.resume();
    until(&mut rt, "the program at the phone's size again", |rt| {
        let text = text_of(rt, &shown);
        assert!(!text.contains(&drawn_at(OTHER)), "the other device's size");
        rig.size(&shown) == turned && text.contains(&drawn_at(turned))
    });
    idle(&mut rt);
    assert_eq!(resizes(&mut events, &shown), [turned]);
    assert_eq!(rig.size(&hidden), OTHER, "it isn't on screen");
    drop(on_the_mac);
    drop(rt);
}

const NARROW: (f32, f32) = (504.0, 760.0);

/// Short enough not to wrap in the narrow window, whatever the font.
fn size_text((cols, rows): (u16, u16)) -> String {
    format!("{cols}x{rows}.")
}

fn a_phone_leaves_a_session_an_unused_narrow_window_shows(relayed: bool) {
    let Some(rig) = Rig::new(relayed) else {
        return;
    };
    let session = rig.run(&REDRAWER.replace("drawn at ", ""));
    rig.tabs(&[&session]);
    let mut mac = rig.desktop(NARROW);
    until(&mut mac, "the narrow window to size it", |rt| {
        rt.state.in_use() == Some(session.as_str()) && rig.size(&session) == grid(rt, &session)
    });
    let narrow = grid(&mac, &session);

    let mut phone = rig.phone();
    show(&mut phone, &rig.id("tb-0"));
    until(&mut phone, "the program at the phone's size", |rt| {
        text_of(rt, &session).contains(&size_text(grid(rt, &session)))
    });
    let here = grid(&phone, &session);
    assert!(narrow.0 < here.0, "{narrow:?} isn't narrower than {here:?}");
    until(&mut mac, "the narrow window to follow", |rt| {
        text_of(rt, &session).contains(&size_text(here))
            && rt.state.model.owned_by_another(&session)
    });
    idle(&mut mac);

    let mut events = rig.events();
    for reconnects in [false, true] {
        phone.state.pause();
        if reconnects {
            phone.state.disconnect("in the background");
        }
        idle(&mut mac);
        assert_eq!(rig.size(&session), here, "left, reconnects: {reconnects}");
        if reconnects {
            let live = herdr_frontend::link::Live::new(rig.core.transport());
            phone.state.connect(Box::new(live));
        }
        phone.state.resume();
        until(&mut phone, "the phone to have it again", |rt| {
            let text = text_of(rt, &session);
            assert!(!text.contains(&size_text(narrow)), "{text}");
            rt.state.in_use() == Some(session.as_str())
        });
        idle(&mut phone);
        idle(&mut mac);
        assert_eq!(text_of(&phone, &session).trim(), size_text(here));
    }
    assert_eq!(resizes(&mut events, &session), [], "it never changed size");

    phone.state.pause();
    idle(&mut mac);
    type_text(&mut mac, "x");
    until(&mut mac, "the window he types in to take it", |rt| {
        rig.size(&session) == narrow && text_of(rt, &session).contains(&size_text(narrow))
    });
    drop((mac, phone));
}

#[test]
fn a_session_keeps_the_phones_size_when_the_phone_leaves() {
    a_phone_leaves_a_session_an_unused_narrow_window_shows(false);
}

#[test]
fn a_session_on_another_machine_keeps_the_phones_size_when_the_phone_leaves() {
    a_phone_leaves_a_session_an_unused_narrow_window_shows(true);
}

#[test]
fn a_window_gives_up_its_size_once_to_another_horde_and_typing_takes_it_back() {
    let fake = demo_core();
    let mut rt = app().headless_runtime(herdr_frontend::SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 10);
    let mine = grid(&rt, "t1");
    let gave_up = |from: usize| {
        let sent = fake.sent_to("t1");
        let gave_up = sent[from..].iter().filter(|out| **out == Out::GiveUpSize);
        gave_up.count()
    };

    let from = fake.sent_to("t1").len();
    fake.resize_elsewhere("t1", OTHER.0, OTHER.1);
    frames(&mut rt, 3);
    assert_eq!(gave_up(from), 0, "no other Horde has it");

    let mut t = fake.core().terminals["t1"].clone();
    t.labels.insert(OWNER.to_owned(), "iphone-1".to_owned());
    fake.update(t);
    frames(&mut rt, 3);
    fake.resize_elsewhere("t1", OTHER.0, OTHER.1 - 5);
    frames(&mut rt, 3);
    assert_eq!(gave_up(from), 1);
    assert_eq!(sent_sizes(&fake, "t1", from), [], "and takes nothing");

    let from = fake.sent_to("t1").len();
    type_text(&mut rt, "ab");
    frames(&mut rt, 3);
    let sent = fake.sent_to("t1")[from..].to_vec();
    let (cols, rows) = mine;
    let typed = |letter: &str| Out::Input(letter.into());
    assert_eq!(sent, [Out::Resize { cols, rows }, typed("a"), typed("b")]);
}
