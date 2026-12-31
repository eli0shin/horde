use herdr_proto::StatusState;
use model::{Action, Popup, PopupAction};
use rune::Mods;
use serde_json::json;

use super::app::App;
use super::moves::slides;
use super::rig::running;
use super::*;

const TEXT: News = News {
    traits: false,
    text: true,
};

fn act(phone: &mut App, action: Action) {
    phone.horde.rt.update(|s, tx| s.act(action, tx));
    phone.wait();
}

fn asks(phone: &mut App, questions: &[(&str, &str)]) {
    let watch = json!({"role": "orchestrator", "orchestration": "o1"});
    let orchestrator = herdr_proto::Terminal {
        foreground: running(OTHER, OTHER_PID).foreground,
        ..fixtures::pi(OTHER, StatusState::Idle, "orchestrate", watch)
    };
    phone
        .horde
        .fake
        .update(fixtures::asking(&orchestrator, questions));
    phone.wait();
}

/// A phone far behind Pi, with the answer to the first of two questions open.
fn answering() -> App {
    let mut phone = App::new(2);
    asks(&mut phone, &[("q1", "Merge it?"), ("q2", "Drop it?")]);
    opens(&mut phone);
    phone.lag = 60;
    phone
}

fn opens(phone: &mut App) {
    act(phone, Action::Open(Popup::Questions));
    assert_eq!(phone.horde.rt.presented_focus_key(), Some("popup-filter"));
    phone.news.clear();
}

fn answer(phone: &App) -> &str {
    &phone.horde.rt.state.answer.text
}

fn draft(phone: &App) -> &str {
    let questions = phone.horde.rt.state.model.questions();
    questions.draft(&questions.shown().expect("a question").key)
}

fn new_line(phone: &mut App) {
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    phone.horde.rt.key(rune::KeyEvent {
        key: Key::Enter,
        mods: shift,
    });
    phone.frame();
}

/// The keyboard puts the cursor after `before`.
fn moves_to(phone: &mut App, before: &str) {
    selects(phone, units(before)..units(before));
}

fn selects(phone: &mut App, range: Range<usize>) {
    let typed = phone.field.borrow_mut().select(range);
    if let Some(typed) = typed {
        enter(&phone.field, &mut phone.horde.rt, typed);
    }
    phone.frame();
}

#[test]
fn a_word_at_the_end_of_an_answer_is_corrected() {
    let mut phone = answering();
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, String::new()));
    phone.types("fix teh");
    phone.corrects("teh", "the");
    phone.types(" bug adn");
    phone.corrects("adn", "and");
    phone.types(" ");
    assert_eq!(answer(&phone), "fix the bug and ");
    assert_eq!(draft(&phone), answer(&phone), "what's sent");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, [], "the keyboard hears nothing of its own text");
    assert_eq!(phone.before, "", "Pi gets none of it");
}

#[test]
fn apples_keyboard_drags_the_cursor_through_the_lines_of_an_answer() {
    let mut phone = answering();
    phone.types("merge it");
    new_line(&mut phone);
    phone.types("then go");
    let width = width(&phone.horde.rt);
    let points = [
        (-2.0, 0.0),
        (-2.0, -1.0),
        (-2.0, 0.0),
        (-2.0, -1.0),
        (-9.0, -1.0),
    ];
    let befores = slides(&mut phone, width, &points);
    let lower = "merge it\nthen ";
    assert_eq!(befores, [lower, "merge", lower, "merge", ""]);
    phone.types("so ");
    assert_eq!(answer(&phone), "so merge it\nthen go");
}

#[test]
fn apples_keyboard_drags_the_cursor_through_the_rows_an_answer_wraps_to() {
    let mut phone = answering();
    let text = "merge it once the build is green and then start the next one ".repeat(7);
    phone.does(|field| field.insert(&text));
    phone.wait();
    let width = width(&phone.horde.rt);
    let at = |phone: &App| phone.horde.rt.ime_area.expect("a cursor");
    let mut last = at(&phone);
    for rows in 1..=2 {
        slides(&mut phone, width, &[(0.0, -1.0)]);
        phone.wait();
        let now = at(&phone);
        assert!(
            now[1] < last[1] - 0.8 * last[3],
            "{rows}: {now:?}, {last:?}"
        );
        assert!((now[0] - last[0]).abs() < 1.0, "{rows}: {now:?}, {last:?}");
        last = now;
    }
    slides(&mut phone, width, &[(0.0, 9.0)]);
    assert_eq!(phone.sides().1, "");
}

#[test]
fn at_every_zoom_the_keyboard_is_told_a_letter_in_an_answer_is_as_wide_as_in_pis_prompt() {
    let mut phone = App::new(2);
    phone.draws = true;
    asks(&mut phone, &[("q1", "Merge it?")]);
    let mut zooms = Vec::new();
    for steps in [0, 3, -5] {
        phone.horde.rt.state.zoom_by(steps);
        phone.wait();
        phone.pi_has("hi", "");
        zooms.push(phone.horde.rt.zoom());
        let [_, _, prompt, _] = caret(&phone.horde.rt).expect("a cursor in Pi's prompt");
        opens(&mut phone);
        let [_, _, answer, _] = caret(&phone.horde.rt).expect("a cursor in the answer");
        assert!(
            (answer - prompt).abs() < 0.01,
            "{answer}, {prompt}: {zooms:?}"
        );
        act(&mut phone, Action::Popup(PopupAction::Close));
    }
    assert!(zooms[0] != zooms[1] && zooms[1] != zooms[2], "{zooms:?}");
}

#[test]
fn a_word_in_the_middle_of_an_answer_is_corrected() {
    let mut phone = answering();
    phone.types("🎉 say now");
    moves_to(&mut phone, "🎉 say ");
    phone.types("teh");
    assert_eq!(phone.text(), "🎉 say tehnow");
    phone.corrects("teh", "the");
    phone.types(" ");
    assert_eq!(answer(&phone), "🎉 say the now");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn a_word_away_from_the_cursor_is_corrected_and_the_cursor_stays_in_its_place() {
    let mut phone = answering();
    phone.types("teh end");
    phone.does(|field| field.replace(0..3, "that"));
    phone.types("s");
    assert_eq!(answer(&phone), "that ends");
    moves_to(&mut phone, "that");
    phone.does(|field| field.replace(5..9, "is"));
    phone.types("'s");
    assert_eq!(answer(&phone), "that's is");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn a_word_corrected_around_the_cursor_leaves_the_cursor_after_it() {
    let mut phone = answering();
    phone.types("my resume now");
    moves_to(&mut phone, "my re");
    phone.does(|field| field.replace(3..9, "résumé"));
    phone.types("s");
    assert_eq!(answer(&phone), "my résumés now");
    phone.does(|field| field.replace(10..10, " é"));
    phone.types("s");
    assert_eq!(answer(&phone), "my résumés és now");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn a_word_after_a_paste_is_corrected() {
    let mut phone = answering();
    phone.types("so ");
    phone.horde.rt.paste("pasted\ntext teh");
    phone.frame();
    assert_eq!(phone.text(), "so pasted\ntext teh");
    assert_eq!(std::mem::take(&mut phone.news), [TEXT]);
    phone.corrects("teh", "the");
    phone.types(" adn");
    phone.corrects("adn", "and");
    assert_eq!(answer(&phone), "so pasted\ntext the and");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn words_on_every_line_of_an_answer_are_corrected_and_none_of_it_is_sent() {
    let mut phone = answering();
    phone.types("teh first");
    new_line(&mut phone);
    phone.types("adn");
    phone.corrects("adn", "and");
    phone.types(" more");
    phone.news.clear();
    phone.does(|field| field.replace(0..3, "the"));
    assert_eq!(answer(&phone), "the first\nand more");
    phone.does(|field| field.replace(4..13, "one\nor"));
    phone.types("s");
    assert_eq!(answer(&phone), "the one\nor mores");
    assert_eq!(draft(&phone), answer(&phone));
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn from_an_answer_back_to_pis_prompt_and_a_shell_each_has_its_own_text() {
    let mut phone = App::new(2);
    asks(&mut phone, &[("q1", "Merge it?")]);
    phone.types("same");
    phone.wait();
    opens(&mut phone);
    phone.types("same");
    phone.news.clear();
    act(&mut phone, Action::Popup(PopupAction::Close));
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, "same".into()));
    assert_eq!(phone.news, [TEXT], "it's another box");
    phone.types(" teh");
    phone.corrects("teh", "the");
    phone.wait();
    assert_eq!(phone.before, "same the");

    opens(&mut phone);
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, "same".into()));
    phone.types(" adn");
    phone.corrects("adn", "and");
    assert_eq!(answer(&phone), "same and");
    act(&mut phone, Action::Popup(PopupAction::Close));
    phone.focus(SHELL);
    phone.wait();
    assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
    phone.types("teh");
    assert_eq!(phone.shell, b"teh");
    assert_eq!(phone.before, "same the");

    opens(&mut phone);
    assert_eq!(
        (phone.traits(), phone.text()),
        (CORRECTS, "same and".into())
    );
    act(&mut phone, Action::Popup(PopupAction::Close));
    assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
}

#[test]
fn a_correction_in_an_answer_undone_with_backspace_puts_back_what_was_typed() {
    let mut phone = answering();
    phone.types("say teh");
    phone.corrects("teh", "the");
    phone.types(" ");
    (0..4).for_each(|_| phone.does(Field::delete));
    phone.does(|field| field.insert("teh "));
    assert_eq!(answer(&phone), "say teh ");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn a_correction_right_behind_letters_the_app_hasnt_taken_yet_changes_the_right_ones() {
    let mut phone = answering();
    phone.types("so ");
    let mut act = |act: &dyn Fn(&mut Field) -> Typed| {
        let typed = act(&mut phone.field.borrow_mut());
        enter(&phone.field, &mut phone.horde.rt, typed);
    };
    act(&|field| field.insert("t"));
    act(&|field| field.insert("eh"));
    act(&|field| field.replace(3..6, "the"));
    act(&|field| field.insert(" "));
    act(&|field| field.replace(0..3, ""));
    act(&|field| field.insert("end"));
    phone.frame();
    assert_eq!(answer(&phone), "the end");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn what_replaces_a_selection_in_an_answer_is_the_same_to_the_keyboard() {
    let mut phone = answering();
    phone.types("one two three");
    selects(&mut phone, 4..7);
    assert_eq!(phone.horde.rt.state.answer.selected(), "two");
    phone.types("2");
    selects(&mut phone, 0..3);
    phone.does(Field::delete);
    assert_eq!(answer(&phone), " 2 three");
    assert_eq!(phone.news, []);

    phone.horde.rt.state.answer.set_selection(3, 8);
    phone.frame();
    assert_eq!(phone.field.borrow().selection(), 3..8);
    assert_eq!(std::mem::take(&mut phone.news), [TEXT]);
    phone.field.borrow_mut().mark("さん");
    phone.frame();
    assert_eq!(phone.text(), " 2 さん");
    assert_eq!(phone.field.borrow().selection(), 5..5);
    phone.does(|field| field.insert("三"));
    assert_eq!(answer(&phone), " 2 三");
    assert_eq!(phone.text(), answer(&phone));
    assert_eq!(phone.news, []);
}

#[test]
fn return_sends_the_answer_and_the_next_ones_draft_is_corrected() {
    let mut phone = answering();
    act(&mut phone, Action::Popup(PopupAction::Down));
    phone.types("draft");
    act(&mut phone, Action::Popup(PopupAction::Up));
    assert_eq!(phone.text(), "");
    phone.types("teh");
    phone.corrects("teh", "the");
    phone.news.clear();
    phone.types("\n");
    assert_eq!(phone.text(), "draft");
    assert_eq!(phone.news, [TEXT]);
    phone.types(" adn");
    phone.corrects("adn", "and");
    assert_eq!(answer(&phone), "draft and");
}

#[test]
fn a_command_or_a_file_in_an_answer_is_left_alone_as_in_pis_prompt() {
    let mut phone = answering();
    phone.types("/mdoel");
    assert_eq!(phone.traits(), RAW);
    phone.types(" x");
    assert_eq!(phone.traits(), CORRECTS);
    new_line(&mut phone);
    phone.types("see @src");
    assert_eq!(phone.traits(), RAW);
    phone.types(" now");
    assert_eq!(phone.traits(), CORRECTS);
}

#[test]
fn hordes_other_text_boxes_and_an_answer_that_cant_be_typed_in_correct_nothing() {
    let mut phone = answering();
    act(&mut phone, Action::Popup(PopupAction::Close));
    act(&mut phone, Action::Open(Popup::Palette));
    assert_eq!(phone.horde.rt.presented_focus_key(), Some("popup-filter"));
    phone.types("teh");
    assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
    act(&mut phone, Action::Popup(PopupAction::Close));

    let withdrawn = r#"{"id":"q1","state":"withdrawn","reason":"Settled."}"#;
    let get = ["pi-questions", "get", "o1", "q1"];
    fixtures::exec_answers(&phone.horde.fake, &get, 0, withdrawn);
    opens(&mut phone);
    assert_eq!(phone.traits(), CORRECTS);
    asks(&mut phone, &[("q2", "Drop it?")]);
    let questions = phone.horde.rt.state.model.questions();
    assert_eq!(questions.withdrawn(), Some("Settled."));
    assert_eq!(phone.traits(), OFF);
}
