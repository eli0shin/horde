use std::collections::VecDeque;

use herdr_frontend::link::Out;
use herdr_proto::types::Foreground;
use rune::{Key, KeyEvent};
use terminal::{Prompt, Snapshot};

use super::*;

/// What a program's terminal prints.
#[derive(Clone, Debug)]
pub enum Said {
    Prompt(Prompt),
    /// A repaint that leaves out what the program said of its prompt.
    Repaint,
    Screen(Vec<u8>),
}

/// Horde, as far as Pi and the keyboard can tell.
pub trait Horde {
    fn start() -> Self;
    /// What the keyboard did.
    fn enter(&mut self, field: &RefCell<Field>, typed: Typed);
    fn key(&mut self, ev: KeyEvent);
    /// Shift on the key bar, for the next key.
    fn shift(&mut self);
    fn paste(&mut self, text: &str);
    fn taps(&mut self);
    fn focus(&mut self, address: &str);
    /// Whether the app is in front.
    fn active(&mut self, active: bool);
    fn frame(&mut self);
    fn turn(&mut self, field: &RefCell<Field>, keyboard: bool) -> News;
    /// What went to each terminal in this frame.
    fn sends(&mut self) -> Vec<(String, Out)>;
    fn says(&mut self, address: &str, said: Said);
    /// Whether the connection has stopped answering.
    fn waits(&mut self, waits: bool);
    /// The connection is replaced.
    fn drops(&mut self);
    /// Whether the new connection has yet to give the terminals back.
    fn holds_attaches(&mut self, holds: bool);
    /// Another program has Pi's terminal.
    fn runs(&mut self, pid: i32);
    fn cols(&self) -> usize;
    fn shown(&self) -> &Snapshot;
    fn drawn(&self) -> &Snapshot;
}

/// A Pi whose connection to Horde takes `lag` frames each way.
pub struct Rig<H> {
    pub horde: H,
    pub field: RefCell<Field>,
    pub lag: usize,
    pub now: usize,
    pub up: VecDeque<(usize, Out)>,
    pub down: VecDeque<(usize, Said)>,
    /// Everything that has gone to Pi's terminal.
    pub sent: Vec<Out>,
    pub before: String,
    pub after: String,
    /// Whether Pi says what's on the other lines too. `before` and `after` have only the cursor's
    /// when it doesn't.
    pub lines: bool,
    pub focus: bool,
    pub raw: bool,
    pub fullscreen: bool,
    /// Where the next click puts the cursor.
    pub clicked: Option<(String, String)>,
    /// Whether ctrl-z or /quit left the terminal to the shell, and what the shell got.
    pub suspended: bool,
    pub left: String,
    /// Whether a menu is open, which escape closes.
    pub menu: bool,
    quitting: bool,
    /// What the next Return makes of the prompt by picking from a file menu.
    pub picks: Option<String>,
    /// Frames between one key and the next.
    pub slow: usize,
    ack: u32,
    /// What Return has sent, one after another.
    pub messages: Vec<String>,
    pub questions: usize,
    pub shell: Vec<u8>,
    pub news: Vec<News>,
    /// Whether Pi draws its prompt too, after it says what's in it.
    pub draws: bool,
    /// Whether the on-screen keyboard is up.
    on_screen: bool,
    /// How often the core sends the screen in place of what the phone is behind on.
    pub repaints_every: Option<usize>,
}

pub fn running(address: &str, pid: i32) -> herdr_proto::Terminal {
    herdr_proto::Terminal {
        foreground: Some(Foreground {
            pid,
            ..Default::default()
        }),
        ..fixtures::terminal(address, 80, 24)
    }
}

pub fn press<H: Horde>(phone: &mut Rig<H>, key: Key) {
    phone.horde.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    phone.frame();
}

impl<H: Horde> Rig<H> {
    pub fn new(lag: usize) -> Rig<H> {
        Rig::with(lag, true)
    }

    pub fn with(lag: usize, on_screen: bool) -> Rig<H> {
        let mut phone = Rig {
            horde: H::start(),
            field: RefCell::default(),
            lag,
            now: 0,
            up: VecDeque::new(),
            down: VecDeque::new(),
            sent: Vec::new(),
            before: String::new(),
            after: String::new(),
            lines: false,
            focus: true,
            raw: false,
            fullscreen: true,
            clicked: None,
            suspended: false,
            left: String::new(),
            menu: false,
            quitting: false,
            picks: None,
            slow: 0,
            ack: 0,
            messages: Vec::new(),
            questions: 0,
            shell: Vec::new(),
            news: Vec::new(),
            draws: false,
            on_screen,
            repaints_every: None,
        };
        phone.focus(PI);
        phone.wait();
        phone.news.clear();
        phone
    }

    pub fn focus(&mut self, address: &str) {
        self.horde.focus(address);
    }

    pub fn frame(&mut self) {
        self.now += 1;
        self.horde.frame();
        let news = self.horde.turn(&self.field, self.on_screen);
        if news != News::default() {
            self.news.push(news);
        }
        for (address, out) in self.horde.sends() {
            match out {
                out if address == PI => {
                    self.sent.push(out.clone());
                    self.up.push_back((self.now + self.lag, out));
                }
                Out::Automatic(_) | Out::Focus(true) if address == OTHER => {
                    let prompt = Prompt {
                        pid: OTHER_PID,
                        focus: true,
                        ..Default::default()
                    };
                    self.horde.says(OTHER, Said::Prompt(prompt));
                }
                Out::Input(bytes) => self.shell.extend(bytes),
                Out::Automatic(bytes) => panic!("asked a shell: {bytes:?}"),
                _ => {}
            }
        }
        if self
            .repaints_every
            .is_some_and(|n| self.now.is_multiple_of(n))
        {
            self.repaints();
        }
        while let Some((_, out)) = self.up.pop_front_if(|(due, _)| *due <= self.now) {
            self.pi_hears(out);
        }
        while let Some((_, said)) = self.down.pop_front_if(|(due, _)| *due <= self.now) {
            self.horde.says(PI, said);
        }
    }

    pub fn frames(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.frame());
    }

    pub fn wait(&mut self) {
        self.frames(8 * self.lag + 80);
    }

    pub fn pi_hears(&mut self, out: Out) {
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
            let end = question.windows(2).position(|w| w == b"\x1b\\").unwrap() + 2;
            let (question, escape) = question.split_at(end);
            self.pi_hears(Out::Input(key.to_vec()));
            if !self.suspended {
                self.pi_hears(Out::Automatic(question.to_vec()));
            }
            if !escape.is_empty() {
                self.pi_hears(Out::Input(escape.to_vec()));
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
            Out::Input(bytes) if SHIFT_RETURN.contains(&bytes.as_slice()) => match self.lines {
                true => self.before.push('\n'),
                false => self.before.clear(),
            },
            Out::Input(bytes) if ARROWS.contains(&bytes.as_slice()) => {
                let mut line = Line {
                    before: std::mem::take(&mut self.before),
                    after: std::mem::take(&mut self.after),
                    ..Line::default()
                };
                let left = bytes == ARROWS[0];
                line.edit(if left { Edit::Left } else { Edit::Right });
                (self.before, self.after) = (line.before, line.after);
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
                        '\r' if self.picks.is_some() => {
                            self.before = self.picks.take().unwrap();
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
                            self.messages.push([&*self.before, &*self.after].concat());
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

    pub fn pi_says(&mut self) {
        let text = |text: &[u16]| String::from_utf16_lossy(text).replace('\u{fffd}', "");
        let word = self.before.rsplit([' ', '\n']).next().unwrap_or_default();
        let raw = self.raw || word.starts_with('@') || word == self.before && word.starts_with('/');
        let utf16 = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let (above, before) = self
            .before
            .split_at(self.before.rfind('\n').map_or(0, |at| at + 1));
        let (after, below) = self
            .after
            .split_at(self.after.find('\n').unwrap_or(self.after.len()));
        let (above, before, after, below) =
            (utf16(above), utf16(before), utf16(after), utf16(below));
        let above = &above[above.len().saturating_sub(512)..];
        let below = &below[..below.len().min(512)];
        let mut prompt = Prompt {
            pid: PID,
            ack: self.ack,
            ..Default::default()
        };
        if self.focus {
            prompt = Prompt {
                focus: true,
                raw,
                before: text(&before[before.len().saturating_sub(256)..]),
                after: text(&after[..after.len().min(256)]),
                above: text(if before.len() <= 256 { above } else { &[] }),
                below: text(if after.len() <= 256 { below } else { &[] }),
                ..prompt
            };
        }
        let due = self.now + self.lag;
        self.down.push_back((due, Said::Prompt(prompt)));
        if self.draws {
            let frame = drawn::frame(self.horde.cols(), &self.before, &self.after);
            self.down.push_back((due + 1, Said::Screen(frame)));
        }
    }

    pub fn pi_has(&mut self, before: &str, after: &str) {
        self.before = before.into();
        self.after = after.into();
        self.pi_says();
        self.wait();
    }

    pub fn does(&mut self, act: impl FnOnce(&mut Field) -> Typed) {
        let typed = act(&mut self.field.borrow_mut());
        self.horde.enter(&self.field, typed);
        self.frame();
    }

    pub fn types(&mut self, text: &str) {
        for c in text.chars() {
            self.does(|field| field.insert(&c.to_string()));
            self.pause();
        }
    }

    /// As a hardware keyboard types it.
    pub fn new_line(&mut self) {
        self.horde.key(KeyEvent {
            key: Key::Enter,
            mods: rune::Mods {
                shift: true,
                ..Default::default()
            },
        });
        self.frame();
    }

    pub fn ctrl(&mut self, key: char) {
        self.horde.key(KeyEvent {
            key: Key::Text(key.into()),
            mods: rune::Mods {
                ctrl: true,
                ..Default::default()
            },
        });
        self.frame();
        self.pause();
    }

    pub fn taps(&mut self) {
        self.horde.taps();
        self.frame();
    }

    pub fn escape(&mut self) {
        press(self, Key::Escape);
    }

    /// The connection stops for this long, then is quick again.
    pub fn stall(&mut self, frames: usize) {
        let lag = std::mem::replace(&mut self.lag, frames);
        self.ctrl('a');
        self.lag = lag;
    }

    pub fn frames_until(&mut self, text: &str) -> usize {
        (0..600)
            .take_while(|_| {
                self.frame();
                self.text() != text
            })
            .count()
    }

    /// What's typed is held from here on.
    pub fn stops_answering(&mut self) {
        self.horde.waits(true);
        self.frame();
    }

    pub fn answers_again(&mut self) {
        self.horde.waits(false);
    }

    /// The connection is replaced, and what was on its way is lost.
    pub fn reconnects(&mut self) {
        self.up.clear();
        self.down.clear();
        self.horde.drops();
    }

    /// The core sends the screen in place of what this phone is behind on.
    pub fn repaints(&mut self) {
        self.down.clear();
        self.horde.says(PI, Said::Repaint);
        if self.draws {
            self.horde
                .says(PI, Said::Screen(b"\x1b[H\x1b[2Jreply".to_vec()));
        }
    }

    pub fn pause(&mut self) {
        self.frames(self.slow);
    }

    /// As a keyboard corrects: the word before the cursor in the text it's shown.
    pub fn corrects(&mut self, wrong: &str, right: &str) {
        let cursor = self.field.borrow().selection().start;
        let word = cursor - units(wrong)..cursor;
        assert_eq!(self.field.borrow().text_in(word.clone()), wrong);
        self.does(|field| field.replace(word, right));
    }

    pub fn traits(&self) -> (bool, bool) {
        let Traits { prompt, corrects } = self.field.borrow().traits();
        (prompt, corrects)
    }

    pub fn text(&self) -> String {
        self.field.borrow().text()
    }
}
