use super::steady::active;
use super::*;

/// One thing done on the keyboard.
#[derive(Clone, Copy, Debug)]
enum Act {
    Type(char),
    Correct(&'static str, &'static str),
}

use Act::{Correct, Type};

const WORD: [Act; 5] = [
    Type('t'),
    Type('e'),
    Type('h'),
    Correct("teh", "the"),
    Type(' '),
];

/// Pi has none of what's typed while the connection is this slow.
const NEVER: usize = 100_000;

const LAG: usize = 4;

impl Phone {
    fn acts(&mut self, acts: &[Act]) {
        for &act in acts {
            match act {
                Type(c) => self.types(&c.to_string()),
                Correct(wrong, right) => self.corrects(wrong, right),
            }
        }
    }

    /// Starts again with `before` in Pi's prompt.
    fn starts_with(&mut self, before: &str) {
        self.lag = LAG;
        self.pi_has(before, "");
        assert_eq!(self.text(), before);
        self.messages.clear();
        self.news.clear();
        self.lag = NEVER;
    }

    fn on_its_way(&self) -> usize {
        let inputs = self.up.iter();
        inputs.filter(|(_, o)| matches!(o, Out::Input(_))).count()
    }

    /// The connection is replaced after the first `arrived` keys on their way got to Pi.
    fn drops_after(&mut self, arrived: usize) {
        let up = std::mem::take(&mut self.up);
        let inputs = up.into_iter().map(|(_, out)| out);
        let inputs = inputs.filter(|out| matches!(out, Out::Input(_)));
        inputs.take(arrived).for_each(|out| self.pi_hears(out));
        self.reconnects();
        self.lag = LAG;
    }

    fn has(&self, whole: &str, case: &str) {
        assert_eq!(self.before, whole, "{case}");
        assert_eq!(self.text(), whole, "{case}");
        assert_eq!(self.news, [], "{case}: the keyboard saw it all along");
    }
}

/// Types `acts` after "say ", with the connection dropped after each of them and after each key of
/// theirs that Pi may have got.
fn drops_everywhere(phone: &mut Phone, acts: &[Act], whole: &str, goes_quiet: bool) {
    for typed in 1..=acts.len() {
        for arrived in 0.. {
            phone.starts_with("say ");
            phone.acts(&acts[..typed]);
            if goes_quiet {
                phone.stops_answering();
                phone.acts(&acts[typed..]);
            }
            let on_its_way = phone.on_its_way();
            phone.drops_after(arrived);
            if !goes_quiet {
                phone.acts(&acts[typed..]);
            }
            let case = format!(
                "dropped after {:?} with {arrived} of {on_its_way} keys, quiet {goes_quiet}",
                acts[typed - 1]
            );
            assert_eq!(phone.text(), whole, "{case}");
            phone.wait();
            phone.has(whole, &case);
            if arrived == on_its_way {
                break;
            }
        }
    }
}

#[test]
fn a_word_is_corrected_wherever_in_it_the_connection_drops() {
    for goes_quiet in [false, true] {
        let mut phone = Phone::new(LAG);
        drops_everywhere(&mut phone, &WORD, "say the ", goes_quiet);
    }
}

#[test]
fn a_pi_that_isnt_fullscreen_gets_the_lost_letters_too() {
    let mut phone = Phone::new(LAG);
    phone.fullscreen = false;
    phone.starts_with("say ");
    phone.acts(&WORD);
    phone.drops_after(2);
    phone.wait();
    phone.has("say the ", "");
}

#[test]
fn words_typed_before_pi_answers_are_all_there_once() {
    let mut phone = Phone::new(LAG);
    let on = [
        Type('a'),
        Type('d'),
        Type('n'),
        Correct("adn", "and"),
        Type(' '),
        Type('s'),
        Type('o'),
    ];
    let words = [WORD.as_slice(), &on].concat();
    for (typed, arrived) in [
        (12, 0),
        (12, 3),
        (12, 6),
        (12, 11),
        (12, 14),
        (12, 18),
        (7, 9),
    ] {
        phone.starts_with("say ");
        phone.acts(&words[..typed]);
        phone.drops_after(arrived);
        phone.acts(&words[typed..]);
        phone.wait();
        phone.has("say the and so", &format!("{arrived} keys of {typed}"));
    }
}

#[test]
fn letters_deleted_before_the_drop_stay_deleted() {
    let mut phone = Phone::new(LAG);
    for arrived in 0..=9 {
        phone.starts_with("say ");
        phone.types("abc\u{8}\u{8}\u{8}\u{8}so");
        phone.drops_after(arrived);
        phone.does(Field::delete);
        phone.types("ee");
        phone.wait();
        phone.has("saysee", &format!("{arrived} keys"));
    }
}

#[test]
fn a_message_is_sent_once_wherever_the_connection_drops() {
    let mut phone = Phone::new(LAG);
    for before in ["say ", ""] {
        for arrived in 0..=8 {
            phone.starts_with(before);
            phone.types("hey\nnext");
            phone.drops_after(arrived);
            phone.types("!");
            phone.wait();
            let case = format!("{before:?}, {arrived} keys");
            phone.has("next!", &case);
            // An empty prompt looks the same before the message and after it.
            let unsure = before.is_empty() && arrived == 0;
            let sent = if unsure {
                vec![]
            } else {
                vec![format!("{before}hey")]
            };
            assert_eq!(phone.messages, sent, "{case}");
        }
    }
}

#[test]
fn a_message_sent_while_disconnected_has_the_correction() {
    let mut phone = Phone::new(LAG);
    for arrived in 0..=2 {
        phone.starts_with("say ");
        phone.types("te");
        phone.drops_after(arrived);
        phone.types("h");
        phone.corrects("teh", "the");
        phone.types("\nnext");
        phone.wait();
        phone.has("next", &format!("{arrived} keys"));
        assert_eq!(phone.messages, ["say the"], "{arrived} keys");
    }
}

#[test]
fn a_connection_that_drops_again_loses_and_doubles_nothing() {
    for frames in 0..=5 * LAG {
        let mut phone = Phone::new(LAG);
        phone.starts_with("say ");
        phone.types("teh");
        phone.drops_after(1);
        phone.corrects("teh", "the");
        phone.types(" ");
        (0..frames).for_each(|_| phone.frame());
        let on_its_way = phone.on_its_way();
        phone.drops_after(on_its_way / 2);
        phone.types("so");
        phone.wait();
        phone.has("say the so", &format!("again after {frames} frames"));
    }
}

#[test]
fn text_pi_changed_itself_is_taken_as_it_is() {
    let changed = [
        ("from history ", "from history the so"),
        ("from histeh", "from histhe so"),
        ("", "the so"),
        ("say teh or not ", "say teh or not the so"),
    ];
    let mut phone = Phone::new(LAG);
    for (now, whole) in changed {
        phone.starts_with("say ");
        phone.types("teh");
        phone.drops_after(0);
        phone.before = now.into();
        phone.corrects("teh", "the");
        phone.types(" so");
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), (whole, whole));
    }
    phone.starts_with("say ");
    phone.types("lost");
    phone.drops_after(0);
    phone.before = "from history".into();
    phone.types(" so");
    phone.wait();
    assert_eq!(phone.before, "from history so", "nothing typed again");
    assert_eq!(phone.text(), phone.before);
}

#[test]
fn after_a_key_only_pi_knows_nothing_is_typed_again() {
    let mut phone = Phone::new(LAG);
    phone.starts_with("say ");
    phone.types("te");
    phone.escape();
    phone.types("h");
    phone.drops_after(0);
    phone.types(" so");
    phone.wait();
    phone.types(" ");
    phone.wait();
    assert_eq!((&*phone.before, &*phone.text()), ("say  so ", "say  so "));
}

#[test]
fn letters_lost_while_he_was_elsewhere_are_typed_again() {
    for away in ["another session", "the background"] {
        for held in ["", "h "] {
            let mut phone = Phone::new(LAG);
            phone.starts_with("say ");
            phone.types("te");
            if !held.is_empty() {
                phone.stops_answering();
                phone.types(held);
            }
            match away {
                "the background" => active(&mut phone, false),
                _ => phone.focus(OTHER),
            }
            phone.frame();
            phone.drops_after(1);
            phone.wait();
            let whole = format!("say te{held}");
            if !held.is_empty() {
                assert_eq!(phone.before, whole, "{away}: before he's back");
            }
            match away {
                "the background" => active(&mut phone, true),
                _ => phone.focus(PI),
            }
            phone.wait();
            assert_eq!(phone.before, whole, "{away}, {held:?}");
            assert_eq!(phone.text(), whole, "{away}, {held:?}");
        }
    }
}

#[test]
fn a_repaint_that_left_the_answer_out_loses_nothing() {
    let mut phone = Phone::new(LAG);
    phone.starts_with("say ");
    phone.types("teh");
    phone.drops_after(1);
    phone.corrects("teh", "the");
    while phone.down.is_empty() {
        phone.frame();
    }
    phone.repaints();
    phone.wait();
    (0..240).for_each(|_| phone.frame());
    phone.has("say the", "");
}

#[test]
fn a_pi_that_never_answers_gets_whats_typed_all_the_same() {
    let mut phone = Phone::new(LAG);
    phone.starts_with("say ");
    phone.types("te");
    phone.drops_after(1);
    phone.lag = NEVER;
    phone.types("x");
    let sent = |phone: &Phone| {
        let sent = phone.fake.sent_to(PI);
        sent.contains(&Out::Input(b"x".into()))
    };
    let frames = (0..1200).take_while(|_| {
        phone.frame();
        !sent(&phone)
    });
    let frames = frames.count();
    assert!((500..700).contains(&frames), "{frames} frames");
    phone.types("y");
    let sent = phone.fake.sent_to(PI);
    assert_eq!(sent.last(), Some(&Out::Input(b"y".into())), "at once");
}

#[test]
fn a_correction_pi_answers_too_late_for_deletes_none_of_its_text() {
    for (arrived, whole) in [(0, "say the "), (1, "say tthe "), (3, "say tehthe ")] {
        let mut phone = Phone::new(LAG);
        phone.starts_with("say ");
        phone.types("teh");
        phone.drops_after(arrived);
        phone.lag = 400;
        phone.corrects("teh", "the");
        phone.types(" ");
        phone.wait();
        assert_eq!(phone.before, whole, "{arrived} keys");
        assert_eq!(phone.text(), whole, "{arrived} keys");
    }
}

#[test]
fn text_a_held_shortcut_cleared_stays_cleared_when_the_connection_drops_again() {
    for reconnects in [false, true] {
        let mut phone = Phone::new(LAG);
        phone.starts_with("");
        if reconnects {
            phone.types("x");
        }
        phone.stops_answering();
        phone.types("abc");
        phone.ctrl('c');
        phone.lag = LAG;
        if reconnects {
            phone.drops_after(0);
        } else {
            phone.fake.wait(false);
        }
        let sent = |phone: &Phone| {
            phone
                .up
                .iter()
                .any(|(_, out)| matches!(out, Out::Input(bytes) if bytes.starts_with(b"\x03")))
        };
        while !sent(&phone) {
            phone.frame();
        }
        phone.drops_after(usize::MAX);
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), ("", ""), "{reconnects}");
        phone.types("so");
        phone.wait();
        assert_eq!(
            (&*phone.before, &*phone.text()),
            ("so", "so"),
            "{reconnects}"
        );
    }
}

#[test]
fn a_tap_while_the_connection_was_quiet_leaves_a_later_drop_repaired() {
    for arrived in [0, 1, 3] {
        let mut phone = Phone::new(LAG);
        phone.fake.output(PI, b"\x1b[?1000h\x1b[?1006h");
        phone.pi_has("say ", "");
        for (taps, typed) in [(true, ""), (false, "a ")] {
            phone.stops_answering();
            if taps {
                phone.taps();
                assert_eq!(phone.text(), "", "the tap may have moved Pi's cursor");
            }
            phone.types(typed);
            phone.fake.wait(false);
            phone.wait();
        }
        phone.types("b ");
        phone.wait();
        assert_eq!(phone.text(), "say a b ");
        phone.lag = NEVER;
        phone.types("teh");
        phone.drops_after(arrived);
        phone.corrects("teh", "the");
        phone.types(" ");
        phone.wait();
        assert_eq!(phone.before, "say a b the ", "{arrived} keys");
        assert_eq!(phone.text(), phone.before, "{arrived} keys");
    }
}

#[test]
fn a_return_typed_again_that_quits_pi_leaves_the_shell_only_whats_typed() {
    let mut wrong = Vec::new();
    for goes_quiet in [false, true] {
        for arrived in [1, 3, 5] {
            for typed in ["", "ls", "ls\n"] {
                let mut phone = Phone::new(LAG);
                phone.starts_with("");
                phone.types("/quit\n");
                assert_eq!(phone.on_its_way(), 6);
                if goes_quiet {
                    phone.stops_answering();
                    phone.types(typed);
                    (0..150).for_each(|_| phone.frame());
                    phone.drops_after(arrived);
                } else {
                    phone.drops_after(arrived);
                    phone.types(typed);
                }
                phone.wait();
                (0..300).for_each(|_| phone.frame());
                assert!(phone.suspended, "Pi quit");
                if phone.left != typed.replace('\n', "\r") {
                    wrong.push((goes_quiet, arrived, typed, phone.left));
                }
            }
        }
    }
    assert_eq!(wrong, []);
}

#[test]
fn a_pi_whose_prompt_isnt_there_any_more_gets_only_whats_typed() {
    for crashed in [false, true] {
        let mut phone = Phone::new(LAG);
        phone.starts_with("say ");
        phone.types("te");
        phone.drops_after(0);
        if crashed {
            phone.suspended = true;
            phone.fake.update(running(PI, 7));
        } else {
            phone.focus = false;
        }
        phone.types("x");
        phone.wait();
        phone.types("y");
        let sent = phone.fake.sent_to(PI);
        let typed = |out: &&Out| matches!(out, Out::Input(_));
        let sent: Vec<&Out> = sent.iter().filter(typed).collect();
        let [.., x, y] = sent.as_slice() else {
            panic!("{sent:?}")
        };
        assert_eq!(**x, Out::Input(b"x".into()), "crashed {crashed}");
        assert_eq!(**y, Out::Input(b"y".into()), "crashed {crashed}");
        if crashed {
            phone.wait();
            assert_eq!(phone.left, "xy");
        }
    }
}
