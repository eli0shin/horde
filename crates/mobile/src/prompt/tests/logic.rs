use std::collections::{BTreeMap, VecDeque};

use herdr_frontend::link::Out;
use herdr_frontend::mobile::{KeyBar, Modifier};
use herdr_frontend::state::{Around, Mends, PromptBox, Prompts};
use herdr_frontend::view::terminal::TerminalPane;
use rune::{Key, KeyEvent};
use terminal::{Config, Snapshot, Vt};

use super::rig::{Horde, Said};
use super::*;
use crate::keys;

const COLS: u16 = 40;

/// The prompt boxes of three terminals and the keyboard's text box, with no app around them. It
/// passes on what the app would, in the same order.
pub struct Logic {
    now: f64,
    terminals: BTreeMap<&'static str, Terminal>,
    prompts: Prompts,
    bar: KeyBar,
    focused: String,
    active: bool,
    typing_in: Option<String>,
    in_use: Option<String>,
    waiting: bool,
    hold_attaches: bool,
    news: Vec<Happens>,
    input: VecDeque<Input>,
    sent: Vec<(String, Out)>,
}

enum Input {
    Key(KeyEvent),
    Paste(String),
    Click,
}

enum Happens {
    Dropped,
    Attached(&'static str),
    CaughtUp(&'static str),
    Waits(bool),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Attach {
    #[default]
    Want,
    Attaching,
    Attached,
}

enum Encoded {
    Input(Vec<u8>),
    Automatic(Vec<u8>),
    Click(Vec<u8>),
    Mark(u64),
}

#[derive(Default)]
struct Terminal {
    typing: PromptBox,
    foreground: i32,
    attach: Attach,
    /// Whether the core streams to it.
    open: bool,
    hidden: bool,
    catching_up: bool,
    focus_sent: bool,
    missed: Vec<Said>,
    output: Vec<Said>,
    encoded: Vec<Encoded>,
    screen: Option<(Vt, TerminalPane)>,
}

impl Terminal {
    fn draws(&mut self, bytes: &[u8]) {
        let (vt, pane) = self.screen.get_or_insert_with(|| {
            let mut vt = Vt::new(&Config {
                cols: COLS,
                ..Config::default()
            });
            let pane = TerminalPane::new("pi", vt.snapshot());
            (vt, pane)
        });
        vt.write(bytes);
        pane.show(vt.snapshot());
    }
}

fn encode(ev: &KeyEvent) -> Vec<u8> {
    match &ev.key {
        Key::Text(text) if ev.mods.ctrl => vec![text.as_bytes()[0] & 0x1f],
        Key::Text(text) => text.as_bytes().to_vec(),
        Key::Backspace => b"\x7f".to_vec(),
        Key::Enter if ev.mods.shift => SHIFT_RETURN[0].to_vec(),
        Key::Enter => b"\r".to_vec(),
        Key::Escape => b"\x1b".to_vec(),
        Key::Left => ARROWS[0].to_vec(),
        Key::Right => ARROWS[1].to_vec(),
        Key::Up => b"\x1b[A".to_vec(),
        Key::Down => b"\x1b[B".to_vec(),
        key => panic!("what does {key:?} send?"),
    }
}

impl Logic {
    fn on_screen(&self, address: &str) -> bool {
        (address == OTHER) == (self.focused == OTHER)
    }

    fn around(&self, address: &str) -> Around {
        let terminal = &self.terminals[address];
        Around {
            now: self.now,
            attached: terminal.attach == Attach::Attached,
            takes_input: true,
            waiting: self.waiting,
            foreground: Some(terminal.foreground),
            in_use: self.in_use.as_deref() == Some(address),
            mobile: true,
        }
    }

    fn at(&mut self, address: &str) -> &mut Terminal {
        self.terminals.get_mut(address).expect("one of the three")
    }

    fn send(&mut self, address: &str, out: Out) {
        if self.terminals[address].open {
            self.sent.push((address.to_owned(), out));
        }
    }

    fn pump(&mut self) -> bool {
        let news = std::mem::take(&mut self.news);
        let mut changed = !news.is_empty();
        news.into_iter().for_each(|news| self.hear(news));
        self.attach();
        self.use_focused();
        for address in [PI, SHELL, OTHER] {
            self.stream(address);
            self.mend(address);
        }
        for address in [PI, SHELL, OTHER] {
            changed |= self.drain(address);
        }
        for address in [PI, SHELL, OTHER] {
            changed |= self.on_screen(address) && self.draw(address);
        }
        if let Some(address) = self.in_use.clone() {
            let around = self.around(&address);
            let terminal = self.terminals.get_mut(&*address).unwrap();
            let (question, _) = terminal.typing.ask_owed(around, &mut self.prompts);
            let question = question.map(Encoded::Automatic);
            terminal.encoded.extend(question);
        }
        changed
    }

    fn hear(&mut self, news: Happens) {
        match news {
            Happens::Waits(waits) => self.waiting = waits,
            Happens::Dropped => {
                self.waiting = false;
                self.in_use = None;
                for terminal in self.terminals.values_mut() {
                    terminal.typing.cut();
                    terminal.attach = Attach::Want;
                    terminal.focus_sent = false;
                }
            }
            Happens::Attached(address) => {
                let terminal = self.at(address);
                if terminal.attach == Attach::Attaching {
                    terminal.attach = Attach::Attached;
                    terminal.typing.attached();
                    terminal.hidden = false;
                    terminal.catching_up = false;
                    terminal.focus_sent = false;
                    self.in_use.take_if(|a| a == address);
                }
            }
            Happens::CaughtUp(address) => self.at(address).catching_up = false,
        }
    }

    fn attach(&mut self) {
        for address in [PI, SHELL, OTHER] {
            let on_screen = self.on_screen(address);
            let terminal = self.at(address);
            if terminal.attach == Attach::Want && (on_screen || terminal.typing.holds_any()) {
                terminal.attach = Attach::Attaching;
                terminal.open = true;
                terminal.output = vec![Said::Repaint];
                if !self.hold_attaches {
                    self.news.push(Happens::Attached(address));
                }
            }
        }
    }

    fn use_focused(&mut self) {
        let typing_in = self.active.then(|| self.focused.clone());
        if self.typing_in != typing_in {
            if let Some(address) = &typing_in {
                self.at(address).typing.revisited();
            }
            self.typing_in.clone_from(&typing_in);
        }
        let in_use = typing_in.filter(|a| self.terminals[&**a].attach == Attach::Attached);
        if self.in_use != in_use
            && let Some(old) = std::mem::replace(&mut self.in_use, in_use)
            && std::mem::take(&mut self.at(&old).focus_sent)
        {
            self.send(&old, Out::Focus(false));
        }
        if let Some(address) = self.in_use.clone() {
            let terminal = self.at(&address);
            if !terminal.focus_sent && !terminal.hidden && !terminal.catching_up {
                terminal.focus_sent = true;
                terminal.typing.owe();
                self.send(&address, Out::Focus(true));
            }
        }
    }

    fn stream(&mut self, address: &'static str) {
        let on_screen = self.on_screen(address);
        let terminal = self.at(address);
        let hidden = !on_screen && !terminal.typing.is_mending();
        if terminal.attach == Attach::Attached && terminal.hidden != hidden {
            terminal.hidden = hidden;
            terminal.catching_up = !hidden;
            if !hidden {
                terminal.output.append(&mut terminal.missed);
                self.news.push(Happens::CaughtUp(address));
            }
        }
    }

    fn mend(&mut self, address: &str) {
        let around = self.around(address);
        let terminal = self.terminals.get_mut(address).unwrap();
        for send in terminal.typing.mend(around, &mut self.prompts).0 {
            let out = match send {
                Mends::Question(question) => Out::Automatic(question),
                Mends::Typed(bytes) => Out::Input(bytes),
            };
            self.send(address, out);
        }
    }

    fn drain(&mut self, address: &str) -> bool {
        let around = self.around(address);
        for bytes in self.at(address).typing.release(around) {
            self.send(address, Out::Input(bytes));
        }
        let terminal = self.at(address);
        let mending = terminal.typing.is_mending();
        let attached = around.attached;
        let goes = attached && !around.waiting && !mending;
        let output = std::mem::take(&mut terminal.output);
        let changed = !output.is_empty();
        let (mut sends, mut heard) = (Vec::new(), Vec::new());
        for encoded in std::mem::take(&mut terminal.encoded) {
            match encoded {
                Encoded::Input(bytes) | Encoded::Click(bytes) if goes => {
                    sends.push(Out::Input(bytes));
                }
                Encoded::Automatic(bytes) if goes => sends.push(Out::Automatic(bytes)),
                Encoded::Input(bytes) => terminal.typing.hold(bytes),
                Encoded::Automatic(bytes) if attached => terminal.typing.hold(bytes),
                Encoded::Click(bytes) if mending => terminal.typing.hold(bytes),
                Encoded::Automatic(_) | Encoded::Click(_) => {}
                Encoded::Mark(edits) => terminal.typing.encoded(edits, goes),
            }
        }
        for said in output {
            match said {
                Said::Prompt(prompt) => heard.push(Some(prompt)),
                Said::Repaint => heard.push(None),
                Said::Screen(bytes) => terminal.draws(&bytes),
            }
        }
        for prompt in heard {
            let typed = terminal.typing.hear(prompt, around);
            sends.extend(typed.into_iter().map(Out::Input));
        }
        sends.into_iter().for_each(|out| self.send(address, out));
        changed
    }

    fn draw(&mut self, address: &str) -> bool {
        let around = self.around(address);
        let terminal = self.at(address);
        let screen = terminal.screen.as_ref().map(|(_, pane)| &pane.snapshot);
        let (row, _) = terminal.typing.draw(screen, around);
        let pane = terminal.screen.as_mut().map(|(_, pane)| pane);
        pane.is_some_and(|pane| pane.guess(row))
    }

    fn typed(&mut self, input: Input) {
        let address = self.focused.clone();
        let around = self.around(&address);
        let terminal = self.terminals.get_mut(&*address).unwrap();
        let encoded = match input {
            Input::Key(ev) => {
                let question = terminal.typing.key(&ev, around, &mut self.prompts);
                let question = question.unwrap_or_default();
                let key = encode(&ev);
                // As the terminal does, behind a bare escape it would read as alt and a key.
                let bytes = match key.as_slice() {
                    b"\x1b" => [question, key].concat(),
                    _ => [key, question].concat(),
                };
                Encoded::Input(bytes)
            }
            Input::Paste(text) => {
                terminal.typing.keyed();
                Encoded::Input(text.into_bytes())
            }
            Input::Click => {
                terminal.typing.keyed();
                Encoded::Click(b"\x1b[<0;1;1M".to_vec())
            }
        };
        let edits = terminal.typing.typed_so_far();
        terminal.encoded.extend([encoded, Encoded::Mark(edits)]);
    }

    fn pane(&self) -> &TerminalPane {
        let screen = self.terminals[PI].screen.as_ref();
        screen.map(|(_, pane)| pane).expect("a Pi that draws")
    }
}

impl Horde for Logic {
    fn start() -> Logic {
        let pids = [(PI, PID), (SHELL, 7), (OTHER, OTHER_PID)];
        let terminals = pids.map(|(address, foreground)| {
            let terminal = Terminal {
                foreground,
                ..Terminal::default()
            };
            (address, terminal)
        });
        Logic {
            now: 0.0,
            terminals: terminals.into(),
            prompts: Prompts::default(),
            bar: KeyBar::default(),
            focused: PI.into(),
            active: true,
            typing_in: None,
            in_use: None,
            waiting: false,
            hold_attaches: false,
            news: Vec::new(),
            input: VecDeque::new(),
            sent: Vec::new(),
        }
    }

    fn enter(&mut self, field: &RefCell<Field>, typed: Typed) {
        match typed {
            Typed::Keys(text) => {
                for event in keys::typed(&text) {
                    let presses = self.bar.apply(event);
                    presses.into_iter().for_each(|press| self.key(press.event));
                }
            }
            Typed::Arrow(key, times) => {
                let mods = Default::default();
                (0..times).for_each(|_| {
                    self.key(KeyEvent {
                        key: key.clone(),
                        mods,
                    })
                });
            }
            typed => panic!("{typed:?} isn't for a prompt"),
        }
        field.borrow_mut().entered();
    }

    fn key(&mut self, ev: KeyEvent) {
        self.input.push_back(Input::Key(ev));
    }

    fn shift(&mut self) {
        self.bar.tap(Modifier::Shift, self.now);
    }

    fn paste(&mut self, text: &str) {
        self.input.push_back(Input::Paste(text.into()));
    }

    fn taps(&mut self) {
        self.input.push_back(Input::Click);
    }

    fn focus(&mut self, address: &str) {
        self.focused = address.into();
    }

    fn active(&mut self, active: bool) {
        self.active = active;
    }

    fn frame(&mut self) {
        self.now += 1.0 / 60.0;
        self.pump();
        while let Some(input) = self.input.pop_front() {
            self.pump();
            self.typed(input);
            self.pump();
        }
    }

    fn turn(&mut self, field: &RefCell<Field>, keyboard: bool) -> News {
        let around = self.around(&self.focused);
        let seen = self.terminals[&*self.focused].typing.seen(around);
        let shown = seen.as_ref().map(Shown::prompt);
        let settled = self.active && self.input.is_empty();
        let shown = shown.filter(|_| keyboard);
        field.borrow_mut().turn(settled, || shown)
    }

    fn sends(&mut self) -> Vec<(String, Out)> {
        let _ = (0..8).take_while(|_| self.pump()).count();
        std::mem::take(&mut self.sent)
    }

    fn says(&mut self, address: &str, said: Said) {
        let terminal = self.at(address);
        match (terminal.open, terminal.hidden) {
            (true, true) => terminal.missed.push(said),
            (true, false) => terminal.output.push(said),
            (false, _) => {}
        }
    }

    fn waits(&mut self, waits: bool) {
        self.news.push(Happens::Waits(waits));
    }

    fn drops(&mut self) {
        for terminal in self.terminals.values_mut() {
            terminal.open = false;
            terminal.missed.clear();
        }
        self.news.push(Happens::Dropped);
    }

    fn holds_attaches(&mut self, holds: bool) {
        self.hold_attaches = holds;
        if !holds {
            let held = self.terminals.iter();
            let held = held.filter(|(_, t)| t.attach == Attach::Attaching);
            self.news
                .extend(held.map(|(address, _)| Happens::Attached(address)));
        }
    }

    fn runs(&mut self, pid: i32) {
        self.at(PI).foreground = pid;
    }

    fn cols(&self) -> usize {
        COLS.into()
    }

    fn shown(&self) -> &Snapshot {
        &self.pane().snapshot
    }

    fn drawn(&self) -> &Snapshot {
        self.pane().drawn()
    }
}
