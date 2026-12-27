use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{self, agents_core};
use herdr_frontend::link::Fake;
use herdr_frontend::{SIZE, State, app};
use herdr_proto::StatusState;
use model::Level;
use rune::{ElementInfo, Env, Runtime};
use serde_json::json;

fn runtime() -> (Runtime<State>, Fake) {
    let fake = agents_core();
    let mut rt = app().headless_runtime(SIZE, Env::new(true, 2.0));
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 3);
    (rt, fake)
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

fn report(rt: &mut Runtime<State>, fake: &Fake, address: &str, state: StatusState, turn: u64) {
    let mut t = fake.core().terminals[address].clone();
    t.status.as_mut().expect("an agent").state = state;
    t.turn = turn;
    fake.update(t);
    rt.state.settle();
    frames(rt, 2);
}

fn shown(rt: &Runtime<State>) -> Vec<(String, String, Level)> {
    rt.state
        .toasts
        .shown
        .iter()
        .map(|t| (t.toast.title.clone(), t.toast.body.clone(), t.toast.level))
        .collect()
}

fn seen_label(fake: &Fake, address: &str) -> Option<String> {
    fake.core().terminals[address]
        .labels
        .get("herdr.seen")
        .cloned()
}

#[test]
fn an_agent_elsewhere_alerts_with_a_toast_that_goes_to_it() {
    let (mut rt, fake) = runtime();
    let looking_at = rt.state.model.focused_terminal().map(str::to_owned);
    assert_eq!(looking_at.as_deref(), Some("t1"));
    report(&mut rt, &fake, "t12", StatusState::Blocked, 0);
    report(&mut rt, &fake, "t10", StatusState::Idle, 1);
    assert_eq!(
        shown(&rt),
        [
            (
                "Pi needs you".into(),
                "dotfiles / orchestrate".into(),
                Level::Error
            ),
            (
                "Claude Code finished".into(),
                "herdr-frontend / 2".into(),
                Level::Info
            ),
        ]
    );
    report(&mut rt, &fake, "t20", StatusState::Blocked, 0);
    assert_eq!(shown(&rt).len(), 2);

    let [old, new] = [0, 1].map(|i| {
        let id = rt.state.toasts.shown[i].id;
        element(&rt, &format!("toast-{id}")).expect("a card")
    });
    let tabs = element(&rt, "tabs").expect("the tab bar").rect;
    assert!(tabs[3] > 0.0, "{tabs:?}");
    assert_eq!(
        new.rect[1],
        tabs[1] + tabs[3] + 16.0,
        "the newest on top, 16 below the tab bar"
    );
    assert_eq!(old.rect[1], new.rect[1] + new.rect[3] + 8.0);
    for card in [&old, &new] {
        assert_eq!(card.rect[0] + card.rect[2], SIZE.0 - 16.0, "{card:?}");
    }

    let id = rt.state.toasts.shown[0].id;
    let (x, y) = rt.find(&format!("toast-{id}")).expect("on screen");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.state.settle();
    frames(&mut rt, 2);
    assert_eq!(rt.state.model.focused_terminal(), Some("t12"));
    assert_eq!(
        shown(&rt),
        [(
            "Claude Code finished".into(),
            "herdr-frontend / 2".into(),
            Level::Info
        )]
    );
    assert_eq!(
        seen_label(&fake, "t12").as_deref(),
        Some("0"),
        "looked at, for every client"
    );

    assert_eq!(
        rt.state.model.attention().displayed("t10"),
        Some(herdr_shared::Displayed::Done)
    );
    let id = rt.state.toasts.shown[0].id;
    let (x, y) = rt.find(&format!("toast-{id}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.state.settle();
    frames(&mut rt, 2);
    assert!(rt.state.toasts.shown.is_empty());
    assert_eq!(seen_label(&fake, "t10").as_deref(), Some("1"));
    assert_eq!(
        rt.state.model.attention().displayed("t10"),
        Some(herdr_shared::Displayed::Idle)
    );
}

#[test]
fn an_agent_on_screen_alerts_without_a_toast() {
    let (mut rt, fake) = runtime();
    rt.state.step(0.0, model::Action::FocusAgent("t12".into()));
    rt.state.settle();
    report(&mut rt, &fake, "t12", StatusState::Blocked, 0);
    assert_eq!(shown(&rt), []);
}

#[test]
fn notes_about_agents_on_hidden_machines_close_at_once() {
    let (mut rt, fake) = runtime();
    rt.state
        .share(model::agents::HIDDEN_MACHINES_KEY, json!([""]));
    report(&mut rt, &fake, "t12", StatusState::Blocked, 0);
    assert_eq!(shown(&rt), [], "this computer is hidden");
}

#[test]
fn finished_toasts_turn_off_and_on_while_the_window_runs_and_the_rest_still_show() {
    let (mut rt, fake) = runtime();
    let set = |rt: &mut Runtime<State>, on: bool| {
        rt.state.with_settings(Settings {
            finished_notifications: on,
            ..Settings::fixture()
        });
    };
    let titles = |rt: &Runtime<State>| -> Vec<String> {
        shown(rt).into_iter().map(|(title, ..)| title).collect()
    };
    let displayed = |rt: &Runtime<State>| rt.state.model.attention().displayed("t10");

    set(&mut rt, false);
    report(&mut rt, &fake, "t10", StatusState::Idle, 1);
    assert!(shown(&rt).is_empty(), "{:?}", shown(&rt));
    assert_eq!(displayed(&rt), Some(herdr_shared::Displayed::Done));

    report(&mut rt, &fake, "t12", StatusState::Blocked, 0);
    assert_eq!(titles(&rt), ["Pi needs you"]);
    let t12 = fake.core().terminals["t12"].clone();
    fake.update(fixtures::asking(&t12, &[("q1", "Merge #21 now?")]));
    rt.state.settle();
    frames(&mut rt, 2);
    assert_eq!(titles(&rt), ["Pi needs you", "orchestrate asks you"]);

    set(&mut rt, true);
    assert_eq!(titles(&rt).len(), 2, "nothing late");
    report(&mut rt, &fake, "t10", StatusState::Working, 1);
    report(&mut rt, &fake, "t10", StatusState::Idle, 2);
    assert_eq!(titles(&rt)[2..], ["Claude Code finished"]);
}
