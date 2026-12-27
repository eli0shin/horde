use base64::Engine;
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{self, agents_core};
use herdr_frontend::link::Fake;
use herdr_frontend::{SIZE, State, app};
use model::{Mode, Popup, PopupState, Request};
use rune::clipboard::memory;
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, Runtime, WheelEvent};

const CONTEXT: &str =
    "Worker 047 found that **#21** needs a rebase.\n\n- CI is green\n- the release is cut tomorrow";

fn runtime() -> (Runtime<State>, Fake) {
    runtime_at(SIZE)
}

fn runtime_at(size: (f32, f32)) -> (Runtime<State>, Fake) {
    let fake = agents_core();
    fixtures::question_contexts(
        &fake,
        &[
            ("o1", "q1", CONTEXT),
            ("o1", "q2", "The macOS job failed 3 times this week."),
            ("o1", "q3", "A third one."),
        ],
    );
    let mut rt = app().headless_runtime(size, Env::new(true, 2.0));
    rt.state.window_sized(size.0, size.1);
    rt.state.with_settings(Settings::fixture());
    rt.state.connect(Box::new(fake.clone()));
    rt.state.settle();
    frames(&mut rt, 3);
    (rt, fake)
}

fn ask(rt: &mut Runtime<State>, fake: &Fake, questions: &[(&str, &str)]) {
    let t12 = fake.core().terminals["t12"].clone();
    fake.update(fixtures::asking(&t12, questions));
    rt.state.settle();
    frames(rt, 2);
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

fn has(rt: &Runtime<State>, key: &str) -> bool {
    element(rt, key).is_some()
}

fn text_of(rt: &Runtime<State>, key: &str) -> String {
    let e = element(rt, key).unwrap_or_else(|| panic!("no {key}"));
    e.text.or(e.label).unwrap_or_default()
}

fn text_at(rt: &Runtime<State>, path_end: &str) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.path.ends_with(path_end) && !e.exiting)
        .and_then(|e| e.text)
}

fn texts_under(rt: &Runtime<State>, part: &str) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| e.path.contains(part) && !e.exiting)
        .filter_map(|e| e.text)
        .map(|t| t.replace(['\u{2066}', '\u{2069}'], ""))
        .collect()
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn key(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.state.settle();
    frames(rt, 2);
}

fn ctrl(rt: &mut Runtime<State>, c: char) {
    key(
        rt,
        Key::Text(c.to_string()),
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    );
}

fn plain(rt: &mut Runtime<State>, k: Key) {
    key(rt, k, Mods::default());
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        plain(rt, Key::Text(c.to_string()));
    }
}

fn open(rt: &mut Runtime<State>) {
    ctrl(rt, 'g');
    plain(rt, Key::Text("a".into()));
    frames(rt, 2);
}

fn click(rt: &mut Runtime<State>, path: &str) {
    let (x, y) = rt.find(path).unwrap_or_else(|| panic!("no {path}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.state.settle();
    frames(rt, 2);
}

fn showing(rt: &Runtime<State>) -> bool {
    matches!(rt.state.model.mode(), Mode::Popup(PopupState::List(l)) if l.popup == Popup::Questions)
}

fn shown(rt: &Runtime<State>) -> Option<String> {
    rt.state.model.questions().shown().map(|a| a.key.id.clone())
}

fn execs(fake: &Fake) -> Vec<(Vec<String>, Option<String>, Option<String>)> {
    fake.core()
        .calls
        .iter()
        .filter_map(|c| match c {
            Request::Exec(e) if e.argv.first().map(String::as_str) == Some("pi-questions") => {
                let input = e.input.as_ref().map(|b| {
                    let bytes = base64::engine::general_purpose::STANDARD.decode(b).unwrap();
                    String::from_utf8(bytes).unwrap()
                });
                Some((e.argv.clone(), e.on.clone(), input))
            }
            _ => None,
        })
        .collect()
}

fn answers(fake: &Fake) -> Vec<(String, String)> {
    execs(fake)
        .into_iter()
        .filter(|(argv, _, _)| argv[1] == "answer")
        .map(|(argv, _, input)| (argv[3].clone(), input.unwrap_or_default()))
        .collect()
}

fn row(id: &str) -> String {
    format!("qr--o1-{id}")
}

fn key_of(id: &str) -> model::questions::Key {
    model::questions::Key {
        machine: None,
        store: "o1".into(),
        id: id.into(),
    }
}

#[test]
fn ctrl_g_a_opens_the_oldest_question_with_its_context_and_enter_sends_the_answer() {
    let (mut rt, fake) = runtime();
    ask(
        &mut rt,
        &fake,
        &[
            ("q2", "Drop the flaky macOS job?"),
            ("q1", "Merge #21 before the release cut?"),
        ],
    );
    let focused_before = rt.state.model.focused_pane();

    open(&mut rt);
    assert!(showing(&rt));
    let popup = element(&rt, "questions-popup").expect("the questions popup");
    assert_eq!(popup.rect[2], 1056.0, "a fifth wider than 880");
    assert_eq!(text_of(&rt, "questions-title"), "Questions");
    assert_eq!(text_of(&rt, "questions-count"), "2 open · Esc");
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));
    assert_eq!(shown(&rt).as_deref(), Some("q1"), "the oldest");
    assert!(has(&rt, &row("q1")) && has(&rt, &row("q2")));
    assert!(element(&rt, &row("q1")).unwrap().rect[1] < element(&rt, &row("q2")).unwrap().rect[1]);
    assert_eq!(
        text_at(&rt, "qg-t12/name").as_deref(),
        Some("orchestrate"),
        "grouped under the orchestrator"
    );
    assert_eq!(
        execs(&fake),
        [(vec!["pi-questions".into(), "list".into()], None, None)],
        "the context comes from this machine's pi-questions"
    );
    let context = texts_under(&rt, "/context/");
    assert!(
        context
            .iter()
            .any(|t| t == "Worker 047 found that #21 needs a rebase."),
        "{context:?}"
    );
    assert!(context.iter().any(|t| t == "CI is green"), "{context:?}");
    assert_eq!(
        text_at(&rt, &format!("{}/question", row("q1"))).as_deref(),
        Some("Merge #21 before the release cut?"),
        "the question shows in its row"
    );
    assert!(
        !texts_under(&rt, "reader/").contains(&"Merge #21 before the release cut?".to_owned()),
        "and not again under the context"
    );

    plain(&mut rt, Key::Enter);
    assert!(answers(&fake).is_empty(), "an empty answer sends nothing");
    type_text(&mut rt, "yes");
    key(
        &mut rt,
        Key::Enter,
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    type_text(&mut rt, "rebase first");
    assert!(showing(&rt));
    plain(&mut rt, Key::Enter);
    assert_eq!(
        answers(&fake),
        [("q1".into(), "yes\nrebase first".into())],
        "pi-questions answer o1 q1, the answer on stdin"
    );
    assert!(!has(&rt, &row("q1")), "the question leaves the list");
    assert_eq!(shown(&rt).as_deref(), Some("q2"), "the next oldest");
    assert_eq!(text_of(&rt, "questions-count"), "1 open · Esc");
    assert_eq!(rt.state.answer.text, "", "q2 has no draft");

    type_text(&mut rt, "no");
    plain(&mut rt, Key::Enter);
    assert!(!showing(&rt), "none left: it closes");
    assert_eq!(answers(&fake).len(), 2);
    assert_eq!(rt.state.model.focused_pane(), focused_before);
    assert_eq!(
        rt.state.model.peeked(),
        None,
        "never peeks the orchestrator"
    );
}

#[test]
fn drafts_stay_with_their_question_and_esc_keeps_them() {
    let (mut rt, fake) = runtime();
    ask(
        &mut rt,
        &fake,
        &[
            ("q1", "Merge #21?"),
            ("q2", "Drop the job?"),
            ("q3", "Third?"),
        ],
    );
    open(&mut rt);
    type_text(&mut rt, "maybe");
    assert_eq!(
        text_at(&rt, &format!("{}/draft", row("q1"))).as_deref(),
        Some("draft")
    );
    ctrl(&mut rt, 'j');
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    assert_eq!(rt.state.answer.text, "");
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));
    type_text(&mut rt, "keep it");
    ctrl(&mut rt, 'k');
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert_eq!(rt.state.answer.text, "maybe");
    ctrl(&mut rt, 'k');
    assert_eq!(shown(&rt).as_deref(), Some("q3"), "wraps");

    plain(&mut rt, Key::Escape);
    assert!(!showing(&rt));
    assert!(answers(&fake).is_empty());
    open(&mut rt);
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert_eq!(rt.state.answer.text, "maybe");
    ctrl(&mut rt, 'j');
    assert_eq!(rt.state.answer.text, "keep it");
}

#[test]
fn a_question_withdrawn_on_screen_stays_dimmed_with_the_reason_and_the_unsent_draft() {
    let (mut rt, fake) = runtime();
    let board = memory();
    rt.use_clipboard(&board);
    fixtures::exec_answers(
        &fake,
        &["pi-questions", "get", "o1", "q1"],
        0,
        r#"{"id":"q1","state":"withdrawn","reason":"The ticket already settles it."}"#,
    );
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    open(&mut rt);
    type_text(&mut rt, "half an answ");

    ask(&mut rt, &fake, &[("q2", "Drop the job?")]);
    assert!(showing(&rt));
    assert!(
        execs(&fake)
            .iter()
            .any(|(argv, _, _)| argv[1..] == ["get", "o1", "q1"])
    );
    assert_eq!(shown(&rt).as_deref(), Some("q1"), "it stays on screen");
    assert_eq!(
        text_of(&rt, "withdrawn"),
        "Withdrawn: The ticket already settles it."
    );
    assert_eq!(rt.state.answer.text, "half an answ");
    nothing_under_the_answer(&rt);
    assert!(!has(&rt, &row("q1")));
    assert_eq!(
        text_of(&rt, "withdrawn-question"),
        "Merge #21?",
        "its question stays under the context, struck through"
    );
    frames(&mut rt, 10);
    let q = element(&rt, "withdrawn-question").unwrap().rect;
    let y = q[1] + 8.0 + rt.state.face(2.0).cell_pt().1 / 2.0;
    rt.pointer_down(q[0] + 18.0 + 1.0, y);
    frames(&mut rt, 1);
    rt.pointer_move(q[0] + 100.0, y);
    frames(&mut rt, 1);
    rt.pointer_up(q[0] + q[2] - 2.0, y);
    frames(&mut rt, 2);
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("Merge #21?"),
        "and selects and copies"
    );
    assert_eq!(rt.state.answer.text, "half an answ", "the draft stays");
    ctrl(&mut rt, 'g');
    type_text(&mut rt, "[");
    assert!(copying(&rt));
    key(
        &mut rt,
        Key::Text("V".into()),
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    type_text(&mut rt, "y");
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("Merge #21?"),
        "copy mode starts on it and reaches it"
    );
    assert!(!copying(&rt));
    assert_eq!(text_of(&rt, "questions-count"), "1 open · Esc");
    plain(&mut rt, Key::Enter);
    assert!(
        answers(&fake).is_empty(),
        "a withdrawn question takes no answer"
    );

    ctrl(&mut rt, 'j');
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    assert!(!has(&rt, "withdrawn"));
    assert!(
        !has(&rt, "withdrawn-question"),
        "an open question shows only in its row"
    );
    assert_eq!(rt.state.answer.text, "");
}

#[test]
fn a_question_answered_elsewhere_leaves_and_the_popup_closes_when_none_are_left() {
    let (mut rt, fake) = runtime();
    fixtures::exec_answers(
        &fake,
        &["pi-questions", "get", "o1", "q1"],
        0,
        r#"{"id":"q1","state":"answered"}"#,
    );
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    open(&mut rt);
    ask(&mut rt, &fake, &[]);
    assert!(!showing(&rt));
}

#[test]
fn an_answer_pi_questions_refuses_comes_back_with_a_toast() {
    let (mut rt, fake) = runtime();
    fixtures::exec_answers(
        &fake,
        &["pi-questions", "answer", "o1", "q1"],
        1,
        "q1 is not an open question\n",
    );
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    open(&mut rt);
    type_text(&mut rt, "yes");
    plain(&mut rt, Key::Enter);
    let toast = &rt.state.toasts.shown.last().expect("a toast").toast;
    assert_eq!(
        (toast.title.as_str(), toast.body.as_str()),
        ("Your answer wasn't sent", "q1 is not an open question")
    );
    assert!(has(&rt, &row("q1")), "back in the list");
    ctrl(&mut rt, 'k');
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert_eq!(rt.state.answer.text, "yes", "the draft is kept");
}

#[test]
fn the_chip_and_the_toast_open_the_popup_on_their_question() {
    let (mut rt, fake) = runtime();
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    let id = rt
        .state
        .toasts
        .shown
        .iter()
        .find(|t| t.toast.body == "Drop the job?")
        .expect("a toast for q2")
        .id;
    let focused_before = rt.state.model.focused_pane();
    click(&mut rt, &format!("toast-{id}"));
    assert!(showing(&rt));
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    plain(&mut rt, Key::Escape);

    click(&mut rt, "ag-t12/body/line2/questions");
    assert!(showing(&rt));
    assert_eq!(
        shown(&rt).as_deref(),
        Some("q1"),
        "the orchestrator's oldest"
    );
    click(&mut rt, &row("q2"));
    assert_eq!(
        shown(&rt).as_deref(),
        Some("q2"),
        "a press on a row selects it"
    );
    assert_eq!(rt.state.model.focused_pane(), focused_before);
    assert_eq!(rt.state.model.peeked(), None);
}

#[test]
fn an_ordinary_sessions_questions_sit_under_its_name_and_answer_to_its_store() {
    let (mut rt, fake) = runtime();
    fixtures::question_contexts(
        &fake,
        &[
            ("o1", "q1", CONTEXT),
            ("session-s14", "q1", "The fonts PR needs a weight."),
        ],
    );
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    let asked_ms = herdr_frontend::state::wall_ms() - 30 * 60_000;
    fake.update(fixtures::pi(
        "t14",
        herdr_proto::StatusState::Idle,
        "π - font weights - dotfiles",
        serde_json::json!({"questions": [
            {"id": "q1", "question": "Ship 500 or 600?", "asked_ms": asked_ms, "store": "session-s14"},
        ]}),
    ));
    rt.state.settle();
    frames(&mut rt, 2);
    let toast = &rt.state.toasts.shown.last().expect("a toast").toast;
    assert_eq!(
        (toast.title.as_str(), toast.body.as_str()),
        ("fonts asks you", "Ship 500 or 600?")
    );
    assert_eq!(
        text_at(&rt, "ag-t14/body/line2/questions/#0").as_deref(),
        Some("? 1")
    );

    open(&mut rt);
    assert_eq!(text_of(&rt, "questions-count"), "2 open · Esc");
    assert_eq!(text_at(&rt, "qg-t14/name").as_deref(), Some("fonts"));
    assert_eq!(text_at(&rt, "qg-t12/name").as_deref(), Some("orchestrate"));
    assert!(has(&rt, "qr--session-s14-q1") && has(&rt, &row("q1")));
    assert_eq!(text_of(&rt, "question"), "Ship 500 or 600?", "the oldest");
    assert!(
        texts_under(&rt, "/context/")
            .iter()
            .any(|t| t == "The fonts PR needs a weight.")
    );
    type_text(&mut rt, "600");
    plain(&mut rt, Key::Enter);
    let sent: Vec<(Vec<String>, Option<String>)> = execs(&fake)
        .into_iter()
        .filter(|(argv, _, _)| argv[1] == "answer")
        .map(|(argv, _, input)| (argv, input))
        .collect();
    assert_eq!(
        sent,
        [(
            vec![
                "pi-questions".into(),
                "answer".into(),
                "session-s14".into(),
                "q1".into()
            ],
            Some("600".into())
        )]
    );
    assert_eq!(
        text_of(&rt, "question"),
        "Merge #21?",
        "the orchestrator's next"
    );
}

#[test]
fn ctrl_d_and_ctrl_u_scroll_the_context_half_a_page() {
    let (mut rt, fake) = runtime();
    let long: Vec<String> = (1..=80)
        .map(|i| format!("Paragraph {i} of the context."))
        .collect();
    fixtures::question_contexts(&fake, &[("o1", "q1", &long.join("\n\n"))]);
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    open(&mut rt);
    frames(&mut rt, 10);
    let top = |rt: &Runtime<State>| element(rt, "context").unwrap().rect[1];
    let start = top(&rt);
    let viewport = element(&rt, "question-context").unwrap().rect[3];
    assert!(viewport > 100.0, "{viewport}");
    ctrl(&mut rt, 'd');
    frames(&mut rt, 10);
    assert!(
        (start - top(&rt) - viewport / 2.0).abs() < 1.0,
        "{start} {} {viewport}",
        top(&rt)
    );
    ctrl(&mut rt, 'u');
    frames(&mut rt, 10);
    assert!((top(&rt) - start).abs() < 1.0);
    assert!(showing(&rt), "ctrl-d isn't the picker's close");
}

fn long_context_popup(size: (f32, f32)) -> Runtime<State> {
    let (mut rt, fake) = runtime_at(size);
    let long: Vec<String> = (1..=120)
        .map(|i| format!("Paragraph {i} of the context."))
        .collect();
    fixtures::question_contexts(&fake, &[("o1", "q1", &long.join("\n\n"))]);
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    open(&mut rt);
    frames(&mut rt, 10);
    rt
}

fn nothing_under_the_answer(rt: &Runtime<State>) {
    let popup = element(rt, "questions-popup").unwrap().rect;
    let answer = element(rt, "answer").unwrap().rect;
    let under = popup[1] + popup[3] - (answer[1] + answer[3]);
    assert!(
        (under - (answer[0] - popup[0])).abs() < 2.0,
        "nothing under the answer but its margin: {answer:?} {popup:?}"
    );
}

fn height(rt: &Runtime<State>, key: &str) -> f32 {
    element(rt, key).unwrap_or_else(|| panic!("no {key}")).rect[3]
}

#[test]
fn on_desktop_a_long_context_runs_the_popup_down_to_the_bottom_margin_and_fills_it() {
    let tall = (SIZE.0, 1600.0);
    let rt = long_context_popup(tall);
    let popup = element(&rt, "questions-popup").unwrap().rect;
    assert_eq!(popup[1], 40.0, "{popup:?}");
    assert!(
        (popup[1] + popup[3] - (tall.1 - 40.0)).abs() < 1.0,
        "the same margin at the bottom as at the top: {popup:?}"
    );
    nothing_under_the_answer(&rt);
    assert!(height(&rt, "context") > height(&rt, "question-context"));

    let short = long_context_popup(SIZE);
    let grown = popup[3] - height(&short, "questions-popup");
    assert!(grown > 700.0, "{grown}");
    for fixed in ["question-rows", "answer"] {
        assert_eq!(height(&rt, fixed), height(&short, fixed), "{fixed}");
    }
    let context = height(&rt, "question-context") - height(&short, "question-context");
    assert!(
        (context - grown).abs() < 1.0,
        "all the extra height goes to the context: {context} of {grown}"
    );
}

#[test]
fn on_desktop_a_short_context_keeps_the_popup_short_in_a_tall_window() {
    let tall = (SIZE.0, 1600.0);
    let (mut rt, fake) = runtime_at(tall);
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21 before the release cut?")],
    );
    open(&mut rt);
    frames(&mut rt, 10);
    let popup = element(&rt, "questions-popup").unwrap().rect;
    assert!(popup[3] < 600.0, "{popup:?}");
    let viewport = element(&rt, "question-context").unwrap().rect[3];
    let content = element(&rt, "context").unwrap().rect[3];
    assert!(
        viewport >= content,
        "the context fits without scrolling: {viewport} {content}"
    );
}

#[test]
fn ctrl_x_clears_the_answer_and_sends_nothing() {
    let (mut rt, fake) = runtime();
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    open(&mut rt);
    type_text(&mut rt, "yes, after");
    assert!(has(&rt, "draft"));

    ctrl(&mut rt, 'x');
    assert_eq!(rt.state.answer.text, "");
    assert_eq!(rt.state.model.questions().draft(&key_of("q1")), "");
    assert!(!has(&rt, "draft"), "no draft left on its row");
    assert!(showing(&rt));
    assert!(answers(&fake).is_empty(), "ctrl-x sends nothing");
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));

    type_text(&mut rt, "no");
    assert_eq!(rt.state.answer.text, "no", "the answer keeps the keyboard");
    ctrl(&mut rt, 'j');
    ctrl(&mut rt, 'k');
    assert_eq!(rt.state.answer.text, "no", "and a fresh draft is kept");
    plain(&mut rt, Key::Enter);
    assert_eq!(answers(&fake), [("q1".into(), "no".into())]);
}

#[test]
fn a_context_lookup_that_times_out_stays_loading_and_the_retry_fills_it() {
    let (mut rt, fake) = runtime();
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21 before the release cut?")],
    );
    let list = vec!["pi-questions".to_owned(), "list".to_owned()];
    let filled = fake.core().exec_by[&list].clone();
    fake.core().exec_by.insert(
        list.clone(),
        Ok(herdr_proto::methods::ExecResult {
            timed_out: true,
            ..Default::default()
        }),
    );
    fake.core().quiet = true;
    open(&mut rt);
    assert!(has(&rt, "context-loading"));

    fake.core().exec_by.insert(list.clone(), filled);
    fake.core().quiet = false;
    rt.state.settle();
    frames(&mut rt, 2);
    assert!(!has(&rt, "context-missing"));
    let context = texts_under(&rt, "/context/");
    assert!(
        context
            .iter()
            .any(|t| t == "Worker 047 found that #21 needs a rebase."),
        "{context:?}"
    );
    let lists = execs(&fake)
        .into_iter()
        .filter(|(argv, _, _)| argv == &list)
        .count();
    assert_eq!(lists, 2, "the timed-out list and its retry");
}

#[test]
fn a_context_lookup_that_fails_otherwise_says_why_there_is_no_context() {
    let (mut rt, fake) = runtime();
    fixtures::exec_answers(&fake, &["pi-questions", "list"], 127, "");
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21 before the release cut?")],
    );
    open(&mut rt);
    assert_eq!(
        text_of(&rt, "context-missing"),
        "No context: pi-questions exited 127"
    );
    assert_eq!(execs(&fake).len(), 1, "not asked again until reopened");
}

#[test]
fn ctrl_g_a_with_nothing_open_says_no_questions_are_waiting_until_one_arrives() {
    let (mut rt, fake) = runtime();
    open(&mut rt);
    assert!(showing(&rt), "it opens with nothing to answer");
    assert_eq!(text_of(&rt, "questions-count"), "0 open · Esc");
    assert_eq!(
        text_of(&rt, "questions-empty"),
        "No questions are waiting on you."
    );
    assert!(execs(&fake).is_empty());
    plain(&mut rt, Key::Enter);
    assert!(showing(&rt), "enter has nothing to send");

    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    assert!(showing(&rt), "a question arriving keeps it open");
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert!(!has(&rt, "questions-empty"));
    assert_eq!(text_of(&rt, "question"), "Merge #21?");
    type_text(&mut rt, "yes");
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));
    assert_eq!(rt.state.answer.text, "yes", "no key is lost to focusing");
    ask(&mut rt, &fake, &[]);
    assert!(!showing(&rt), "and it closes again once none are left");

    open(&mut rt);
    plain(&mut rt, Key::Escape);
    assert!(!showing(&rt), "esc closes it");
}

#[test]
fn the_popup_reads_in_the_terminal_font_size_and_weight() {
    let (mut rt, fake) = runtime();
    rt.state.with_settings(Settings {
        font_size: 19.0,
        ..Settings::fixture()
    });
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    open(&mut rt);
    let terminal = rt.state.face(2.0).style();
    let style = |key: &str| {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| (e.key.as_deref() == Some(key) || e.path.ends_with(key)) && !e.exiting)
            .unwrap_or_else(|| panic!("no {key}"));
        let t = e.text_style.unwrap_or_else(|| panic!("{key} has no text"));
        (t.size, t.weight, t.line_height)
    };
    let want = (terminal.size, 400.0, terminal.line_height);
    assert!(want.0 > 18.0, "{want:?}");
    assert_eq!(style(&format!("{}/question", row("q1"))), want, "a row");
    assert_eq!(style("popup-filter"), want, "the answer");
    let context = rt
        .elements()
        .into_iter()
        .find(|e| e.path.contains("/context/") && e.text.is_some() && !e.exiting)
        .and_then(|e| e.text_style)
        .expect("the context's text");
    assert_eq!(
        (context.size, context.weight, context.line_height),
        want,
        "the context"
    );
    assert_eq!(
        rt.font_families().1,
        rt.state.font.families(),
        "inline code is set in the terminal font too"
    );
}

fn context_line(rt: &Runtime<State>, line: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| {
            let text = e
                .text
                .as_deref()
                .map(|t| t.replace(['\u{2066}', '\u{2069}'], ""));
            e.path.contains("/context/") && text.as_deref() == Some(line) && !e.exiting
        })
        .unwrap_or_else(|| panic!("no {line:?} in the context"))
        .rect
}

fn copying(rt: &Runtime<State>) -> bool {
    matches!(rt.state.model.mode(), Mode::Popup(PopupState::List(l)) if l.copy.is_some())
}

fn cmd(rt: &mut Runtime<State>, c: char) {
    key(
        rt,
        Key::Command(c),
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
}

#[test]
fn a_mouse_drag_selects_the_context_and_cmd_c_copies_it_keeping_the_answer() {
    let (mut rt, fake) = runtime();
    let board = memory();
    rt.use_clipboard(&board);
    rt.state.with_settings(Settings {
        copy_on_select: false,
        ..Settings::fixture()
    });
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21 before the release cut?")],
    );
    open(&mut rt);
    type_text(&mut rt, "half");
    frames(&mut rt, 10);
    let q = context_line(&rt, "the release is cut tomorrow");
    let line = rt.state.face(2.0).cell_pt().1;
    let y = q[1] + line / 2.0;
    rt.pointer_down(q[0] + 1.0, y);
    frames(&mut rt, 1);
    rt.pointer_move(q[0] + 100.0, y);
    frames(&mut rt, 1);
    rt.pointer_move(q[0] + q[2] - 1.0, y);
    frames(&mut rt, 1);
    rt.pointer_up(q[0] + q[2] - 1.0, y);
    frames(&mut rt, 2);
    assert_eq!(
        rt.selected_text().as_deref(),
        Some("- the release is cut tomorrow")
    );
    assert_eq!(board.text(), None, "copy_on_select is off");
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));

    cmd(&mut rt, 'c');
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("- the release is cut tomorrow")
    );
    assert!(showing(&rt));
    assert!(answers(&fake).is_empty(), "copying sends nothing");
    assert_eq!(rt.state.answer.text, "half", "the draft stays");
    type_text(&mut rt, "way");
    assert_eq!(
        rt.state.answer.text, "halfway",
        "the answer keeps the keyboard"
    );

    for _ in 0..3 {
        key(
            &mut rt,
            Key::Left,
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
    }
    cmd(&mut rt, 'c');
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("way"),
        "the answer's own selection copies over the context's"
    );
}

#[test]
fn letting_go_of_a_selection_copies_it_and_a_drag_runs_across_the_contexts_blocks() {
    let (mut rt, fake) = runtime();
    let board = memory();
    rt.use_clipboard(&board);
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21 before the release cut?")],
    );
    open(&mut rt);
    frames(&mut rt, 10);
    let line = rt.state.face(2.0).cell_pt().1;
    let first = context_line(&rt, "Worker 047 found that #21 needs a rebase.");
    let last = context_line(&rt, "the release is cut tomorrow");
    rt.pointer_down(first[0] + 1.0, first[1] + line / 2.0);
    frames(&mut rt, 1);
    rt.pointer_move(last[0] + 50.0, last[1] + line / 2.0);
    frames(&mut rt, 1);
    rt.pointer_up(last[0] + last[2] - 1.0, last[1] + line / 2.0);
    frames(&mut rt, 2);
    let copied = board.text().map(|t| t.to_string()).unwrap_or_default();
    assert!(copied.starts_with("Worker 047 found that"), "{copied:?}");
    assert!(
        copied.ends_with("the release is cut tomorrow"),
        "{copied:?}"
    );
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));
}

#[test]
fn the_copy_mode_key_yanks_the_contexts_text_with_vim_motions_and_esc_returns_to_the_answer() {
    let (mut rt, fake) = runtime();
    let board = memory();
    rt.use_clipboard(&board);
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21 before the release cut?")],
    );
    open(&mut rt);
    type_text(&mut rt, "draft");
    frames(&mut rt, 10);

    ctrl(&mut rt, 'g');
    type_text(&mut rt, "[");
    assert!(copying(&rt));
    assert_eq!(rt.state.answer.text, "draft", "[ never reached the answer");
    nothing_under_the_answer(&rt);
    let cursor = rt.find(herdr_frontend::view::questions::COPY_CURSOR);
    assert!(cursor.is_some(), "the cursor sits on the context");
    assert_eq!(
        rt.state.reader_copy.as_ref().unwrap().session.cursor.row,
        2,
        "on the last line the context shows"
    );

    type_text(&mut rt, "ggwwwwv");
    nothing_under_the_answer(&rt);
    type_text(&mut rt, "ey");
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("#21"),
        "the text as drawn, without the ** around it"
    );
    assert!(!copying(&rt), "a yank leaves copy mode");
    assert!(answers(&fake).is_empty());
    assert_eq!(rt.state.answer.text, "draft");
    type_text(&mut rt, "!");
    assert_eq!(rt.state.answer.text, "draft!", "back on the answer");

    ctrl(&mut rt, 'g');
    type_text(&mut rt, "[");
    type_text(&mut rt, "kyy");
    assert_eq!(
        board.text().as_deref().map(String::as_str),
        Some("CI is green")
    );
    ctrl(&mut rt, 'g');
    type_text(&mut rt, "[");
    type_text(&mut rt, "v");
    plain(&mut rt, Key::Escape);
    assert!(copying(&rt), "esc drops the selection first");
    plain(&mut rt, Key::Escape);
    assert!(!copying(&rt), "then leaves");
    assert!(showing(&rt));
    assert_eq!(rt.state.answer.text, "draft!");
    assert_eq!(focused(&rt).as_deref(), Some("popup-filter"));
}

#[test]
fn copy_mode_scrolls_the_context_to_its_cursor() {
    let (mut rt, fake) = runtime();
    let long: Vec<String> = (1..=80)
        .map(|i| format!("Paragraph {i} of the context."))
        .collect();
    fixtures::question_contexts(&fake, &[("o1", "q1", &long.join("\n\n"))]);
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    open(&mut rt);
    frames(&mut rt, 10);
    let viewport = element(&rt, "question-context").unwrap().rect;
    let seen = |rt: &Runtime<State>| {
        let (_, y) = rt
            .find(herdr_frontend::view::questions::COPY_CURSOR)
            .expect("the cursor");
        y > viewport[1] && y < viewport[1] + viewport[3]
    };
    ctrl(&mut rt, 'g');
    type_text(&mut rt, "[k");
    frames(&mut rt, 10);
    assert!(seen(&rt), "the last paragraph scrolled into view");
    type_text(&mut rt, "gg");
    frames(&mut rt, 10);
    assert!(seen(&rt), "and back to the first");

    let row = |rt: &Runtime<State>| rt.state.reader_copy.as_ref().unwrap().session.cursor.row;
    ctrl(&mut rt, 'f');
    frames(&mut rt, 10);
    let paged = row(&rt);

    assert!(
        paged > 2 && paged < 20,
        "a page of paragraphs, not of lines: {paged}"
    );
    for _ in 0..2 {
        ctrl(&mut rt, 'f');
        frames(&mut rt, 10);
    }
    let shifted = |rt: &mut Runtime<State>, c: char| {
        key(
            rt,
            Key::Text(c.to_string()),
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
        frames(rt, 10);
    };
    shifted(&mut rt, 'L');
    let bottom = row(&rt);
    assert!(seen(&rt), "L is the bottom of what's scrolled into view");
    shifted(&mut rt, 'H');
    let top = row(&rt);
    assert!(
        top > paged && top < bottom && seen(&rt),
        "H its top, not the context's first paragraph: {top} {bottom}"
    );
    shifted(&mut rt, 'M');
    assert!(row(&rt) > top && row(&rt) < bottom, "M its middle");
}

fn press_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    rt.pointer_move(x, y);
    frames(rt, 1);
    rt.pointer_down(x, y);
    frames(rt, 1);
    rt.pointer_up(x, y);
    rt.state.settle();
    frames(rt, 2);
}

fn draft(rt: &Runtime<State>, id: &str) -> String {
    rt.state.model.questions().draft(&key_of(id)).to_owned()
}

#[test]
fn clicking_a_question_types_on_in_its_own_draft() {
    let (mut rt, fake) = runtime();
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    open(&mut rt);
    type_text(&mut rt, "may");

    click(&mut rt, &row("q2"));
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    type_text(&mut rt, "keep");
    assert_eq!(draft(&rt, "q2"), "keep");

    click(&mut rt, &format!("{}/question", row("q1")));
    assert_eq!(shown(&rt).as_deref(), Some("q1"));
    assert_eq!(rt.state.answer.text, "may", "q1's own draft");
    type_text(&mut rt, "be");
    assert_eq!(draft(&rt, "q1"), "maybe");

    click(&mut rt, &row("q1"));
    type_text(&mut rt, "!");
    assert_eq!(draft(&rt, "q1"), "maybe!", "the row already shown");

    click(&mut rt, &format!("{}/draft", row("q2")));
    type_text(&mut rt, " it");
    assert_eq!(draft(&rt, "q2"), "keep it");
    assert_eq!(draft(&rt, "q1"), "maybe!");

    plain(&mut rt, Key::Enter);
    assert_eq!(answers(&fake), [("q2".into(), "keep it".into())]);
}

#[test]
fn clicking_anything_else_in_the_popup_leaves_the_keyboard_in_the_answer() {
    let (mut rt, fake) = runtime();
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    open(&mut rt);
    rt.state.toasts.shown.clear();
    frames(&mut rt, 10);
    let rect = |key: &str| element(&rt, key).unwrap_or_else(|| panic!("no {key}")).rect;
    let middle = |[x, y, w, h]: [f32; 4]| (x + w / 2.0, y + h / 2.0);
    let popup = rect("questions-popup");
    let list = rect("question-rows");
    let context = rect("question-context");
    let answer = rect("answer");
    let group = rt.find("qg-t12/name").expect("the group's name");
    let line = context_line(&rt, "CI is green");
    let places = [
        ("the title", middle(rect("questions-title"))),
        ("the count", middle(rect("questions-count"))),
        ("above the title", (popup[0] + 200.0, popup[1] + 6.0)),
        ("the session's name", group),
        ("beside the rows", (list[0] + 2.0, list[1] + list[3] - 10.0)),
        (
            "the line under the list",
            (popup[0] + 200.0, list[1] + list[3] + 6.5),
        ),
        ("the context's text", (line[0] + 5.0, line[1] + 5.0)),
        ("the context's edge", (context[0] + 4.0, context[1] + 4.0)),
        ("the answer box's edge", (answer[0] + 3.0, answer[1] + 3.0)),
        (
            "under the answer",
            (popup[0] + 200.0, answer[1] + answer[3] + 6.0),
        ),
        (
            "the popup's border",
            (popup[0] + 0.4, popup[1] + popup[3] / 2.0),
        ),
    ];
    let mut typed = String::new();
    for (i, (place, at)) in places.into_iter().enumerate() {
        press_at(&mut rt, at);
        assert!(showing(&rt), "{place} leaves the popup open");
        assert_eq!(shown(&rt).as_deref(), Some("q1"), "{place}");
        let letter = char::from(b'a' + i as u8);
        type_text(&mut rt, &letter.to_string());
        typed.push(letter);
        assert_eq!(draft(&rt, "q1"), typed, "typed after clicking {place}");
    }
}

#[test]
fn scrolling_the_questions_and_clicking_one_types_in_it() {
    let (mut rt, fake) = runtime();
    let ids: Vec<String> = (1..=12).map(|i| format!("q{i}")).collect();
    let questions: Vec<(&str, &str)> = ids.iter().map(|id| (id.as_str(), "Merge it?")).collect();
    ask(&mut rt, &fake, &questions);
    open(&mut rt);
    let list = element(&rt, "question-rows").unwrap().rect;
    let (x, y) = (list[0] + list[2] / 2.0, list[1] + list[3] / 2.0);
    let top = element(&rt, &row("q1")).unwrap().rect[1];
    rt.pointer_move(x, y);
    rt.wheel_event(WheelEvent::new(0.0, -200.0).at(x, y).precise(true));
    frames(&mut rt, 10);
    assert!(
        element(&rt, &row("q1")).unwrap().rect[1] < top - 50.0,
        "the list scrolled"
    );
    press_at(&mut rt, (x, y));
    let picked = shown(&rt).expect("a question");
    assert_ne!(picked, "q1");
    type_text(&mut rt, "yes");
    assert_eq!(draft(&rt, &picked), "yes");
}

#[test]
fn clicking_another_questions_toast_over_the_popup_types_in_that_question() {
    let (mut rt, fake) = runtime();
    ask(&mut rt, &fake, &[("q1", "Merge #21?")]);
    open(&mut rt);
    type_text(&mut rt, "maybe");
    ask(
        &mut rt,
        &fake,
        &[("q1", "Merge #21?"), ("q2", "Drop the job?")],
    );
    let id = rt
        .state
        .toasts
        .shown
        .iter()
        .find(|t| t.toast.body == "Drop the job?")
        .expect("a toast for q2")
        .id;
    click(&mut rt, &format!("toast-{id}"));
    assert!(showing(&rt));
    assert_eq!(shown(&rt).as_deref(), Some("q2"));
    type_text(&mut rt, "yes");
    assert_eq!(draft(&rt, "q2"), "yes");
    assert_eq!(draft(&rt, "q1"), "maybe");
}
