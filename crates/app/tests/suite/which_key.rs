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
fn the_prefix_shows_its_keys_in_the_top_right_at_once_and_backspace_or_esc_close_it() {
    let mut rt = runtime();
    let keyboard = focused(&rt);
    assert!(element(&rt, "which-key").is_none());
    press(&mut rt, Key::Text("g".into()), CTRL);
    let popup = element(&rt, "which-key").expect("shown in the frame ctrl-g lands");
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
fn ctrl_held_alone_shows_its_keys_after_100_ms_and_letting_go_closes_it() {
    let mut rt = runtime();
    let keyboard = focused(&rt);
    hold(&mut rt, CTRL);
    frames(&mut rt, 3);
    assert!(element(&rt, "which-key").is_none(), "not before 100 ms");
    frames(&mut rt, 6);
    assert!(element(&rt, "which-key").is_some(), "shown after 100 ms");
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
    frames(&mut rt, 2);
    hold(&mut rt, NONE);
    frames(&mut rt, 20);
    assert!(element(&rt, "which-key").is_none());
}
