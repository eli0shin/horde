use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use herdr_frontend::app;
use herdr_frontend::link::{Fake, Out};
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile, Modifier};
use rune::{Env, KeyEvent, TouchPhase};
use serde_json::json;
use terminal::Snapshot;

use super::drawn::{drawn, frame, is_ahead, text};
use super::rig::{Horde, Rig, Said, press, running};
use super::steady::{active, types_at_random};
use super::*;

/// The whole app, for what only it can show: that the prompt box's logic gets all that happens,
/// and that what it answers is carried out.
pub struct WholeApp {
    pub rt: Runtime<State>,
    pub fake: Fake,
    seen: usize,
}

pub type App = Rig<WholeApp>;

impl Horde for WholeApp {
    fn start() -> WholeApp {
        let panes = vec![fixtures::pane("pn-1", PI), fixtures::pane("pn-2", SHELL)];
        let tab = fixtures::tab("tb", "tab", fixtures::split("tb", "row", panes));
        let other = fixtures::tab("tb-2", "other", fixtures::pane("pn-3", OTHER));
        let doc = json!({"spaces": [
            {"id": "sp", "name": "space", "folder": "/tmp", "tabs": [tab, other]},
        ]});
        let terminals = [(PI, PID), (SHELL, 7), (OTHER, OTHER_PID)];
        let fake = Fake::new(doc, terminals.map(|(a, pid)| running(a, pid)).into());
        let mut rt = app().headless_runtime((1133.0, 744.0), Env::new(true, 2.0));
        rt.state.set_mobile(Mobile::new(
            Device::Pad,
            Machines::default(),
            AppKey::default(),
        ));
        State::setup(&mut rt.state, Arc::new(|| {}));
        rt.state.window_sized(1133.0, 744.0);
        rt.state.connect(Box::new(fake.clone()));
        rt.state.settle();
        WholeApp { rt, fake, seen: 0 }
    }

    fn enter(&mut self, field: &RefCell<Field>, typed: Typed) {
        enter(field, &mut self.rt, typed);
    }

    fn key(&mut self, ev: KeyEvent) {
        self.rt.key(ev);
    }

    fn shift(&mut self) {
        self.rt.state.mobile_tap_modifier(Modifier::Shift, 0.0);
    }

    fn paste(&mut self, text: &str) {
        self.rt.paste(text);
    }

    fn taps(&mut self) {
        let pane = self.rt.state.model.focused_pane().unwrap();
        let key = herdr_frontend::state::pane_key(&pane);
        let (x, y) = self.rt.find(&key).unwrap();
        self.rt.state.mobile_finger(true);
        self.rt.touch(1, TouchPhase::Started, x, y, 0.0);
        self.rt.touch(1, TouchPhase::Ended, x, y, 0.05);
    }

    fn focus(&mut self, address: &str) {
        let pane = self.rt.state.model.world().pane_of(address).unwrap();
        let action = model::Action::FocusPane(pane.to_owned());
        self.rt.state.step(0.0, action);
        self.rt.invalidate();
    }

    fn active(&mut self, active: bool) {
        self.rt.update(|s, tx| State::on_focus(s, active, tx));
    }

    fn frame(&mut self) {
        self.rt.frame(1.0 / 60.0);
    }

    fn turn(&mut self, field: &RefCell<Field>, keyboard: bool) -> News {
        turn(field, &mut self.rt, keyboard)
    }

    fn sends(&mut self) -> Vec<(String, Out)> {
        if self.rt.state.settle() {
            self.rt.invalidate();
        }
        let sent = self.fake.core().sent[self.seen..].to_vec();
        self.seen += sent.len();
        sent
    }

    fn says(&mut self, address: &str, said: Said) {
        let bytes = match said {
            Said::Screen(bytes) => bytes,
            Said::Repaint => b"\x1b[!p".to_vec(),
            Said::Prompt(p) => format!(
                "\x1b]7173;pid={}:focus={}:ack={}:raw={}:before={}:after={}\x1b\\",
                p.pid,
                u8::from(p.focus),
                p.ack,
                u8::from(p.raw),
                STANDARD.encode(p.before),
                STANDARD.encode(p.after),
            )
            .into_bytes(),
        };
        self.fake.output(address, &bytes);
    }

    fn waits(&mut self, waits: bool) {
        self.fake.wait(waits);
    }

    fn drops(&mut self) {
        self.fake.drop_connection();
    }

    fn holds_attaches(&mut self, holds: bool) {
        match holds {
            true => self.fake.core().hold_attaches = true,
            false => self.fake.core().finish_attaches(),
        }
    }

    fn runs(&mut self, pid: i32) {
        self.fake.update(running(PI, pid));
    }

    fn cols(&self) -> usize {
        self.shown().cols.into()
    }

    fn shown(&self) -> &Snapshot {
        &self.rt.state.viewers[PI].pane.as_ref().unwrap().snapshot
    }

    fn drawn(&self) -> &Snapshot {
        self.rt.state.viewers[PI].pane.as_ref().unwrap().drawn()
    }
}

#[test]
fn a_correction_typed_fast_over_a_slow_connection_changes_the_right_letters() {
    let mut phone = App::new(5);
    phone.lag = 30;
    phone.types("fix teh");
    phone.corrects("teh", "the");
    phone.types(" bug adn");
    phone.corrects("adn", "and");
    assert_eq!(phone.before, "", "Pi has none of it yet");
    assert_eq!(phone.text(), "fix the bug and");
    phone.wait();
    assert_eq!(phone.before, "fix the bug and");
    assert_eq!(phone.text(), phone.before);
    assert_eq!(phone.news, []);
}

#[test]
fn a_word_typed_as_the_connection_drops_is_corrected() {
    for goes_quiet in [false, true] {
        let mut phone = App::new(4);
        phone.pi_has("say ", "");
        phone.news.clear();
        phone.types("te");
        if goes_quiet {
            phone.stops_answering();
            phone.types("h");
        }
        let (_, first) = phone.up.pop_front().expect("the t is on its way");
        phone.pi_hears(first);
        phone.reconnects();
        if !goes_quiet {
            phone.types("h");
        }
        phone.corrects("teh", "the");
        phone.types(" ");
        assert_eq!(phone.text(), "say the ", "quiet {goes_quiet}");
        phone.wait();
        assert_eq!(phone.before, "say the ", "quiet {goes_quiet}");
        assert_eq!(phone.text(), phone.before, "quiet {goes_quiet}");
        assert_eq!(phone.news, [], "quiet {goes_quiet}");
    }
}

#[test]
fn typing_held_for_a_connection_that_comes_back_is_corrected() {
    let mut phone = App::new(4);
    phone.types("fix teh");
    phone.wait();
    phone.stops_answering();
    phone.corrects("teh", "the");
    phone.types(" bug");
    phone.wait();
    assert_eq!(phone.before, "fix teh");
    phone.answers_again();
    phone.wait();
    assert_eq!(phone.before, "fix the bug");
    assert_eq!(phone.text(), phone.before);
}

#[test]
fn a_draft_changed_elsewhere_while_he_was_away_loses_nothing_to_a_correction() {
    for away in ["another session", "the background"] {
        let mut phone = App::new(5);
        phone.pi_has("", "");
        phone.types("say te");
        phone.wait();
        match away {
            "the background" => active(&mut phone, false),
            _ => phone.focus(OTHER),
        }
        phone.wait();
        phone.before = "wrote hi".into();
        match away {
            "the background" => active(&mut phone, true),
            _ => phone.focus(PI),
        }
        phone.writes("h teh ");
        phone.wait();
        assert_eq!(phone.before, "wrote hih the ", "{away}");
        assert_eq!(phone.text(), phone.before, "{away}");
    }
}

#[test]
fn letters_lost_in_a_session_he_has_left_are_typed_again() {
    let mut phone = App::new(4);
    phone.pi_has("say ", "");
    phone.types("te");
    phone.stops_answering();
    phone.types("h ");
    phone.focus(OTHER);
    phone.frame();
    let (_, first) = phone.up.pop_front().expect("the t is on its way");
    phone.pi_hears(first);
    phone.reconnects();
    phone.wait();
    assert_eq!(phone.before, "say teh ", "before he's back");
    phone.focus(PI);
    phone.wait();
    assert_eq!(phone.before, "say teh ");
    assert_eq!(phone.text(), phone.before);
}

#[test]
fn a_repaint_that_left_pis_messages_out_makes_the_app_ask() {
    let mut phone = App::new(5);
    phone.types("draft");
    phone.wait();
    phone.before.push_str(" more");
    phone.horde.says(PI, Said::Repaint);
    phone.types("s");
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, "drafts".into()));
    phone.wait();
    assert_eq!(phone.text(), "draft mores");
}

#[test]
fn after_a_tap_that_moves_pis_cursor_whats_typed_is_corrected() {
    let mut phone = App::new(20);
    phone
        .horde
        .says(PI, Said::Screen(b"\x1b[?1000h\x1b[?1006h".to_vec()));
    phone.pi_has("fix bug", "");
    phone.clicked = Some(("fix ".into(), "bug".into()));
    phone.taps();
    assert_eq!(phone.text(), "");
    phone.types("teh");
    phone.corrects("teh", "the ");
    assert!(phone.clicked.is_some(), "before Pi hears the tap");
    phone.wait();
    assert_eq!((&*phone.before, &*phone.after), ("fix the ", "bug"));
    assert_eq!(phone.text(), "fix the bug");
}

#[test]
fn a_pasted_text_and_a_new_line_are_before_what_is_corrected() {
    let mut phone = App::new(5);
    phone.horde.paste("pasted ");
    phone.frame();
    phone.types("teh");
    phone.corrects("teh", "the");
    phone.wait();
    assert_eq!(phone.before, "pasted the");
    for by_the_key_bar in [false, true] {
        phone.types(" @src");
        if by_the_key_bar {
            phone.horde.shift();
            phone.types("\n");
        } else {
            phone.horde.key(KeyEvent {
                key: Key::Enter,
                mods: rune::Mods {
                    shift: true,
                    ..Default::default()
                },
            });
            phone.frame();
        }
        assert_eq!(phone.traits(), CORRECTS);
        phone.types("teh");
        phone.corrects("teh", "the");
        phone.wait();
        assert_eq!(phone.before, "the", "key bar {by_the_key_bar}");
    }
}

#[test]
fn the_shell_ctrl_z_leaves_gets_only_whats_typed() {
    for held in [false, true] {
        let mut phone = App::new(20);
        phone.pi_has("draft", "");
        if held {
            phone.stops_answering();
        }
        phone.ctrl('a');
        phone.ctrl('z');
        phone.types("ls\n");
        phone.answers_again();
        phone.wait();
        assert_eq!(phone.left, "ls\r", "held {held}");
        assert_eq!(phone.traits(), OFF, "held {held}");
    }
}

#[test]
fn a_key_only_pi_knows_makes_the_app_wake_to_ask() {
    let mut phone = App::new(20);
    phone.pi_has("draft", "");
    (0..30).for_each(|_| phone.ctrl('a'));
    assert_eq!(phone.text(), "");
    let asked = |phone: &App| {
        let asks = |out: &&Out| matches!(out, Out::Automatic(_));
        phone.sent.iter().filter(asks).count()
    };
    let before = asked(&phone);
    let mut woken = None;
    for _ in 0..600 {
        if asked(&phone) != before {
            break;
        }
        woken = phone.horde.rt.wake_deadline();
        phone.frame();
    }
    assert_ne!(asked(&phone), before, "never asks");
    let now = phone.now as f64 / 60.0;
    let woken = woken.expect("a wake to ask at");
    assert!(
        (woken - now).abs() < 0.05,
        "wakes at {woken}, asks at {now}"
    );
    phone.wait();
    assert_eq!(phone.text(), "draft");
}

#[test]
fn letters_are_drawn_at_once_from_either_keyboard() {
    for on_screen in [true, false] {
        let mut phone = App::with(20, on_screen);
        phone.draws = true;
        phone.pi_has("", "");
        phone.slow = 4;
        for c in "typed".chars() {
            if on_screen {
                phone.types(&c.to_string());
            } else {
                press(&mut phone, Key::Text(c.into()));
                phone.pause();
            }
        }
        assert!(is_ahead(&phone), "on screen {on_screen}");
        assert_eq!(text(drawn(&phone)), "typed", "on screen {on_screen}");
        phone.wait();
        assert_eq!(text(phone.horde.shown()), "typed", "on screen {on_screen}");
        assert!(!is_ahead(&phone), "on screen {on_screen}");
    }
}

#[test]
fn the_text_shown_in_the_app_is_never_wrong() {
    types_at_random::<WholeApp>(2, 150);
}

#[test]
fn a_letter_horde_takes_for_itself_isnt_in_pis_text() {
    let mut phone = App::new(20);
    phone.types("say ");
    phone.wait();
    phone
        .horde
        .rt
        .state
        .mobile_tap_modifier(Modifier::Prefix, 0.0);
    phone.types("z");
    assert_eq!(phone.text(), "say ");
    phone.types("teh");
    phone.corrects("teh", "the");
    phone.wait();
    assert_eq!((&*phone.before, &*phone.text()), ("say the", "say the"));
}

#[test]
fn a_shell_corrects_nothing_and_types_as_ever() {
    let mut phone = App::new(2);
    assert_eq!(phone.traits(), CORRECTS);
    phone.types("hi");
    phone.focus(SHELL);
    phone.wait();
    assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
    phone.types("teh\u{8}\n");
    phone.does(Field::delete);
    assert_eq!(phone.shell, b"teh\x7f\r\x7f");
    phone.focus(PI);
    phone.wait();
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, "hi".into()));
}

#[test]
fn the_shell_pi_leaves_when_it_crashes_corrects_nothing_and_is_asked_nothing() {
    let mut phone = App::new(2);
    phone.pi_has("hi", "");
    let questions = phone.questions;
    phone.horde.runs(7);
    phone.wait();
    assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
    phone.types("ls\n");
    phone.horde.says(PI, Said::Repaint);
    phone.wait();
    assert_eq!(phone.questions, questions);
}

#[test]
fn a_shell_draws_its_own_letters_whatever_it_looks_like() {
    let mut phone = App::new(20);
    phone.draws = true;
    phone.pi_has("ls", "");
    let screen = frame(phone.horde.cols(), "ls", "");
    phone.focus(SHELL);
    phone.wait();
    phone.horde.fake.output(SHELL, &screen);
    phone.types(" -la");
    let pane = |address: &str| phone.horde.rt.state.viewers[address].pane.as_ref().unwrap();
    assert_eq!(pane(SHELL).drawn(), &pane(SHELL).snapshot);

    phone.focus(PI);
    phone.wait();
    phone.types(" x");
    assert!(is_ahead(&phone));
    phone.horde.runs(7);
    phone.frame();
    assert!(!is_ahead(&phone), "Pi crashed");
    phone.types("ls");
    assert!(!is_ahead(&phone));
}
