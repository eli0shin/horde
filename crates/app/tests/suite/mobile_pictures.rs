use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{chart, demo_core, open_pictures};
use herdr_frontend::link::{Fake, Out};
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile};
use herdr_frontend::{State, app};
use herdr_shared::labels::OWNER;
use rune::{Env, Key, KeyEvent, Mods, Runtime, TouchPhase};

use TouchPhase::{Ended, Moved, Started};

const PHONE: (f32, f32) = (402.0, 874.0);
const PHONE_SAFE: [f32; 4] = [62.0, 0.0, 34.0, 0.0];
const DUO: (f32, f32) = (466.0, 678.0);
const DUO_OPEN: (f32, f32) = (951.0, 669.0);
const DUO_SAFE: [f32; 4] = [0.0, 84.0, 34.0, 0.0];
const PAD: (f32, f32) = (1133.0, 744.0);
const PAD_SAFE: [f32; 4] = [24.0, 0.0, 20.0, 0.0];

const SCREENS: [((f32, f32), [f32; 4], i32); 5] = [
    (PHONE, PHONE_SAFE, 0),
    (PHONE, PHONE_SAFE, -4),
    (PHONE, PHONE_SAFE, 3),
    (DUO, DUO_SAFE, 0),
    (PAD, PAD_SAFE, 0),
];

type Rect = [f32; 4];
type Point = (f32, f32);

struct Phone {
    rt: Runtime<State>,
    fake: Fake,
    time: f64,
}

impl Phone {
    fn new(size: Point, safe: [f32; 4], zoom: i32) -> Phone {
        let fake = demo_core();
        let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
        rt.state.with_settings(Settings::fixture());
        let device = match size == PAD {
            true => Device::Pad,
            false => Device::Phone,
        };
        rt.state
            .set_mobile(Mobile::new(device, Machines::default(), AppKey::default()));
        rt.set_safe_area(safe);
        rt.state.window_sized(size.0, size.1);
        rt.state.zoom_by(zoom);
        rt.state.connect(Box::new(fake.clone()));
        let mut phone = Phone {
            rt,
            fake,
            time: 0.0,
        };
        phone.settle();
        let mut t = phone.fake.core().terminals["t1"].clone();
        let window = phone.rt.state.model.window_id().to_owned();
        t.labels.insert(OWNER.into(), window);
        phone.fake.update(t);
        phone.rt.update(|s, tx| s.mobile_sidebar(false, tx));
        phone.settle();
        phone
    }

    fn showing(size: Point, safe: [f32; 4], zoom: i32) -> Phone {
        let mut phone = Phone::new(size, safe, zoom);
        phone.open();
        phone
    }

    fn open(&mut self) {
        let pictures = [
            ("/tmp/wide.png", chart(2000, 500, [122, 162, 247])),
            ("/tmp/tall.png", chart(300, 1800, [158, 206, 106])),
            ("/tmp/last.png", chart(1200, 900, [247, 118, 142])),
        ];
        let nonce = format!("n{}", self.time);
        open_pictures(&self.fake, "t1", &nonce, 0, &pictures);
        self.settle();
    }

    fn settle(&mut self) {
        self.rt.state.settle();
        for _ in 0..3 {
            self.rt.invalidate();
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn resize(&mut self, size: Point) {
        self.rt.set_viewport(size, 2.0);
        self.rt.state.window_sized(size.0, size.1);
        self.settle();
    }

    /// Where `key` is on the screen.
    fn on_screen(&self, key: &str) -> Option<Rect> {
        let (rect, _) = self.rt.presented(key)?;
        Some(self.rt.to_window(rect))
    }

    fn picture(&self) -> Rect {
        self.on_screen("picture-image").expect("a picture")
    }

    fn shown(&self) -> &str {
        self.rt.state.model.pictures().expect("open").shown()
    }

    fn touch(&mut self, id: u64, phase: TouchPhase, at: Point) {
        self.time += 1.0 / 60.0;
        self.rt.state.mobile_finger(true);
        let zoom = self.rt.zoom();
        self.rt
            .touch(id, phase, at.0 / zoom, at.1 / zoom, self.time);
        self.rt.frame(1.0 / 60.0);
    }

    fn drag(&mut self, from: Point, by: Point) {
        self.touch(1, Started, from);
        for part in 1..=8 {
            let part = part as f32 / 8.0;
            self.touch(1, Moved, (from.0 + by.0 * part, from.1 + by.1 * part));
        }
        self.touch(1, Ended, (from.0 + by.0, from.1 + by.1));
        self.settle();
    }

    /// Two fingers either side of `from`, `apart` between them, that end up either side of `to`.
    fn pinch(&mut self, from: Point, to: Point, apart: (f32, f32)) {
        let fingers =
            |at: Point, apart: f32| [(at.0 - apart / 2.0, at.1), (at.0 + apart / 2.0, at.1)];
        let [one, two] = fingers(from, apart.0);
        self.touch(1, Started, one);
        self.touch(2, Started, two);
        const STEPS: usize = 20;
        for step in 1..=STEPS {
            let part = step as f32 / STEPS as f32;
            let along = |a: f32, b: f32| a + (b - a) * part;
            let at = (along(from.0, to.0), along(from.1, to.1));
            let [one, two] = fingers(at, along(apart.0, apart.1));
            self.touch(1, Moved, one);
            self.touch(2, Moved, two);
        }
        let [one, two] = fingers(to, apart.1);
        self.touch(1, Ended, one);
        self.touch(2, Ended, two);
        self.settle();
    }

    fn pinch_open(&mut self) {
        let at = center(self.picture());
        self.pinch(at, at, (60.0, 300.0));
    }

    fn keyboard(&self) -> bool {
        let focused = self.rt.presented_focus_key();
        self.rt.state.wants_soft_keyboard(focused)
    }
}

fn center(r: Rect) -> Point {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn near(a: Rect, b: Rect) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.8)
}

/// The picture's own point under `at`, as a share of its size.
fn under(r: Rect, at: Point) -> Point {
    ((at.0 - r[0]) / r[2], (at.1 - r[1]) / r[3])
}

/// All of a picture `w` by `h`, as large as the whole screen lets it be.
fn fitted((vw, vh): Point, zoom: f32, w: f32, h: f32) -> Rect {
    let scale = (vw / w).min(vh / h).min(zoom);
    let (w, h) = (w * scale, h * scale);
    [(vw - w) / 2.0, (vh - h) / 2.0, w, h]
}

#[test]
fn a_picture_opens_fitted_to_the_whole_screen_and_swipes_show_the_others() {
    for (size, safe, zoom) in SCREENS {
        let mut phone = Phone::showing(size, safe, zoom);
        let what = format!("{size:?} at {zoom}");
        let zoom = phone.rt.zoom();
        let fits = |phone: &Phone, w, h| {
            let want = fitted(size, zoom, w, h);
            assert!(
                near(phone.picture(), want),
                "{what}: {:?} is not {want:?}",
                phone.picture()
            );
        };
        fits(&phone, 2000.0, 500.0);
        let edge = (size.0 - 6.0, size.1 / 2.0);
        phone.drag(edge, (-size.0 * 0.8, 10.0));
        fits(&phone, 300.0, 1800.0);
        phone.drag(edge, (-120.0, 0.0));
        fits(&phone, 1200.0, 900.0);
        phone.drag(edge, (-120.0, 0.0));
        assert_eq!(phone.shown(), "/tmp/last.png", "{what}: it was the last");
        phone.drag((30.0, size.1 / 3.0), (120.0, -10.0));
        phone.drag((30.0, size.1 / 3.0), (120.0, 0.0));
        fits(&phone, 2000.0, 500.0);
        phone.drag((30.0, size.1 / 3.0), (120.0, 0.0));
        assert_eq!(phone.shown(), "/tmp/wide.png", "{what}: it was the first");
    }
}

#[test]
fn a_swipe_goes_past_a_picture_that_is_loading_or_broken() {
    let mut phone = Phone::new(PHONE, PHONE_SAFE, 0);
    let pictures = [
        ("/tmp/first.png", chart(2000, 500, [122, 162, 247])),
        ("/tmp/broken.png", b"not a picture".to_vec()),
        ("/tmp/last.png", chart(1200, 900, [247, 118, 142])),
    ];
    let (left, right) = ((-120.0, 0.0), (120.0, 0.0));
    let middle = (PHONE.0 / 2.0, PHONE.1 / 2.0);
    open_pictures(&phone.fake, "t1", "broken", 1, &pictures);
    phone.settle();
    assert!(phone.on_screen("picture-note").is_some(), "it says why");
    phone.drag(middle, left);
    assert_eq!(phone.shown(), "/tmp/last.png");
    phone.drag(middle, right);
    phone.drag(middle, right);
    assert_eq!(phone.shown(), "/tmp/first.png");
    phone.rt.update(|s, tx| s.close_picture(tx));

    phone.fake.core().hold_files = true;
    open_pictures(&phone.fake, "t1", "loading", 0, &pictures);
    phone.settle();
    phone.fake.release_next_file();
    phone.settle();
    assert_eq!(phone.shown(), "/tmp/first.png");
    assert!(phone.on_screen("picture-image").is_none(), "still loading");
    phone.drag(middle, left);
    assert_eq!(phone.shown(), "/tmp/broken.png");
}

#[test]
fn a_tap_a_short_or_upright_drag_and_a_held_finger_leave_the_picture_as_it_is() {
    let mut phone = Phone::showing(PHONE, PHONE_SAFE, 0);
    let before = phone.picture();
    for by in [(0.0, 0.0), (-25.0, 0.0), (-60.0, 200.0), (0.0, 300.0)] {
        for from in [center(before), (300.0, 160.0)] {
            phone.drag(from, by);
            assert_eq!(phone.shown(), "/tmp/wide.png", "{by:?}");
            assert_eq!(phone.picture(), before, "{by:?}");
        }
    }
    for from in [center(before), (300.0, 160.0), (200.0, 20.0)] {
        phone.touch(1, Started, from);
        for _ in 0..60 {
            phone.rt.frame(1.0 / 60.0);
        }
        phone.touch(1, Ended, from);
        phone.settle();
        assert_eq!(phone.picture(), before, "held at {from:?}");
    }
}

#[test]
fn a_pinch_zooms_and_what_is_between_the_fingers_stays_there() {
    for (size, safe, zoom) in SCREENS {
        let mut phone = Phone::showing(size, safe, zoom);
        let what = format!("{size:?} at {zoom}");
        let fit = phone.picture();
        let from = (fit[0] + fit[2] * 0.4, fit[1] + fit[3] * 0.5);
        phone.pinch(from, from, (60.0, 240.0));
        let zoomed = phone.picture();
        let by = zoomed[2] / fit[2];
        // Rune starts a pinch once the fingers are 16 of its points further apart.
        let spread = 240.0 / (60.0 + 16.0 * phone.rt.zoom());
        assert!(
            (by / spread - 1.0).abs() < 0.01,
            "{what}: {by} times, not {spread}"
        );
        assert!(
            (under(zoomed, from).0 - under(fit, from).0).abs() < 0.02,
            "{what}"
        );

        let to = (from.0 - 40.0, from.1);
        phone.pinch(from, to, (200.0, 200.0));
        let moved = phone.picture();
        assert!((moved[2] - zoomed[2]).abs() < zoomed[2] * 0.02, "{what}");
        let slid = moved[0] - zoomed[0];
        assert!(
            (-48.0..=-24.0).contains(&slid),
            "{what}: two fingers move it, {slid}"
        );

        phone.pinch(from, from, (300.0, 20.0));
        assert!(near(phone.picture(), fit), "{what}: no smaller than fitted");

        phone.pinch(from, from, (300.0, 340.0));
        let by = phone.picture()[2] / fit[2];
        let spread = 340.0 / (300.0 + 16.0 * phone.rt.zoom());
        assert!((by / spread - 1.0).abs() < 0.01, "{what}: slowly, {by}");
    }
}

#[test]
fn pinched_in_and_back_out_a_picture_fits_the_next_screen_too() {
    for (from, to) in [
        (PHONE, (PHONE.1, PHONE.0)),
        ((PHONE.1, PHONE.0), PHONE),
        (DUO_OPEN, DUO),
        (DUO, DUO_OPEN),
    ] {
        let mut phone = Phone::showing(from, [0.0; 4], 0);
        phone.pinch_open();
        let at = (from.0 / 2.0, from.1 / 2.0);
        phone.pinch(at, at, (300.0, 20.0));
        phone.resize(to);
        let want = fitted(to, phone.rt.zoom(), 2000.0, 500.0);
        let got = phone.picture();
        assert!(
            near(got, want),
            "{from:?} to {to:?}: {got:?} is not {want:?}"
        );
        phone.drag((to.0 / 2.0, to.1 / 2.0), (-100.0, 0.0));
        assert_eq!(phone.shown(), "/tmp/tall.png", "{from:?} to {to:?}");
    }
}

#[test]
fn zoomed_in_a_drag_moves_the_picture_to_its_edges_and_shows_no_other() {
    for (size, safe, zoom) in SCREENS {
        let mut phone = Phone::showing(size, safe, zoom);
        let what = format!("{size:?} at {zoom}");
        phone.pinch_open();
        let before = phone.picture();
        let from = (size.0 / 2.0, size.1 / 2.0);
        phone.drag(from, (-70.0, 0.0));
        let dragged = phone.picture();
        assert!(
            (dragged[0] - (before[0] - 70.0)).abs() < 0.8,
            "{what}: {}",
            dragged[0] - before[0]
        );

        for _ in 0..12 {
            phone.drag((size.0 - 10.0, from.1), (20.0 - size.0, 0.0));
        }
        let edge = phone.picture();
        let right = edge[0] + edge[2];
        assert!((right - size.0).abs() < 0.8, "{what}: {right}");
        assert_eq!(phone.shown(), "/tmp/wide.png", "{what}");

        phone.pinch(from, from, (300.0, 20.0));
        phone.drag(from, (-100.0, 0.0));
        assert_eq!(phone.shown(), "/tmp/tall.png", "{what}: fitted again");
        phone.drag(from, (100.0, 0.0));
        assert!(near(
            phone.picture(),
            fitted(size, phone.rt.zoom(), 2000.0, 500.0)
        ));
    }
}

#[test]
fn zoomed_in_a_picture_covers_the_whole_screen() {
    for (size, safe, zoom) in SCREENS {
        let mut phone = Phone::showing(size, safe, zoom);
        let middle = (size.0 / 2.0, size.1 / 2.0);
        for _ in 0..3 {
            phone.pinch(middle, middle, (60.0, 300.0));
        }
        let [x, y, w, h] = phone.picture();
        let covers = x <= 0.0 && y <= 0.0 && x + w >= size.0 && y + h >= size.1;
        assert!(covers, "{size:?} at {zoom}: {:?}", phone.picture());
    }
}

#[test]
fn back_and_the_close_button_close_it() {
    let mut phone = Phone::showing(PHONE, PHONE_SAFE, 0);
    phone.pinch_open();
    phone.rt.update(|s, tx| s.mobile_back(tx));
    phone.settle();
    assert!(phone.on_screen("picture").is_none());
    assert!(phone.rt.state.sidebar.shown().is_none(), "and no more");
    phone.open();
    assert!(phone.on_screen("picture").is_some());
    phone.rt.update(|s, tx| s.close_picture(tx));
    phone.settle();
    assert!(phone.on_screen("picture").is_none());
}

#[test]
fn a_hardware_keyboards_keys_are_the_desktops() {
    let mut phone = Phone::new(PAD, PAD_SAFE, 0);
    phone.rt.state.mobile_hardware_keyboard(true);
    phone.open();
    let fit = phone.picture();
    let press = |phone: &mut Phone, key: Key, cmd: bool| {
        let mods = Mods {
            cmd,
            ..Mods::default()
        };
        phone.rt.key(KeyEvent { key, mods });
        phone.settle();
    };
    press(&mut phone, Key::Command('='), true);
    assert!(phone.picture()[2] > fit[2] * 1.3);
    press(&mut phone, Key::Command('0'), true);
    assert!(near(phone.picture(), fit));
    press(&mut phone, Key::Right, false);
    assert_eq!(phone.shown(), "/tmp/tall.png");
    press(&mut phone, Key::Left, false);
    assert_eq!(phone.shown(), "/tmp/wide.png");
    for close in [Key::Text("q".into()), Key::Escape] {
        press(&mut phone, close, false);
        assert!(phone.rt.state.model.pictures().is_none());
        phone.open();
    }
}

#[test]
fn no_gesture_on_a_picture_reaches_the_sidebar_under_it() {
    for (size, safe) in [(PHONE, PHONE_SAFE), (PAD, PAD_SAFE)] {
        for open in [false, true] {
            let mut phone = Phone::new(size, safe, 0);
            phone.rt.update(|s, tx| s.mobile_sidebar(open, tx));
            phone.open();
            let what = format!("{size:?}, sidebar open {open}");
            let as_it_was = |phone: &Phone, did: &str| {
                let shown = phone.rt.state.sidebar.shown().is_some();
                assert_eq!(shown, open, "{what}: {did}");
            };
            let middle = (size.0 / 2.0, size.1 / 2.0);
            for zoomed in [false, true] {
                if zoomed {
                    phone.pinch_open();
                }
                for from in [(4.0, middle.1), middle] {
                    for by in [180.0, -180.0] {
                        phone.drag(from, (by, 0.0));
                        as_it_was(&phone, &format!("{by} from {from:?}, zoomed {zoomed}"));
                    }
                }
                phone.rt.update(|s, tx| s.mobile_swiped_left(100.0, tx));
                as_it_was(&phone, "the host's own swipe to the left");
            }
            phone.rt.update(|s, tx| s.close_picture(tx));
            phone.settle();
            as_it_was(&phone, "closed");
            assert!(phone.on_screen("picture").is_none());
        }
    }
}

/// A program that hears the mouse, with a picture 120 by 80 pixels at its top left.
fn with_a_picture(phone: &mut Phone) {
    use base64::Engine;
    let pixels = base64::engine::general_purpose::STANDARD.encode(vec![90u8; 120 * 80 * 3]);
    let mut said = "\x1bc\x1b[?1000h\x1b[?1006h\x1b[H".to_owned();
    let pieces: Vec<&[u8]> = pixels.as_bytes().chunks(4096).collect();
    for (i, piece) in pieces.iter().enumerate() {
        let keys = if i == 0 {
            "a=T,f=24,s=120,v=80,q=2,"
        } else {
            ""
        };
        let more = usize::from(i + 1 < pieces.len());
        let piece = std::str::from_utf8(piece).unwrap();
        said += &format!("\x1b_G{keys}m={more};{piece}\x1b\\");
    }
    phone.fake.output("t1", said.as_bytes());
    phone.settle();
}

#[test]
fn a_tap_on_a_picture_is_the_programs_and_brings_no_keyboard() {
    let clicks = |phone: &Phone| {
        let click = |o: &Out| matches!(o, Out::Input(bytes) if bytes.starts_with(b"\x1b[<0;"));
        phone.fake.sent_to("t1").iter().filter(|o| click(o)).count()
    };
    let mut phone = Phone::new(PHONE, PHONE_SAFE, 0);
    with_a_picture(&mut phone);
    let pane = phone.on_screen("pane-pn-1").expect("the terminal");
    let on = (pane[0] + 30.0, pane[1] + 20.0);
    let beside = (pane[0] + 200.0, pane[1] + 200.0);

    phone.drag(on, (0.0, 0.0));
    assert!(clicks(&phone) > 0, "the program hears it");
    assert!(!phone.keyboard());
    phone.open();
    phone.rt.update(|s, tx| s.close_picture(tx));
    phone.settle();
    assert!(!phone.keyboard(), "none after it either");

    phone.drag(beside, (0.0, 0.0));
    assert!(phone.keyboard(), "a tap beside it is a tap as any other");
    phone.drag(on, (0.0, 0.0));
    assert!(phone.keyboard());
    phone.open();
    assert!(!phone.keyboard(), "away while a picture shows");
    phone.rt.update(|s, tx| s.close_picture(tx));
    phone.settle();
    assert!(phone.keyboard(), "and back as it was");

    phone.fake.output("t1", b"\x1b[?1000l");
    phone.rt.state.mobile_keyboard(false);
    phone.settle();
    phone.drag(on, (0.0, 0.0));
    assert!(
        phone.keyboard(),
        "a program that hears no taps opens nothing"
    );
}
