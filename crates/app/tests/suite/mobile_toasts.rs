use herdr_frontend::link::Upload;
use herdr_frontend::{State, fixtures};
use model::{Action, Level, Mode, Popup, Toast};
use rune::{Runtime, TouchPhase};

use crate::mobile_input::{
    PAD, every_screen, finger, frames, runtime_on, sidebar_shown, tap, touch_now,
};

const PHONE: (f32, f32) = (402.0, 874.0);

fn toast(rt: &mut Runtime<State>, title: &str) -> u64 {
    let toast = Toast::new(Level::Error, title, "work / 1");
    let toast = toast.on_click(Action::Open(Popup::SpacePicker));
    rt.update(|s, _| s.toast(toast));
    frames(rt, 2);
    rt.state.toasts.shown.last().unwrap().id
}

fn titles(rt: &Runtime<State>) -> Vec<&str> {
    let shown = &rt.state.toasts.shown;
    shown.iter().map(|t| t.toast.title.as_str()).collect()
}

fn place(rt: &Runtime<State>, id: u64) -> [f32; 4] {
    let card = rt.presented(&format!("toast-{id}"));
    card.expect("the toast is on screen").0
}

fn middle(rt: &Runtime<State>, id: u64) -> (f32, f32) {
    let [x, y, w, h] = place(rt, id);
    (x + w / 2.0, y + h / 2.0)
}

fn line(dx: f32, dy: f32) -> Vec<(f32, f32)> {
    (1..=6)
        .map(|i| (dx * i as f32 / 6.0, dy * i as f32 / 6.0))
        .collect()
}

fn only_the_toast_moved(rt: &Runtime<State>, what: &str) {
    assert!(!matches!(rt.state.model.mode(), Mode::Popup(_)), "{what}");
    assert!(!sidebar_shown(rt), "{what}: the sidebar");
    let mobile = rt.state.mobile().unwrap();
    assert!(!mobile.moved && mobile.coast.is_none(), "{what}: a scroll");
    assert!(!mobile.keyboard, "{what}: a tap on the terminal");
}

#[test]
fn a_toast_follows_the_finger_and_a_swipe_any_way_dismisses_it() {
    every_screen("toast-swipe", fixtures::demo_core, |rt, what| {
        let zoom = rt.zoom();
        for by in [(90.0, 0.0), (-90.0, 0.0), (0.0, -50.0), (20.0, 60.0)] {
            let what = format!("{what}: {by:?}");
            let id = toast(rt, "t");
            let (from, at) = (place(rt, id), middle(rt, id));
            touch_now(rt, 1, TouchPhase::Started, at.0, at.1);
            frames(rt, 1);
            for (dx, dy) in line(by.0, by.1) {
                let (dx, dy) = (dx / zoom, dy / zoom);
                touch_now(rt, 1, TouchPhase::Moved, at.0 + dx, at.1 + dy);
                frames(rt, 1);
                let now = place(rt, id);
                assert!(
                    (now[0] - from[0] - dx).abs() < 0.6 && (now[1] - from[1] - dy).abs() < 0.6,
                    "{what}: {from:?} by {dx}, {dy} is {now:?}"
                );
            }
            let (x, y) = (at.0 + by.0 / zoom, at.1 + by.1 / zoom);
            touch_now(rt, 1, TouchPhase::Ended, x, y);
            frames(rt, 1);
            assert!(titles(rt).is_empty(), "{what}");
            only_the_toast_moved(rt, &what);
        }
    });
}

#[test]
fn a_swipe_that_stops_short_comes_back_or_is_cancelled_puts_the_toast_back() {
    every_screen("toast-short", fixtures::demo_core, |rt, what| {
        let id = toast(rt, "t");
        let (from, at) = (place(rt, id), middle(rt, id));
        let mut back = line(150.0, 0.0);
        back.push((10.0, 0.0));
        for by in [line(30.0, 0.0), line(-30.0, 0.0), line(0.0, 30.0), back] {
            finger(rt, at, &by);
            assert_eq!(place(rt, id), from, "{what}: {by:?}");
            only_the_toast_moved(rt, what);
        }
        touch_now(rt, 1, TouchPhase::Started, at.0, at.1);
        touch_now(rt, 1, TouchPhase::Moved, at.0 + 200.0, at.1);
        frames(rt, 1);
        assert_ne!(place(rt, id), from, "{what}");
        touch_now(rt, 1, TouchPhase::Cancelled, at.0 + 200.0, at.1);
        frames(rt, 1);
        assert_eq!(place(rt, id), from, "{what}: cancelled");
        only_the_toast_moved(rt, what);

        tap(rt, &format!("toast-{id}"));
        assert!(titles(rt).is_empty(), "{what}: a tap");
        assert!(
            matches!(rt.state.model.mode(), Mode::Popup(p) if p.popup() == Some(Popup::SpacePicker)),
            "{what}: a tap does what the toast is for"
        );
    });
}

#[test]
fn a_swipe_takes_only_the_toast_it_is_on() {
    let (mut rt, _, _) = runtime_on("toast-among", PHONE, fixtures::demo_core());
    for title in ["a", "b", "c"] {
        toast(&mut rt, title);
    }
    let id = rt.state.toasts.shown[1].id;
    let at = middle(&rt, id);
    finger(&mut rt, at, &line(100.0, 0.0));
    assert_eq!(titles(&rt), ["a", "c"]);
}

#[test]
fn a_toast_whose_time_runs_out_under_the_finger_leaves_the_rest_of_the_swipe_nothing_to_do() {
    let (mut rt, _, _) = runtime_on("toast-expires", PHONE, fixtures::demo_core());
    rt.update(|s, tx| s.mobile_sidebar(false, tx));
    let id = toast(&mut rt, "t");
    let (x, y) = middle(&rt, id);
    touch_now(&mut rt, 1, TouchPhase::Started, x, y);
    touch_now(&mut rt, 1, TouchPhase::Moved, x + 20.0, y);
    frames(&mut rt, 9 * 60);
    assert!(titles(&rt).is_empty());
    touch_now(&mut rt, 1, TouchPhase::Moved, x + 120.0, y);
    frames(&mut rt, 1);
    touch_now(&mut rt, 1, TouchPhase::Ended, x + 120.0, y);
    frames(&mut rt, 2);
    only_the_toast_moved(&rt, "after it went");
}

#[test]
fn a_questions_toast_swiped_away_leaves_the_question_open() {
    for (name, size) in [("toast-asks-phone", PHONE), ("toast-asks-pad", PAD)] {
        let (mut rt, fake, _) = runtime_on(name, size, fixtures::agents_core());
        rt.update(|s, tx| s.mobile_sidebar(true, tx));
        let t12 = fake.core().terminals["t12"].clone();
        fake.update(fixtures::asking(&t12, &[("q1", "Merge #21 now?")]));
        rt.state.settle();
        frames(&mut rt, 3);
        assert_eq!(titles(&rt), ["orchestrate asks you"], "{name}");
        let at = middle(&rt, rt.state.toasts.shown[0].id);
        finger(&mut rt, at, &line(-100.0, 0.0));
        assert!(titles(&rt).is_empty(), "{name}");
        assert!(
            !matches!(rt.state.model.mode(), Mode::Popup(_)),
            "{name}: it doesn't open"
        );
        assert!(sidebar_shown(&rt), "{name}");
        assert!(
            rt.find("waiting-questions").is_some(),
            "{name}: still waiting"
        );
    }
}

#[test]
fn a_swipe_over_the_drawer_leaves_its_list_where_it_was() {
    let (mut rt, _, _) = runtime_on("toast-drawer", (402.0, 520.0), fixtures::agents_core());
    rt.update(|s, tx| s.mobile_sidebar(true, tx));
    frames(&mut rt, 3);
    let id = toast(&mut rt, "t");
    let row = |rt: &Runtime<State>| rt.find("ag-t10");
    let before = row(&rt);
    assert!(before.is_some());
    let at = middle(&rt, id);
    finger(&mut rt, at, &line(0.0, -100.0));
    assert!(titles(&rt).is_empty());
    assert_eq!(row(&rt), before);
    assert!(sidebar_shown(&rt));
}

#[test]
fn a_swipe_that_starts_on_stop_or_copy_presses_neither() {
    let (mut rt, fake, _) = runtime_on("toast-buttons", PHONE, fixtures::demo_core());
    fake.core().hold_puts = true;
    let upload = Upload::Bytes {
        name: "a.mov".into(),
        data: vec![7u8; 3 << 20].into(),
    };
    rt.update(|s, _| s.send("t1", vec![upload]));
    frames(&mut rt, 40);
    let sending = rt.state.toasts.shown[0].id;
    rt.update(|s, _| s.toast(Toast::login("devbox")));
    frames(&mut rt, 2);
    let login = rt.state.toasts.shown[1].id;
    for (id, button) in [(sending, "stop"), (login, "copy")] {
        let from = place(&rt, id);
        let at = rt.find(&format!("toast-{id}-{button}")).unwrap();
        finger(&mut rt, at, &line(20.0, 0.0));
        assert_eq!(place(&rt, id), from, "{button}: short");
        assert!(rt.state.toasts.shown.iter().all(|t| !t.copied), "{button}");
        finger(&mut rt, at, &line(100.0, 0.0));
        assert!(
            rt.state.toasts.shown.iter().all(|t| t.id != id),
            "{button}: gone"
        );
    }
    assert!(
        fake.core().stopped_puts.is_empty(),
        "the file is still going"
    );
    frames(&mut rt, 60);
    assert!(titles(&rt).is_empty(), "it stays away");
}

#[test]
fn a_swipe_over_the_questions_popup_leaves_its_list_where_it_was() {
    let (mut rt, fake, _) = runtime_on("toast-popup", PHONE, fixtures::agents_core());
    let t12 = fake.core().terminals["t12"].clone();
    let asked: Vec<(String, String)> = (1..=9)
        .map(|i| (format!("q{i}"), format!("Merge #{i}?")))
        .collect();
    let asked: Vec<(&str, &str)> = asked.iter().map(|(a, b)| (&**a, &**b)).collect();
    fake.update(fixtures::asking(&t12, &asked));
    rt.state.settle();
    rt.state.toasts.shown.clear();
    rt.update(|s, tx| s.act(Action::Open(Popup::Questions), tx));
    frames(&mut rt, 10);
    let list = rt.presented("question-rows").unwrap().0;
    let from = (list[0] + 40.0, list[1] + list[3] / 2.0);
    finger(&mut rt, from, &line(0.0, -60.0));
    frames(&mut rt, 120);
    let row = |rt: &Runtime<State>| rt.find("qr--o1-q4").expect("the fourth question");
    let before = row(&rt);
    for by in [(60.0, 60.0), (0.0, -60.0), (-150.0, 0.0)] {
        let id = toast(&mut rt, "t");
        let at = middle(&rt, id);
        finger(&mut rt, at, &line(by.0, by.1));
        assert!(titles(&rt).is_empty(), "{by:?}");
        assert_eq!(row(&rt), before, "{by:?}");
    }
    let id = toast(&mut rt, "t");
    let (x, y) = middle(&rt, id);
    touch_now(&mut rt, 1, TouchPhase::Started, x, y);
    touch_now(&mut rt, 1, TouchPhase::Moved, x, y + 20.0);
    frames(&mut rt, 9 * 60);
    assert!(titles(&rt).is_empty(), "its time ran out");
    touch_now(&mut rt, 1, TouchPhase::Moved, x, y + 70.0);
    frames(&mut rt, 1);
    touch_now(&mut rt, 1, TouchPhase::Ended, x, y + 70.0);
    frames(&mut rt, 2);
    assert_eq!(row(&rt), before, "the rest of a swipe whose toast went");
}
