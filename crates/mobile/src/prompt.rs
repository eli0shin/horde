use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;

use herdr_frontend::State;
use herdr_frontend::state::{Answer, Seen};
use rune::Runtime;
use terminal::Prompt;
use unicode_segmentation::UnicodeSegmentation;

use crate::session;

/// Pi sends 256 UTF-16 units of each side of the cursor, less half of a character cut in two.
const CUT: usize = 255;
/// The least of a line's end that says it's the same line.
const ENOUGH: usize = 32;

const BACKSPACE: char = '\u{8}';

/// The text box the on-screen keyboard is shown: Pi's prompt while that's known, else empty.
/// Offsets are in UTF-16 units.
#[derive(Default)]
pub struct Field {
    prompt: Option<Open>,
    selected: Option<Range<usize>>,
    marked: String,
    traits: Traits,
    /// The text went without the keyboard being told.
    dropped: bool,
    unsent: usize,
    keyed: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    pub prompt: bool,
    pub corrects: bool,
}

/// What the keyboard has to be told, in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub traits: bool,
    pub text: bool,
}

struct Open {
    address: String,
    era: u64,
    holding: bool,
    heard: Prompt,
    /// `None` while Pi's text isn't what was expected.
    known: Option<Known>,
}

struct Known {
    confirmed: Line,
    unconfirmed: VecDeque<Edit>,
    line: Line,
}

#[derive(Clone, Copy, Debug)]
enum Edit {
    Type(char),
    Backspace,
    Return,
}

#[derive(Clone, Debug, Default)]
struct Line {
    before: String,
    after: String,
    /// The line may go on to the left of `before`.
    cut: bool,
}

impl Line {
    fn of(prompt: &Prompt) -> Line {
        Line {
            before: prompt.before.clone(),
            after: prompt.after.clone(),
            cut: units(&prompt.before) >= CUT,
        }
    }

    fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Type(c) => self.before.push(c),
            Edit::Backspace => {
                let last = self.before.grapheme_indices(true).next_back();
                self.before.truncate(last.map_or(0, |(at, _)| at));
            }
            Edit::Return => *self = Line::default(),
        }
    }

    fn is(&self, prompt: &Prompt) -> bool {
        let (ours, theirs) = (self.before.as_str(), prompt.before.as_str());
        let same = ours == theirs
            || units(theirs) >= CUT && ours.ends_with(theirs)
            || self.cut && units(ours) >= ENOUGH && theirs.ends_with(ours);
        same && self.after == prompt.after
    }

    /// Pi says so too, a moment later.
    fn raw(&self) -> bool {
        let line = self.before.trim_start();
        let command =
            line.starts_with('!') || line.starts_with('/') && !line.contains(char::is_whitespace);
        let word = line.rsplit(char::is_whitespace).next().unwrap_or(line);
        let file = word.trim_start_matches(['(', '[', '{', '<', '`']);
        command && !self.cut || file.starts_with('@')
    }
}

impl Known {
    fn new(prompt: &Prompt) -> Known {
        let line = Line::of(prompt);
        Known {
            confirmed: line.clone(),
            unconfirmed: VecDeque::new(),
            line,
        }
    }

    fn edit(&mut self, edit: Edit) {
        self.line.edit(edit);
        self.unconfirmed.push_back(edit);
    }

    fn confirm(&mut self, prompt: &Prompt) -> bool {
        let mut line = self.confirmed.clone();
        let mut edits = self.unconfirmed.iter();
        let mut done = 0;
        while !line.is(prompt) {
            let Some(&edit) = edits.next() else {
                return false;
            };
            line.edit(edit);
            done += 1;
        }
        self.unconfirmed.drain(..done);
        self.confirmed = line;
        true
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The byte where UTF-16 offset `at` falls, unless it's past the end or inside a character.
fn byte(text: &str, at: usize) -> Option<usize> {
    let mut passed = 0;
    for (i, c) in text.char_indices() {
        if passed >= at {
            return (passed == at).then_some(i);
        }
        passed += c.len_utf16();
    }
    (passed == at).then_some(text.len())
}

impl Field {
    pub fn traits(&self) -> Traits {
        let Some(open) = &self.prompt else {
            return Traits::default();
        };
        let raw = open.heard.raw || open.known.as_ref().is_some_and(|k| k.line.raw());
        Traits {
            prompt: true,
            corrects: !raw,
        }
    }

    pub fn text(&self) -> String {
        let (before, after) = self.sides();
        [before, &self.marked, after].concat()
    }

    pub fn text_in(&self, range: Range<usize>) -> String {
        let units: Vec<u16> = self.text().encode_utf16().collect();
        let end = range.end.min(units.len());
        String::from_utf16_lossy(&units[range.start.min(end)..end])
    }

    pub fn len(&self) -> usize {
        units(&self.text())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn selection(&self) -> Range<usize> {
        self.selected.clone().unwrap_or_else(|| {
            let cursor = units(self.sides().0) + units(&self.marked);
            cursor..cursor
        })
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        let start = units(self.sides().0);
        (!self.marked.is_empty()).then(|| start..start + units(&self.marked))
    }

    /// Third-party keyboards select what they're about to delete.
    pub fn select(&mut self, range: Range<usize>) {
        let cursor = units(self.sides().0);
        let inside = !range.is_empty() && range.end <= cursor && self.marked.is_empty();
        self.selected = inside.then_some(range);
    }

    pub fn mark(&mut self, text: &str) {
        self.selected = None;
        text.clone_into(&mut self.marked);
    }

    /// The keys to type for text the keyboard inserts. Each answer goes to [`type_keys`] once.
    #[must_use]
    pub fn insert(&mut self, text: &str) -> String {
        self.marked.clear();
        if let Some(range) = self.selected.take() {
            return self.replace(range, text);
        }
        self.typed(text.to_owned())
    }

    #[must_use]
    pub fn unmark(&mut self) -> String {
        let text = std::mem::take(&mut self.marked);
        self.typed(text)
    }

    #[must_use]
    pub fn delete(&mut self) -> String {
        self.marked.clear();
        match self.selected.take() {
            Some(range) => self.replace(range, ""),
            None => self.typed(BACKSPACE.to_string()),
        }
    }

    /// Nothing is typed for a range that isn't all before the cursor: backspaces can't reach it.
    #[must_use]
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> String {
        self.selected = None;
        let before = self.sides().0;
        let (start, end) = match (byte(before, range.start), byte(before, range.end)) {
            (Some(start), Some(end)) if start <= end => (start, end),
            _ => return self.typed(String::new()),
        };
        let mut kept = before.len();
        let mut keys = String::new();
        for (at, _) in before.grapheme_indices(true).rev() {
            if kept <= start {
                break;
            }
            kept = at;
            keys.push(BACKSPACE);
        }
        keys.push_str(&before[kept..start.max(kept)]);
        keys.push_str(text);
        keys.push_str(&before[end..]);
        self.typed(keys)
    }

    fn sides(&self) -> (&str, &str) {
        let known = self.prompt.as_ref().and_then(|open| open.known.as_ref());
        known.map_or(("", ""), |k| (&k.line.before, &k.line.after))
    }

    fn typed(&mut self, keys: String) -> String {
        self.unsent += 1;
        for c in keys.chars() {
            let Some(known) = self.prompt.as_mut().and_then(|open| open.known.as_mut()) else {
                break;
            };
            match c {
                '\n' | '\r' => known.edit(Edit::Return),
                BACKSPACE | '\u{7f}' if !known.line.before.is_empty() => {
                    known.edit(Edit::Backspace);
                }
                c if c.is_control() => self.lose(),
                c => known.edit(Edit::Type(c)),
            }
        }
        keys
    }

    fn lose(&mut self) {
        if let Some(open) = &mut self.prompt {
            self.dropped |= open.known.take().is_some();
        }
    }

    /// Also whether to ask Pi for its text.
    fn hear(&mut self, seen: Option<Seen<'_>>, keyed: u64) -> (News, bool) {
        let strayed = std::mem::replace(&mut self.keyed, keyed) != keyed;
        let shown = self.text();
        let mut ask = false;
        let old = self.prompt.take();
        if let Some(seen) = seen {
            let old = old.filter(|o| o.address == seen.address && o.era == seen.era);
            let changed = old.as_ref().is_none_or(|o| o.heard != *seen.prompt);
            let stopped = seen.holding && old.as_ref().is_some_and(|o| !o.holding);
            // Letters on their way when the connection stopped may never arrive.
            let mut known = old
                .and_then(|o| o.known)
                .filter(|known| !stopped || known.unconfirmed.is_empty());
            if let Some(expected) = &mut known {
                if strayed || changed && !expected.confirm(seen.prompt) {
                    known = None;
                    ask = seen.answer != Answer::Awaited;
                }
            } else {
                match seen.answer {
                    Answer::Current => known = Some(Known::new(seen.prompt)),
                    Answer::Awaited => {}
                    Answer::Stale => ask = true,
                }
            }
            self.prompt = Some(Open {
                address: seen.address.to_owned(),
                era: seen.era,
                holding: seen.holding,
                heard: seen.prompt.clone(),
                known,
            });
        }
        let text = std::mem::take(&mut self.dropped) || shown != self.text();
        if text {
            self.selected = None;
        }
        let traits = self.traits();
        let news = News {
            traits: std::mem::replace(&mut self.traits, traits) != traits,
            text,
        };
        (news, ask)
    }
}

/// Types what a [`Field`] answered with.
pub fn type_keys(field: &RefCell<Field>, rt: &mut Runtime<State>, keys: &str) {
    let typed = session::type_plain(rt, keys);
    let mut field = field.borrow_mut();
    field.unsent = field.unsent.saturating_sub(1);
    match typed {
        Some(keys) => field.keyed += keys,
        None => field.lose(),
    }
}

/// Catches `field` up with Pi, once every key typed has gone to the terminal.
pub fn turn(field: &RefCell<Field>, rt: &mut Runtime<State>, keyboard: bool) -> News {
    let mut field = field.borrow_mut();
    if field.unsent > 0 || rt.has_pending_input() || !rt.state.window_active() {
        return News::default();
    }
    let focused = rt.presented_focus_key();
    let seen = rt.state.prompt(focused).filter(|_| keyboard);
    let (news, ask) = field.hear(seen, rt.state.keyed());
    if ask {
        rt.state.ask_prompt();
    }
    news
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use base64::Engine;
    use herdr_frontend::link::{Fake, Out};
    use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile, Modifier};
    use herdr_frontend::{app, fixtures};
    use herdr_proto::types::Foreground;
    use rune::{Env, Key};
    use serde_json::json;

    use super::*;

    const PI: &str = "t1";
    const SHELL: &str = "t2";
    const PID: i32 = 42;

    /// A Pi whose connection takes `lag` frames each way.
    struct Phone {
        rt: Runtime<State>,
        fake: Fake,
        field: RefCell<Field>,
        lag: usize,
        now: usize,
        seen: usize,
        up: VecDeque<(usize, Out)>,
        down: VecDeque<(usize, Vec<u8>)>,
        before: String,
        after: String,
        focus: bool,
        raw: bool,
        fullscreen: bool,
        /// Where the next click puts the cursor.
        clicked: Option<(String, String)>,
        /// Whether ctrl-z or /quit left the terminal to the shell, and what the shell got.
        suspended: bool,
        left: String,
        /// Whether a menu is open, which escape closes.
        menu: bool,
        quitting: bool,
        /// Frames between one key and the next.
        slow: usize,
        ack: u32,
        questions: usize,
        shell: Vec<u8>,
        news: Vec<News>,
    }

    fn running(address: &str, pid: i32) -> herdr_proto::Terminal {
        herdr_proto::Terminal {
            foreground: Some(Foreground {
                pid,
                ..Default::default()
            }),
            ..fixtures::terminal(address, 80, 24)
        }
    }

    impl Phone {
        fn new(lag: usize) -> Phone {
            let panes = vec![fixtures::pane("pn-1", PI), fixtures::pane("pn-2", SHELL)];
            let tab = fixtures::tab("tb", "tab", fixtures::split("tb", "row", panes));
            let doc = json!({"spaces": [
                {"id": "sp", "name": "space", "folder": "/tmp", "tabs": [tab]},
            ]});
            let fake = Fake::new(doc, vec![running(PI, PID), running(SHELL, 7)]);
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
            let mut phone = Phone {
                rt,
                fake,
                field: RefCell::default(),
                lag,
                now: 0,
                seen: 0,
                up: VecDeque::new(),
                down: VecDeque::new(),
                before: String::new(),
                after: String::new(),
                focus: true,
                raw: false,
                fullscreen: true,
                clicked: None,
                suspended: false,
                left: String::new(),
                menu: false,
                quitting: false,
                slow: 0,
                ack: 0,
                questions: 0,
                shell: Vec::new(),
                news: Vec::new(),
            };
            phone.focus(PI);
            phone.wait();
            phone.news.clear();
            phone
        }

        fn focus(&mut self, address: &str) {
            let pane = self.rt.state.model.world().pane_of(address).unwrap();
            let action = model::Action::FocusPane(pane.to_owned());
            self.rt.state.step(0.0, action);
        }

        fn frame(&mut self) {
            self.now += 1;
            self.rt.invalidate();
            self.rt.frame(1.0 / 60.0);
            let news = turn(&self.field, &mut self.rt, true);
            if news != News::default() {
                self.news.push(news);
            }
            self.rt.state.settle();
            let sent = self.fake.core().sent[self.seen..].to_vec();
            self.seen += sent.len();
            for (address, out) in sent {
                match out {
                    out if address == PI => self.up.push_back((self.now + self.lag, out)),
                    Out::Input(bytes) => self.shell.extend(bytes),
                    Out::Automatic(bytes) => panic!("asked a shell: {bytes:?}"),
                    _ => {}
                }
            }
            while let Some((_, out)) = self.up.pop_front_if(|(due, _)| *due <= self.now) {
                self.pi_hears(out);
            }
            while let Some((_, bytes)) = self.down.pop_front_if(|(due, _)| *due <= self.now) {
                self.fake.output(PI, &bytes);
            }
        }

        fn wait(&mut self) {
            for _ in 0..8 * self.lag + 80 {
                self.frame();
            }
        }

        fn pi_hears(&mut self, out: Out) {
            if self.suspended {
                if let Out::Input(bytes) | Out::Automatic(bytes) = out {
                    self.left.push_str(&String::from_utf8(bytes).unwrap());
                }
                return;
            }
            if let Out::Input(bytes) = &out
                && let Some(at) = bytes.windows(7).position(|w| w == b"\x1b]7173;")
            {
                let (key, question) = bytes.split_at(at);
                self.pi_hears(Out::Input(key.to_vec()));
                if !self.suspended {
                    self.pi_hears(Out::Automatic(question.to_vec()));
                }
                return;
            }
            match out {
                Out::Input(bytes) if bytes.starts_with(b"\x1b[<") => {
                    if let Some((before, after)) = self.clicked.take() {
                        (self.before, self.after) = (before, after);
                    }
                }
                Out::Input(bytes) if self.menu => {
                    if !matches!(bytes.as_slice(), b"\x1b" | b"\x1b[27u") {
                        return;
                    }
                    self.menu = false;
                    self.focus = true;
                }
                Out::Input(bytes) if bytes.starts_with(b"\x1b") => return,
                Out::Input(bytes) if bytes == b"\x03" => {
                    if self.quitting {
                        self.suspended = true;
                        self.focus = false;
                    }
                    self.quitting = true;
                    self.before.clear();
                }
                Out::Input(bytes) if bytes == b"\x1a" => {
                    self.suspended = true;
                    self.focus = false;
                }
                Out::Input(bytes) => {
                    for c in String::from_utf8(bytes).unwrap().chars() {
                        match c {
                            '\u{7f}' => {
                                let last = self.before.grapheme_indices(true).next_back();
                                self.before.truncate(last.map_or(0, |(at, _)| at));
                            }
                            '\r' if self.before == "/settings" => {
                                self.menu = true;
                                self.focus = false;
                                self.before = "draft".into();
                            }
                            '\r' if self.before == "/quit" => {
                                self.suspended = true;
                                self.focus = false;
                            }
                            '\r' => {
                                self.before.clear();
                                self.after.clear();
                            }
                            c if c.is_control() => {}
                            c => self.before.push(c),
                        }
                    }
                }
                Out::Automatic(bytes) => {
                    let question = String::from_utf8(bytes).unwrap();
                    let n = question.strip_prefix("\x1b]7173;?").unwrap();
                    self.ack = n.strip_suffix("\x1b\\").unwrap().parse().unwrap();
                    self.questions += 1;
                }
                Out::Focus(true) if self.fullscreen => {}
                _ => return,
            }
            self.pi_says();
        }

        fn pi_says(&mut self) {
            let b64 = |text: &[u16]| {
                let text = String::from_utf16_lossy(text).replace('\u{fffd}', "");
                base64::engine::general_purpose::STANDARD.encode(text)
            };
            let before: Vec<u16> = self.before.encode_utf16().collect();
            let after: Vec<u16> = self.after.encode_utf16().collect();
            let message = match self.focus {
                true => format!(
                    "\x1b]7173;pid={PID}:focus=1:ack={}:raw={}:before={}:after={}\x1b\\",
                    self.ack,
                    u8::from(self.raw),
                    b64(&before[before.len().saturating_sub(256)..]),
                    b64(&after[..after.len().min(256)]),
                ),
                false => format!("\x1b]7173;pid={PID}:focus=0:ack={}\x1b\\", self.ack),
            };
            self.down
                .push_back((self.now + self.lag, message.into_bytes()));
        }

        fn pi_has(&mut self, before: &str, after: &str) {
            self.before = before.into();
            self.after = after.into();
            self.pi_says();
            self.wait();
        }

        fn does(&mut self, act: impl FnOnce(&mut Field) -> String) {
            let keys = act(&mut self.field.borrow_mut());
            type_keys(&self.field, &mut self.rt, &keys);
            self.frame();
        }

        fn types(&mut self, text: &str) {
            for c in text.chars() {
                self.does(|field| field.insert(&c.to_string()));
                self.pause();
            }
        }

        fn ctrl(&mut self, key: char) {
            self.rt.key(rune::KeyEvent {
                key: Key::Text(key.into()),
                mods: rune::Mods {
                    ctrl: true,
                    ..Default::default()
                },
            });
            self.frame();
            self.pause();
        }

        fn escape(&mut self) {
            self.rt.key(rune::KeyEvent {
                key: Key::Escape,
                mods: Default::default(),
            });
            self.frame();
        }

        /// The connection stops for this long, then is quick again.
        fn stall(&mut self, frames: usize) {
            let lag = std::mem::replace(&mut self.lag, frames);
            self.ctrl('a');
            self.lag = lag;
        }

        fn frames_until(&mut self, text: &str) -> usize {
            (0..600)
                .take_while(|_| {
                    self.frame();
                    self.text() != text
                })
                .count()
        }

        /// What's typed is held from here on.
        fn stops_answering(&mut self) {
            self.fake.wait(true);
            self.frame();
        }

        /// The connection is replaced, and what was on its way is lost.
        fn reconnects(&mut self) {
            self.up.clear();
            self.down.clear();
            self.fake.drop_connection();
        }

        fn pause(&mut self) {
            (0..self.slow).for_each(|_| self.frame());
        }

        /// As a keyboard corrects: the word before the cursor in the text it's shown.
        fn corrects(&mut self, wrong: &str, right: &str) {
            let cursor = self.field.borrow().selection().start;
            let word = cursor - units(wrong)..cursor;
            assert_eq!(self.field.borrow().text_in(word.clone()), wrong);
            self.does(|field| field.replace(word, right));
        }

        fn traits(&self) -> (bool, bool) {
            let Traits { prompt, corrects } = self.field.borrow().traits();
            (prompt, corrects)
        }

        fn text(&self) -> String {
            self.field.borrow().text()
        }
    }

    const CORRECTS: (bool, bool) = (true, true);
    const RAW: (bool, bool) = (true, false);
    const OFF: (bool, bool) = (false, false);

    #[test]
    fn corrections_typed_fast_over_a_slow_connection_change_the_right_letters() {
        let mut phone = Phone::new(60);
        for _ in 0..3 {
            phone.types("fix teh");
            phone.corrects("teh", "the");
            phone.types(" bug adn");
            phone.corrects("adn", "and");
            phone.types(" ");
        }
        assert_eq!(phone.before, "", "Pi has none of it yet");
        assert_eq!(phone.text(), "fix the bug and ".repeat(3));
        phone.wait();
        assert_eq!(phone.before, "fix the bug and ".repeat(3));
        assert_eq!(phone.text(), phone.before);
        assert_eq!(
            phone.news,
            [],
            "the keyboard hears nothing while they match"
        );
    }

    #[test]
    fn a_message_sent_on_a_slow_connection_leaves_the_next_one_to_correct() {
        let mut phone = Phone::new(60);
        phone.types("yes\nteh");
        phone.corrects("teh", "the");
        phone.wait();
        assert_eq!(phone.before, "the");
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_shell_corrects_nothing_and_types_as_ever() {
        let mut phone = Phone::new(2);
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
    fn a_menu_in_pi_corrects_nothing() {
        let mut phone = Phone::new(2);
        phone.pi_has("hi", "");
        phone.focus = false;
        phone.pi_has("hi", "");
        assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
        phone.focus = true;
        phone.pi_has("hi", "");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, "hi".into()));
    }

    #[test]
    fn the_shell_pi_leaves_when_it_crashes_corrects_nothing_and_is_asked_nothing() {
        let mut phone = Phone::new(2);
        phone.pi_has("hi", "");
        let questions = phone.questions;
        phone.fake.update(running(PI, 7));
        phone.wait();
        assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
        phone.types("ls\n");
        phone.fake.output(PI, b"\x1b[!p");
        phone.wait();
        assert_eq!(phone.questions, questions);
    }

    #[test]
    fn text_pi_changed_itself_is_hidden_until_pi_answers_with_nothing_typed_since() {
        let mut phone = Phone::new(20);
        phone.types("teh");
        phone.wait();
        phone.before = "from history".into();
        phone.pi_says();
        phone.types("a");
        assert_eq!(phone.text(), "teha", "Pi's change hasn't arrived");
        let hidden = phone.frames_until("");
        assert!(hidden < 60, "{hidden} frames");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, String::new()));
        for _ in 0..50 {
            phone.types("b");
            assert_eq!(phone.text(), "");
        }
        phone.wait();
        assert_eq!(phone.before, format!("from historya{}", "b".repeat(50)));
        assert_eq!(phone.text(), phone.before);
        let text = News {
            traits: false,
            text: true,
        };
        assert_eq!(phone.news, [text, text]);
    }

    #[test]
    fn a_correction_for_text_thats_gone_types_nothing() {
        let mut phone = Phone::new(20);
        phone.types("say teh");
        phone.wait();
        phone.rt.key(rune::KeyEvent {
            key: Key::Left,
            mods: Default::default(),
        });
        phone.frame();
        assert_eq!(phone.text(), "", "the arrow moved Pi's cursor");
        phone.does(|field| field.replace(4..7, "the"));
        phone.wait();
        assert_eq!(phone.before, "say teh");
    }

    #[test]
    fn a_letter_horde_takes_for_itself_isnt_in_pis_text() {
        let mut phone = Phone::new(20);
        phone.types("say ");
        phone.wait();
        phone.rt.state.mobile_tap_modifier(Modifier::Prefix, 0.0);
        phone.types("z");
        assert_eq!(phone.text(), "");
        phone.wait();
        phone.types("teh");
        phone.corrects("teh", "the");
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), ("say the", "say the"));
    }

    #[test]
    fn a_command_or_a_file_is_never_corrected() {
        let mut phone = Phone::new(20);
        phone.types("/");
        assert_eq!(phone.traits(), RAW, "before Pi says so");
        phone.types("mdoel x");
        assert_eq!(phone.traits(), CORRECTS);
        phone.types(" @");
        assert_eq!(phone.traits(), RAW);
        phone.types("src and/or");
        assert_eq!(phone.traits(), CORRECTS);
        phone.types("\n!gti status");
        assert_eq!(phone.traits(), RAW);
        phone.raw = true;
        phone.pi_has("anything", "");
        assert_eq!(phone.traits(), RAW, "Pi says so");
    }

    #[test]
    fn after_a_reconnect_horde_has_pis_prompt_again() {
        for fullscreen in [true, false] {
            let mut phone = Phone::new(5);
            phone.fullscreen = fullscreen;
            phone.types("draft");
            phone.wait();
            phone.fake.drop_connection();
            phone.frame();
            phone.frame();
            assert_eq!(phone.text(), "");
            phone.wait();
            assert_eq!((phone.traits(), phone.text()), (CORRECTS, "draft".into()));
        }
    }

    #[test]
    fn a_repaint_that_left_pis_messages_out_makes_horde_ask() {
        let mut phone = Phone::new(5);
        phone.types("draft");
        phone.wait();
        phone.before.push_str(" more");
        phone.fake.output(PI, b"\x1b[!p");
        phone.frame();
        phone.frame();
        assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
        phone.wait();
        assert_eq!(phone.traits(), CORRECTS);
        assert_eq!(phone.text(), "draft more");
    }

    #[test]
    fn pi_is_asked_nothing_while_its_prompt_has_no_focus() {
        let mut phone = Phone::new(2);
        phone.focus = false;
        phone.pi_has("draft", "");
        let questions = phone.questions;
        phone.focus(SHELL);
        phone.wait();
        phone.focus(PI);
        phone.wait();
        phone.fake.output(PI, b"\x1b[!p");
        phone.wait();
        phone.focus(SHELL);
        phone.wait();
        phone.focus(PI);
        phone.wait();
        assert_eq!(phone.questions, questions);
        phone.focus = true;
        phone.pi_has("draft", "");
        assert_eq!((phone.traits(), phone.text()), (CORRECTS, "draft".into()));
    }

    #[test]
    fn the_shell_pi_leaves_gets_only_whats_typed() {
        let leaving = [
            ("z", ""),
            ("cz", ""),
            ("aez", ""),
            ("e", "/quit\n"),
            ("", "/quit\n"),
            ("", "hi\n/quit\n"),
            ("ccc", ""),
        ];
        for (lag, gap) in [(1, 0), (20, 7)] {
            for (ctrl, typed) in leaving {
                let mut phone = Phone::new(lag);
                phone.slow = gap;
                let draft = if typed.is_empty() { "draft" } else { "" };
                phone.pi_has(draft, "");
                ctrl.chars().for_each(|key| phone.ctrl(key));
                phone.types(typed);
                phone.types("ls\npwd\n");
                phone.wait();
                let case = format!("ctrl {ctrl:?}, {typed:?}, lag {lag}, gap {gap}");
                let left = phone.left.trim_start_matches('\u{3}');
                assert_eq!(left, "ls\rpwd\r", "{case}");
                assert_eq!(phone.traits(), OFF, "{case}");
                phone.suspended = false;
                phone.focus = true;
                phone.pi_has("draft", "");
                let shown = (phone.traits(), phone.text());
                assert_eq!(shown, (CORRECTS, "draft".into()), "{case}");
            }
        }
    }

    #[test]
    fn ctrl_z_right_after_a_menu_closes_leaves_the_shell_only_whats_typed() {
        for lag in [1, 20, 60] {
            let mut phone = Phone::new(lag);
            phone.focus = false;
            phone.pi_has("draft", "");
            phone.menu = true;
            phone.escape();
            phone.ctrl('z');
            phone.types("ls\n");
            phone.wait();
            assert_eq!(phone.left, "ls\r", "lag {lag}");
        }
    }

    #[test]
    fn after_a_stall_and_a_menu_the_text_is_back_at_once() {
        for keyed_in_the_stall in [false, true] {
            let mut phone = Phone::new(2);
            phone.stall(900);
            if keyed_in_the_stall {
                phone.ctrl('e');
            }
            (0..900).for_each(|_| phone.frame());
            phone.types("/settings\n");
            for _ in 0..5 {
                (0..60).for_each(|_| phone.frame());
                phone.types("\n");
            }
            assert!(phone.menu);
            phone.escape();
            let frames = phone.frames_until("draft");
            let most = if keyed_in_the_stall { 270 } else { 60 };
            assert!(frames < most, "{keyed_in_the_stall}: {frames} frames");
        }
    }

    #[test]
    fn after_a_stall_the_keys_typed_then_dont_hide_the_text_for_long() {
        let mut phone = Phone::new(2);
        phone.pi_has("draft", "");
        phone.stall(900);
        for _ in 0..20 {
            phone.ctrl('e');
            (0..60).for_each(|_| phone.frame());
        }
        let frames = phone.frames_until("draft");
        assert!(frames < 270, "{frames} frames");
    }

    #[test]
    fn ctrl_z_typed_in_a_stall_leaves_the_shell_only_whats_typed() {
        let mut phone = Phone::new(2);
        phone.pi_has("draft", "");
        phone.stall(300);
        phone.ctrl('z');
        phone.types("ls\n");
        (0..600).for_each(|_| phone.frame());
        assert_eq!(phone.left, "ls\r");
    }

    #[test]
    fn ctrl_z_a_while_after_another_key_on_a_very_slow_connection_leaks_nothing() {
        let mut phone = Phone::new(150);
        phone.pi_has("draft", "");
        phone.ctrl('a');
        phone.wait();
        phone.ctrl('a');
        (0..120).for_each(|_| phone.frame());
        phone.ctrl('z');
        phone.types("ls\n");
        phone.wait();
        assert_eq!(phone.left, "ls\r");
    }

    #[test]
    fn keys_held_down_leave_the_text_to_correct_once_they_stop() {
        for lag in [1, 20, 60] {
            let mut phone = Phone::new(lag);
            phone.pi_has("draft", "");
            (0..30).for_each(|_| phone.ctrl('a'));
            assert_eq!(phone.text(), "");
            let asked = |phone: &Phone| {
                let sent = phone.fake.sent_to(PI);
                sent.iter()
                    .filter(|out| matches!(out, Out::Automatic(_)))
                    .count()
            };
            let before = asked(&phone);
            let mut woken = None;
            for _ in 0..600 {
                if asked(&phone) != before {
                    break;
                }
                woken = phone.rt.wake_deadline();
                phone.frame();
            }
            assert_ne!(asked(&phone), before, "lag {lag}: never asks");
            let now = phone.now as f64 / 60.0;
            let woken = woken.expect("a wake to ask at");
            assert!(
                (woken - now).abs() < 0.05,
                "wakes at {woken}, asks at {now}"
            );
            phone.wait();
            assert_eq!(phone.text(), "draft", "lag {lag}");
        }
    }

    #[test]
    fn corrections_held_for_a_connection_that_comes_back_change_the_right_letters() {
        for lag in [2, 60] {
            let mut phone = Phone::new(lag);
            phone.types("fix teh");
            phone.wait();
            phone.stops_answering();
            phone.corrects("teh", "the");
            phone.types(" bug adn");
            phone.wait();
            assert_eq!(phone.before, "fix teh", "lag {lag}");
            phone.corrects("adn", "and");
            assert_eq!(phone.text(), "fix the bug and", "lag {lag}");
            phone.fake.wait(false);
            phone.types(" teh");
            phone.corrects("teh", "the");
            phone.wait();
            assert_eq!(phone.before, "fix the bug and the", "lag {lag}");
            assert_eq!(phone.text(), phone.before, "lag {lag}");
            assert_eq!(phone.news, [], "lag {lag}");
        }
    }

    #[test]
    fn letters_on_their_way_when_the_connection_stops_arent_corrected_until_pi_has_them() {
        for (goes_quiet, reconnects) in [(true, true), (true, false), (false, true)] {
            let mut phone = Phone::new(20);
            phone.pi_has("please say ", "");
            phone.types("te");
            let case = format!("goes quiet {goes_quiet}, reconnects {reconnects}");
            assert_eq!(phone.text(), "please say te", "{case}");
            if reconnects {
                phone.up.clear();
            }
            if goes_quiet {
                phone.stops_answering();
            } else {
                phone.fake.core().hold_attaches = true;
                phone.reconnects();
                (0..3).for_each(|_| phone.frame());
            }
            phone.types("h");
            assert_eq!(phone.text(), "", "{case}");
            phone.types(" now");
            phone.wait();
            assert_eq!(phone.text(), "", "{case}");
            match (goes_quiet, reconnects) {
                (true, true) => phone.reconnects(),
                (true, false) => phone.fake.wait(false),
                (false, _) => phone.fake.core().finish_attaches(),
            }
            phone.wait();
            let arrived = if reconnects { "h now" } else { "teh now" };
            let arrived = format!("please say {arrived}");
            assert_eq!(phone.before, arrived, "{case}");
            assert_eq!(
                (phone.traits(), phone.text()),
                (CORRECTS, arrived),
                "{case}"
            );
        }
    }

    #[test]
    fn letters_held_through_a_reconnect_are_shown_once_pi_has_them() {
        for fullscreen in [true, false] {
            for ctrl in ["", "e", "ee"] {
                let mut phone = Phone::new(20);
                phone.fullscreen = fullscreen;
                phone.pi_has("draft", "");
                phone.types(" lost");
                phone.stops_answering();
                phone.up.clear();
                phone.types(" kept");
                ctrl.chars().for_each(|key| phone.ctrl(key));
                phone.wait();
                phone.reconnects();
                let case = format!("fullscreen {fullscreen}, ctrl {ctrl:?}");
                (0..3).for_each(|_| phone.frame());
                for _ in 0..600 {
                    phone.frame();
                    let text = phone.text();
                    assert!(
                        ["", "draft kept"].contains(&text.as_str()),
                        "{case}: {text:?}"
                    );
                }
                assert_eq!(phone.before, "draft kept", "{case}");
                let shown = (phone.traits(), phone.text());
                assert_eq!(shown, (CORRECTS, "draft kept".into()), "{case}");
                phone.types(" teh");
                phone.corrects("teh", "the");
                phone.wait();
                assert_eq!(phone.before, "draft kept the", "{case}");
            }
        }
    }

    #[test]
    fn ctrl_z_held_for_the_connection_leaves_the_shell_only_whats_typed() {
        for lag in [2, 60] {
            for reconnects in [false, true] {
                for (before, held) in [("", "z"), ("", "aez"), ("a", "z"), ("a", "ez")] {
                    let mut phone = Phone::new(lag);
                    phone.pi_has("draft", "");
                    before.chars().for_each(|key| phone.ctrl(key));
                    phone.stops_answering();
                    held.chars().for_each(|key| phone.ctrl(key));
                    phone.types("ls\n");
                    phone.wait();
                    assert!(!phone.suspended);
                    if reconnects {
                        phone.reconnects();
                    } else {
                        phone.fake.wait(false);
                    }
                    phone.types("pwd\n");
                    phone.wait();
                    let case = format!("lag {lag}, {reconnects}, {before:?} {held:?}");
                    assert_eq!(phone.left, "ls\rpwd\r", "{case}");
                }
            }
        }
    }

    #[test]
    fn a_question_held_for_a_pi_that_crashed_meanwhile_never_reaches_its_shell() {
        for reconnects in [false, true] {
            let mut phone = Phone::new(2);
            phone.pi_has("draft", "");
            phone.stops_answering();
            phone.ctrl('a');
            phone.types("ls\n");
            phone.suspended = true;
            phone.fake.update(running(PI, 7));
            phone.wait();
            if reconnects {
                phone.reconnects();
            } else {
                phone.fake.wait(false);
            }
            phone.wait();
            assert_eq!(phone.left, "\u{1}ls\r", "{reconnects}");
        }
    }

    #[test]
    fn letters_typed_while_pi_owes_an_answer_send_no_more_questions() {
        let mut phone = Phone::new(20);
        phone.pi_has("draft", "");
        let questions = phone.questions;
        phone.ctrl('a');
        phone.types(" and more");
        assert_eq!(phone.questions, questions);
        phone.wait();
        assert_eq!(phone.questions, questions + 2);
        assert_eq!(phone.text(), "draft and more");
    }

    #[test]
    fn a_question_lost_with_the_connection_doesnt_stop_the_next() {
        for fullscreen in [true, false] {
            let mut phone = Phone::new(20);
            phone.fullscreen = fullscreen;
            phone.pi_has("draft", "");
            phone.ctrl('a');
            phone.up.clear();
            phone.fake.drop_connection();
            phone.wait();
            assert_eq!(phone.text(), "draft");
            phone.ctrl('a');
            phone.up.clear();
            phone.fake.output(PI, b"\x1b[!p");
            phone.wait();
            assert_eq!(phone.text(), "draft");
        }
    }

    #[test]
    fn a_tap_that_moves_pis_cursor_hides_the_text_until_pi_answers() {
        let mut phone = Phone::new(20);
        phone.fake.output(PI, b"\x1b[?1000h\x1b[?1006h");
        phone.pi_has("fix bug", "");
        assert_eq!(phone.text(), "fix bug");
        phone.clicked = Some(("fix ".into(), "bug".into()));
        let pane = phone.rt.state.model.focused_pane().unwrap();
        let (x, y) = phone
            .rt
            .find(&herdr_frontend::state::pane_key(&pane))
            .unwrap();
        phone.rt.state.mobile_finger(true);
        phone.rt.touch(1, rune::TouchPhase::Started, x, y, 0.0);
        phone.rt.touch(1, rune::TouchPhase::Ended, x, y, 0.05);
        phone.frame();
        assert_eq!(phone.text(), "");
        phone.types("teh");
        assert_eq!(phone.text(), "");
        phone.wait();
        assert!(phone.clicked.is_none(), "Pi heard the tap");
        assert_eq!(phone.text(), "fix tehbug");
        phone.corrects("teh", "the ");
        phone.wait();
        assert_eq!((&*phone.before, &*phone.after), ("fix the ", "bug"));
    }

    #[test]
    fn a_keyboard_that_deletes_by_selecting_deletes_what_it_selected() {
        let mut phone = Phone::new(20);
        phone.types("teh ");
        for _ in 0..4 {
            phone.does(|field| {
                let end = field.selection().end;
                field.select(end - 1..end);
                field.delete()
            });
        }
        phone.types("the ");
        phone.does(|field| {
            field.select(0..3);
            field.insert("a")
        });
        phone.wait();
        assert_eq!(phone.before, "a ");
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_correction_undone_with_backspace_puts_back_what_was_typed() {
        let mut phone = Phone::new(20);
        phone.types("say teh");
        phone.corrects("teh", "the");
        phone.types(" ");
        for _ in 0..4 {
            phone.does(Field::delete);
        }
        phone.does(|field| field.insert("teh "));
        phone.wait();
        assert_eq!(
            (phone.before.as_str(), &*phone.text()),
            ("say teh ", "say teh ")
        );
        assert_eq!(phone.news, []);
    }

    #[test]
    fn in_the_middle_of_a_line_whats_after_the_cursor_stays() {
        let mut phone = Phone::new(20);
        phone.pi_has("say ", " now");
        phone.news.clear();
        phone.types("teh");
        assert_eq!(phone.text(), "say teh now");
        phone.corrects("teh", "the");
        phone.does(|field| field.replace(4..11, "gone"));
        phone.wait();
        assert_eq!((&*phone.before, &*phone.after), ("say the", " now"));
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_backspace_takes_a_whole_emoji() {
        let mut phone = Phone::new(20);
        phone.types("👩‍👩‍👧é teh");
        phone.corrects("teh", "the");
        for _ in 0..5 {
            phone.does(Field::delete);
        }
        assert_eq!(phone.text(), "👩‍👩‍👧");
        phone.does(Field::delete);
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), ("", ""));
        assert_eq!(phone.news, []);
    }

    #[test]
    fn a_line_longer_than_pi_sends_is_corrected_at_its_end() {
        let mut phone = Phone::new(20);
        for long in ["🎉word ".repeat(60), "🎉".repeat(200)] {
            for end in ["", "a", "ab"] {
                let long = format!("{long}{end} ");
                phone.pi_has(&long, "");
                phone.news.clear();
                phone.does(Field::delete);
                phone.types(" teh");
                phone.corrects("teh", "the");
                phone.wait();
                assert_eq!(phone.before, format!("{long}the"));
                assert_eq!(phone.news, []);
            }
        }
    }

    #[test]
    fn a_backspace_that_joins_lines_hides_the_text_until_pi_answers() {
        let mut phone = Phone::new(20);
        phone.pi_has("", "rest");
        phone.news.clear();
        phone.does(Field::delete);
        assert_eq!(phone.text(), "");
        let text = News {
            traits: false,
            text: true,
        };
        assert_eq!(phone.news, [text]);
    }

    #[test]
    fn text_an_input_method_is_composing_is_typed_once_its_done() {
        let mut phone = Phone::new(5);
        phone.types("a");
        phone.field.borrow_mut().mark("に");
        phone.field.borrow_mut().mark("にほ");
        assert_eq!(phone.text(), "aにほ");
        assert_eq!(phone.field.borrow().marked(), Some(1..3));
        assert_eq!(phone.field.borrow().selection(), 3..3);
        phone.does(|field| field.insert("日本"));
        phone.field.borrow_mut().mark("x");
        phone.does(Field::unmark);
        phone.wait();
        assert_eq!((&*phone.before, &*phone.text()), ("a日本x", "a日本x"));
    }
}
