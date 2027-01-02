use herdr_frontend::config::settings::Settings;

use super::app::App;
use super::moves::slides;
use super::*;

/// A phone with the keyboard in the message box of Pi's chat.
fn writing() -> App {
    let mut phone = App::new(2);
    let rt = &mut phone.horde.rt;
    rt.state.with_settings(Settings {
        chat_view: true,
        ..Settings::fixture()
    });
    let mut pi = phone.horde.fake.core().terminals[PI].clone();
    let label = "1 tides /tmp/pi-chat/tides.sock".to_owned();
    pi.labels.insert(model::chat::LABEL.into(), label);
    phone.horde.fake.core().id = Some("core".into());
    phone.horde.fake.update(pi);
    phone.horde.fake.drop_connection();
    phone.wait();
    let rt = &mut phone.horde.rt;
    rt.update(|s, _| s.mobile_keyboard_button(true, None));
    phone.wait();
    let focused = phone.horde.rt.presented_focus_key();
    assert_eq!(focused, Some("chat-message-tides"));
    phone.news.clear();
    phone
}

fn message(phone: &App) -> String {
    let rt = &phone.horde.rt;
    let edit = rt.state.mobile_message(rt.presented_focus_key());
    edit.expect("the message box").text.clone()
}

#[test]
fn a_word_of_a_message_is_corrected_and_its_lines_are_kept() {
    let mut phone = writing();
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, String::new()));
    phone.types("fix teh");
    phone.corrects("teh", "the");
    phone.types(" bug\nadn");
    phone.corrects("adn", "and");
    phone.types(" go");
    assert_eq!(message(&phone), "fix the bug\nand go");
    assert_eq!(phone.text(), message(&phone));
    assert_eq!(phone.news, [], "the keyboard hears nothing of its own text");
    assert_eq!(phone.before, "", "its terminal gets none of it");
}

#[test]
fn the_keyboard_hears_that_a_message_was_sent() {
    let mut phone = writing();
    phone.types("go on");
    phone.horde.rt.update(|s, tx| {
        let key = s.chat_writing_to().expect("a chat");
        s.chat_send(&key, tx);
    });
    phone.wait();
    assert_eq!((message(&phone), phone.text()), Default::default());
    phone.types("and on");
    assert_eq!(message(&phone), "and on");
}

#[test]
fn apples_keyboard_drags_the_cursor_through_the_rows_a_message_is_drawn_in() {
    let mut phone = writing();
    let words = "the quick brown fox jumps over the lazy dog and goes home ".repeat(5);
    phone.types(&words);
    phone.types("\nlast");
    let rows = rows(&phone.horde.rt);
    let Rows::At(starts) = rows.clone() else {
        panic!("{rows:?}");
    };
    assert!(starts.len() > 2, "{starts:?}");
    let text = message(&phone);
    assert_eq!(starts.last(), Some(&(text.len() - 4)));
    let up = |n: usize| text[..starts[starts.len() - 1 - n] + 4].to_owned();
    let befores = slides(&mut phone, rows, &[(0.0, -1.0), (0.0, -2.0), (0.0, 0.0)]);
    assert_eq!(befores, [up(1), up(2), text.clone()]);
}
