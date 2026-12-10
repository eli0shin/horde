use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::demo_core;
use herdr_frontend::{SIZE, State, app};
use model::Mode;
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime};

fn runtime() -> Runtime<State> {
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(demo_core()));
    rt.state.settle();
    frames(&mut rt, 3);
    rt
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    for _ in 0..n {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
}

const BEFORE_OPEN: usize = 28;
const OPEN: usize = 32;

fn later(rt: &mut Runtime<State>, secs: f64) {
    rt.invalidate();
    rt.frame(secs);
    frames(rt, 1);
}

fn element(rt: &Runtime<State>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn text(rt: &Runtime<State>, key: &str) -> String {
    element(rt, key)
        .and_then(|e| e.text)
        .unwrap_or_else(|| panic!("no text at {key}"))
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn row(rt: &Runtime<State>, key: &str) -> Option<String> {
    (0..80)
        .find(|i| {
            element(rt, &format!("which-key-key-{i}"))
                .and_then(|e| e.text)
                .as_deref()
                == Some(key)
        })
        .map(|i| text(rt, &format!("which-key-label-{i}")))
}

const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};
const CTRL: Mods = Mods { ctrl: true, ..NONE };

fn press(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.state.settle();
    frames(rt, 1);
}

fn hold(rt: &mut Runtime<State>, mods: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(mods));
    rt.state.settle();
    frames(rt, 1);
}

#[test]
fn the_prefix_shows_its_keys_in_the_top_right_after_500_ms_and_backspace_or_esc_close_it() {
    let mut rt = runtime();
    let keyboard = focused(&rt);
    assert!(element(&rt, "which-key").is_none());
    press(&mut rt, Key::Text("g".into()), CTRL);
    assert!(element(&rt, "which-key").is_none(), "not with ctrl-g");
    frames(&mut rt, BEFORE_OPEN);
    assert!(element(&rt, "which-key").is_none(), "not before 500 ms");
    frames(&mut rt, OPEN - BEFORE_OPEN);
    let popup = element(&rt, "which-key").expect("shown at 500 ms");
    assert_eq!(text(&rt, "which-key-title"), "ctrl-g");
    assert_eq!(row(&rt, "t").as_deref(), Some("New tab"));
    assert_eq!(row(&rt, "shift-q").as_deref(), Some("Close tab"));
    assert_eq!(text(&rt, "which-key-footer"), "esc close · backspace back");
    let [x, y, w, _] = popup.rect;
    let (width, _) = SIZE;
    assert!(y < 12.0, "at the top: {y}");
    assert!(
        (width - (x + w)).abs() < 12.0,
        "at the right: {x} + {w} of {width}"
    );
    assert_eq!(focused(&rt), keyboard);
    press(&mut rt, Key::Backspace, NONE);
    assert_eq!(*rt.state.model.mode(), Mode::Normal);
    assert!(element(&rt, "which-key").is_none());
    press(&mut rt, Key::Text("g".into()), CTRL);
    frames(&mut rt, OPEN);
    assert!(element(&rt, "which-key").is_some());
    press(&mut rt, Key::Escape, NONE);
    assert!(element(&rt, "which-key").is_none());
    assert_eq!(focused(&rt), keyboard);
}

#[test]
fn which_key_draws_over_the_toasts_in_the_top_right_and_leaves_them_when_it_closes() {
    use herdr_frontend::over::split_at;
    use model::{Level, Toast};
    let mut rt = runtime();
    rt.track_marks = true;
    rt.update(|s, _| s.toast(Toast::new(Level::Success, "Copied", "hello")));
    frames(&mut rt, 2);
    let toasts = element(&rt, "toasts").expect("the toast").rect;
    press(&mut rt, Key::Text("g".into()), CTRL);
    frames(&mut rt, OPEN);
    let popup = element(&rt, "which-key").expect("shown").rect;
    let overlap = |a: [f32; 4], b: [f32; 4]| {
        a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
    };
    assert!(overlap(toasts, popup), "{toasts:?} under {popup:?}");
    let all = rt.elements();
    let at = |key: &str| all.iter().position(|e| e.key.as_deref() == Some(key));
    assert!(at("toasts") < at("which-key"), "drawn after the toasts");
    assert!(
        split_at(&rt.instances, &rt.marks).is_some(),
        "which-key goes to the layer above"
    );
    press(&mut rt, Key::Escape, NONE);
    assert!(element(&rt, "which-key").is_none());
    assert_eq!(element(&rt, "toasts").map(|e| e.rect), Some(toasts));
}

#[test]
fn ctrl_held_alone_shows_its_keys_after_500_ms_and_letting_go_closes_it() {
    let mut rt = runtime();
    let keyboard = focused(&rt);
    hold(&mut rt, CTRL);
    frames(&mut rt, BEFORE_OPEN - 1);
    assert!(element(&rt, "which-key").is_none(), "not before 500 ms");
    frames(&mut rt, OPEN - BEFORE_OPEN);
    assert!(element(&rt, "which-key").is_some(), "shown at 500 ms");
    assert_eq!(text(&rt, "which-key-title"), "ctrl");
    assert_eq!(row(&rt, "1–9").as_deref(), Some("Go to space"));
    assert_eq!(
        row(&rt, "h j k l").as_deref(),
        Some("Focus the pane (Neovim-aware)")
    );
    assert!(row(&rt, "g").is_some_and(|l| l.ends_with("keymaps")));
    assert!(
        element(&rt, "which-key-footer").is_none(),
        "no footer: letting go closes it"
    );
    assert_eq!(focused(&rt), keyboard);
    hold(&mut rt, NONE);
    assert!(element(&rt, "which-key").is_none());
}

#[test]
fn a_tap_shows_nothing() {
    let mut rt = runtime();
    hold(&mut rt, CTRL);
    frames(&mut rt, BEFORE_OPEN - 1);
    hold(&mut rt, NONE);
    frames(&mut rt, 20);
    assert!(element(&rt, "which-key").is_none());
}

#[test]
fn a_shortcut_finished_within_500_ms_never_shows_it() {
    let mut rt = runtime();
    let sidebar = element(&rt, "sidebar").is_some();
    press(&mut rt, Key::Text("g".into()), CTRL);
    frames(&mut rt, BEFORE_OPEN - 1);
    assert!(element(&rt, "which-key").is_none());
    press(&mut rt, Key::Text("b".into()), NONE);
    assert_eq!(*rt.state.model.mode(), Mode::Normal, "ctrl-g b ran");
    frames(&mut rt, 2);
    assert_ne!(
        element(&rt, "sidebar").is_some(),
        sidebar,
        "the sidebar toggled"
    );
    for _ in 0..30 {
        frames(&mut rt, 1);
        assert!(element(&rt, "which-key").is_none());
    }
}

#[test]
fn the_popup_closes_after_5_s_and_the_prefix_still_runs_its_next_key() {
    let mut rt = runtime();
    let sidebar = element(&rt, "sidebar").is_some();
    press(&mut rt, Key::Text("g".into()), CTRL);
    frames(&mut rt, OPEN);
    assert!(element(&rt, "which-key").is_some());
    later(&mut rt, 4.5);
    assert!(element(&rt, "which-key").is_some(), "open before 5 s");
    later(&mut rt, 0.5);
    assert!(element(&rt, "which-key").is_none(), "closed at 5 s");
    assert!(matches!(rt.state.model.mode(), Mode::Prefix { .. }));
    press(&mut rt, Key::Text("b".into()), NONE);
    assert_eq!(*rt.state.model.mode(), Mode::Normal, "ctrl-g b ran");
    frames(&mut rt, 2);
    assert_ne!(
        element(&rt, "sidebar").is_some(),
        sidebar,
        "the sidebar toggled"
    );
}

#[test]
fn ctrl_held_s_popup_closes_after_5_s() {
    let mut rt = runtime();
    hold(&mut rt, CTRL);
    frames(&mut rt, OPEN);
    assert!(element(&rt, "which-key").is_some());
    later(&mut rt, 5.0);
    assert!(
        element(&rt, "which-key").is_none(),
        "closed while still held"
    );
}

#[test]
fn ctrl_held_600_ms_then_g_shows_the_ctrl_g_popup_in_the_frame_g_lands() {
    let mut rt = runtime();
    hold(&mut rt, CTRL);
    frames(&mut rt, 36);
    assert_eq!(text(&rt, "which-key-title"), "ctrl");
    rt.key(KeyEvent {
        key: Key::Text("g".into()),
        mods: CTRL,
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(
        text(&rt, "which-key-title"),
        "ctrl-g",
        "no hide and no new 500 ms"
    );
    assert_eq!(row(&rt, "t").as_deref(), Some("New tab"));
}

#[test]
fn ctrl_held_100_ms_then_g_shows_the_ctrl_g_popup_500_ms_after_ctrl() {
    let mut rt = runtime();
    hold(&mut rt, CTRL);
    frames(&mut rt, 5);
    press(&mut rt, Key::Text("g".into()), CTRL);
    assert!(element(&rt, "which-key").is_none());
    frames(&mut rt, BEFORE_OPEN - 7);
    assert!(
        element(&rt, "which-key").is_none(),
        "not before 500 ms from ctrl"
    );
    frames(&mut rt, OPEN - BEFORE_OPEN);
    assert_eq!(
        text(&rt, "which-key-title"),
        "ctrl-g",
        "500 ms from ctrl, not from g"
    );
}

#[test]
fn ctrl_held_through_u_d_d_shows_its_popup_once_until_let_go() {
    let mut rt = runtime();
    hold(&mut rt, CTRL);
    frames(&mut rt, 5);
    press(&mut rt, Key::Text("u".into()), CTRL);
    frames(&mut rt, 2 * OPEN);
    assert!(
        element(&rt, "which-key").is_none(),
        "ctrl-u within 500 ms of ctrl"
    );
    hold(&mut rt, NONE);
    hold(&mut rt, CTRL);
    frames(&mut rt, OPEN);
    assert_eq!(text(&rt, "which-key-title"), "ctrl", "a new hold");
    for key in ["u", "d", "d"] {
        press(&mut rt, Key::Text(key.into()), CTRL);
        assert!(element(&rt, "which-key").is_none(), "ctrl-{key} hides it");
        frames(&mut rt, 2 * OPEN);
        assert!(
            element(&rt, "which-key").is_none(),
            "ctrl-{key}: still held, never again"
        );
    }
    hold(&mut rt, NONE);
    hold(&mut rt, CTRL);
    frames(&mut rt, BEFORE_OPEN - 1);
    assert!(element(&rt, "which-key").is_none(), "not before 500 ms");
    frames(&mut rt, OPEN - BEFORE_OPEN);
    assert_eq!(
        text(&rt, "which-key-title"),
        "ctrl",
        "let go and held again"
    );
}

#[test]
fn ctrl_u_then_g_with_ctrl_held_shows_the_ctrl_g_popup_500_ms_after_ctrl() {
    let mut rt = runtime();
    hold(&mut rt, CTRL);
    frames(&mut rt, 3);
    press(&mut rt, Key::Text("u".into()), CTRL);
    press(&mut rt, Key::Text("g".into()), CTRL);
    frames(&mut rt, BEFORE_OPEN - 6);
    assert!(
        element(&rt, "which-key").is_none(),
        "not before 500 ms from ctrl"
    );
    frames(&mut rt, OPEN - BEFORE_OPEN);
    assert_eq!(text(&rt, "which-key-title"), "ctrl-g");
    press(&mut rt, Key::Escape, NONE);
    frames(&mut rt, 2 * OPEN);
    assert!(
        element(&rt, "which-key").is_none(),
        "ctrl's stays cancelled"
    );
}
