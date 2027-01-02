use std::cell::Cell;

use rune::{Key, KeyEvent};
use terminal::{Prompt, Row, Snapshot};

use super::guess::{self, Guesses};
use super::typing::{Edit, Line};
use super::{Attach, State, wall_ms};
use crate::link::Out;

/// Numbers the questions to every program.
pub struct Prompts {
    question: u32,
}

impl Prompts {
    fn next(&mut self) -> u32 {
        self.question = self.question.wrapping_add(1);
        self.question
    }
}

struct Asked {
    question: u32,
    keyed: u64,
    answered: bool,
}

/// What has been asked of the program in one terminal.
///
/// Any key but a plain letter may hand the terminal to a shell or an editor, which takes a question
/// as typing. So a question goes in that key's own write, where the program still reads it, and no
/// other goes until it's answered. A key sent before then has none, and nothing is asked until the
/// program has had time to say it's gone. While what's typed is held for a connection that isn't
/// answering, that time hasn't started.
#[derive(Default)]
struct Asking {
    asked: Option<Asked>,
    /// When the last key that went without a question did.
    unasked: Option<f64>,
    /// When a repaint may have left out the answer to `asked`.
    doubted: Option<f64>,
    /// The program's text has to be asked for: nothing it said still counts.
    owed: bool,
    /// The last question sent, timed even once `asked` is forgotten.
    timed: Option<(u32, f64)>,
    trip: Option<Trip>,
}

#[derive(Clone, Copy)]
struct Trip {
    asked: f64,
    answered: f64,
}

const UNMEASURED: f64 = 1.0;
const MARGIN: f64 = 0.5;
/// The most of a round trip to count: one answer may have waited out a stall.
const SLOWEST: f64 = 2.0;

/// How long Pi gets to say what it has before what's held goes out without its answer.
const GIVES_UP: f64 = 10.0;

/// Asking the program what it has of the typing that was on its way when the connection was lost.
/// Everything typed is held until it answers.
#[derive(Default)]
struct Mending {
    question: Option<u32>,
    /// When a repaint may have left out the answer.
    doubted: Option<f64>,
    since: Option<f64>,
}

impl Asking {
    fn owe(&mut self) {
        self.owed = true;
    }

    /// Nothing sent on the connection before is still on its way. `held` hasn't been sent.
    /// Also whether the last question is one of those `held`.
    fn attached(&mut self, held: &[Vec<u8>]) -> bool {
        let asked = self.asked_in(held);
        if !asked {
            self.asked = None;
            self.timed = None;
        }
        if held.is_empty() {
            self.unasked = None;
        }
        self.doubted = None;
        self.owed = true;
        asked
    }

    fn released(&mut self, held: &[Vec<u8>], now: f64) {
        self.unasked = self.unasked.map(|_| now);
        if self.asked_in(held) {
            self.doubted = None;
            self.timed = self.timed.map(|(question, _)| (question, now));
        }
    }

    /// Takes the last question out of what's `held`: the program may be gone before it's read.
    fn withdraw(&mut self, held: &mut Vec<Vec<u8>>) {
        let Some(asked) = self.asked.take() else {
            return;
        };
        let question = Prompt::question(asked.question);
        for bytes in held.iter_mut() {
            let at = bytes.windows(question.len()).position(|w| w == question);
            if let Some(at) = at {
                bytes.drain(at..at + question.len());
            }
        }
        held.retain(|bytes| !bytes.is_empty());
    }

    fn repainted(&mut self, now: f64) {
        if self.asked.as_ref().is_some_and(|asked| !asked.answered) {
            self.doubted = Some(now);
        } else {
            self.asked = None;
        }
        self.owed = true;
    }

    fn asked_in(&self, held: &[Vec<u8>]) -> bool {
        self.asked.as_ref().is_some_and(|asked| {
            let question = Prompt::question(asked.question);
            held.iter()
                .any(|bytes| bytes.windows(question.len()).any(|part| part == question))
        })
    }

    fn unanswered(&self) -> bool {
        self.asked.as_ref().is_some_and(|asked| !asked.answered)
    }

    fn waits_until(&self) -> Option<f64> {
        let doubted = self.doubted.map(|at| self.settles(at));
        let unasked = self.unasked.map(|at| self.settles(at));
        doubted.into_iter().chain(unasked).reduce(f64::max)
    }

    /// When what a key sent at `at` did has shown.
    fn settles(&self, at: f64) -> f64 {
        let trip = self.trip.map_or(UNMEASURED, |t| t.answered - t.asked);
        let until = at + trip.min(SLOWEST) + trip.clamp(MARGIN, SLOWEST);
        // It shows as long after the answer as the key went after the question.
        let shows = self
            .trip
            .filter(|t| at < t.answered)
            .map(|t| t.answered + (at - t.asked).clamp(0.0, 2.0 * SLOWEST) + MARGIN);
        shows.map_or(until, |shows| until.max(shows))
    }

    fn may_ask(&self, now: f64, holding: bool) -> bool {
        if self.unanswered() && self.doubted.is_none() {
            return false;
        }
        self.waits_until()
            .is_none_or(|until| !holding && now >= until)
    }

    /// Whether it's the first to answer the last question.
    fn hear(&mut self, ack: u32, now: f64) -> bool {
        if let Some((_, asked)) = self.timed.take_if(|(question, _)| *question == ack) {
            self.trip = Some(Trip {
                asked,
                answered: now,
            });
        }
        let Some(asked) = self.asked.as_mut().filter(|a| a.question == ack) else {
            return false;
        };
        self.doubted = None;
        !std::mem::replace(&mut asked.answered, true)
    }

    fn answer(&self, keyed: u64, now: f64, holding: bool) -> Answer {
        match &self.asked {
            Some(asked) if asked.answered && asked.keyed == keyed => Answer::Current,
            _ if self.may_ask(now, holding) => Answer::Stale,
            _ => Answer::Awaited,
        }
    }
}

impl Default for Prompts {
    fn default() -> Prompts {
        Prompts {
            // Another Horde on the same Pi counts its own questions.
            question: wall_ms() as u32,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub prompt: &'a Prompt,
    /// What's certain to be around the cursor with everything typed so far. That's at least what
    /// was typed since the program's text was last known.
    pub line: Option<&'a Line>,
    /// Whether the word being typed is something other than prose.
    pub raw: bool,
    pub answer: Answer,
}

/// Where the last question to the program about its prompt stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Never asked, or something was typed since the question it answered.
    Stale,
    /// It's too soon to ask again.
    Awaited,
    /// The prompt has everything typed.
    Current,
}

/// What's going on around a [`PromptBox`].
#[derive(Clone, Copy, Debug)]
pub struct Around {
    pub now: f64,
    pub attached: bool,
    /// Whether what's typed is taken, now or once it's attached.
    pub takes_input: bool,
    /// Whether the connection isn't answering.
    pub waiting: bool,
    /// The program that has the terminal.
    pub foreground: Option<i32>,
    /// Whether what's typed goes here.
    pub in_use: bool,
    /// Whether it's a phone or a tablet, the only ones that ask.
    pub mobile: bool,
}

/// The prompt box of the program in one terminal, and what's typed for it. It's told all that
/// happens there, and answers with what goes to the program.
#[derive(Default)]
pub struct PromptBox {
    prompt: Option<Prompt>,
    /// The program whose prompt last had focus.
    prompting: Option<i32>,
    asking: Asking,
    mending: Option<Mending>,
    /// How many keys, pastes and clicks have gone to the program.
    keyed: Cell<u64>,
    guesses: Guesses,
    /// How many of the edits typed the terminal has encoded.
    drained: u64,
    held: Vec<Vec<u8>>,
}

/// What [`PromptBox::mend`] sends.
#[derive(Debug, PartialEq, Eq)]
pub enum Mends {
    Question(Vec<u8>),
    Typed(Vec<u8>),
}

impl PromptBox {
    pub fn seen(&self, around: Around) -> Option<Seen<'_>> {
        let prompt = self.prompt.as_ref().filter(|_| around.takes_input)?;
        if !self.has_focus(around) {
            return None;
        }
        let keyed = self.keyed.get();
        Some(Seen {
            prompt,
            line: self.guesses.line(keyed),
            raw: self.guesses.raw(),
            answer: self.asking.answer(keyed, around.now, self.holding(around)),
        })
    }

    /// Whether what's typed now waits here rather than going to the program.
    fn holding(&self, around: Around) -> bool {
        around.waiting || !around.attached || self.mending.is_some() || !self.held.is_empty()
    }

    /// Asked without its prompt focused, a program may have given the terminal to an editor, which
    /// takes the question as typing. A program that crashed never says its prompt is gone.
    fn has_focus(&self, around: Around) -> bool {
        self.prompting.is_some() && around.foreground == self.prompting
    }

    /// Something only the program knows the effect of has gone to it.
    pub fn keyed(&self) {
        self.keyed.set(self.keyed.get() + 1);
    }

    /// Text goes to the program.
    pub fn text(&mut self, text: &str, around: Around) {
        self.typed(guess::text_edits(text), around);
    }

    /// A key goes to the program. The answer is the question to send in its own write.
    pub fn key(&mut self, ev: &KeyEvent, around: Around, prompts: &mut Prompts) -> Option<Vec<u8>> {
        self.typed(guess::edits(ev), around);
        if guess::is_new_line(ev) {
            self.guesses.new_line(self.keyed.get());
        }
        self.question_with(ev, around, prompts)
    }

    fn typed(&mut self, edits: Option<Vec<Edit>>, around: Around) {
        let before = self.keyed.get();
        self.keyed();
        if !around.mobile {
            return;
        }
        if let Some(edits) = edits.filter(|_| around.takes_input) {
            self.guesses
                .edits(&edits, before, self.keyed.get(), around.now);
        }
    }

    fn question_with(
        &mut self,
        ev: &KeyEvent,
        around: Around,
        prompts: &mut Prompts,
    ) -> Option<Vec<u8>> {
        let moves = matches!(ev.key, Key::Left | Key::Right) && !self.guesses.lost();
        let letter = matches!(ev.key, Key::Text(_) | Key::Backspace) || moves;
        if !around.mobile || letter && !ev.mods.ctrl && !ev.mods.alt {
            return None;
        }
        let may_ask = self.asking.may_ask(around.now, self.holding(around));
        let question = may_ask.then(|| self.question(around, prompts)).flatten();
        self.asking.unasked = question.is_none().then_some(around.now);
        question
    }

    fn question(&mut self, around: Around, prompts: &mut Prompts) -> Option<Vec<u8>> {
        if !around.mobile || !self.has_focus(around) {
            return None;
        }
        let keyed = self.keyed.get();
        let question = prompts.next();
        self.asking.asked = Some(Asked {
            question,
            keyed,
            answered: false,
        });
        self.guesses.asked(keyed);
        self.asking.doubted = None;
        self.asking.owed = false;
        self.asking.timed = Some((question, around.now));
        Some(Prompt::question(question))
    }

    /// How many edits have been typed, for the terminal to say when it has encoded them.
    pub fn typed_so_far(&self) -> u64 {
        self.guesses.typed_so_far()
    }

    /// The terminal has encoded the first `edits` typed. `goes` is whether they go to the program
    /// now, and aren't held.
    pub fn encoded(&mut self, edits: u64, goes: bool) {
        self.drained = edits;
        if goes {
            self.guesses.sent(edits);
        }
    }

    /// Keeps what can't go to the program yet.
    pub fn hold(&mut self, bytes: Vec<u8>) {
        self.held.push(bytes);
    }

    pub fn holds_any(&self) -> bool {
        !self.held.is_empty()
    }

    /// Something else may have typed into the program meanwhile.
    pub fn revisited(&mut self) {
        let before = self.keyed.get();
        self.keyed();
        self.guesses.revisited(before, self.keyed.get());
    }

    /// The program's text has to be asked for.
    pub fn owe(&mut self) {
        self.asking.owe();
    }

    /// The connection is gone, and maybe what was on its way.
    pub fn cut(&mut self) {
        self.guesses.cut();
        self.mending = None;
    }

    pub fn is_cut(&self) -> bool {
        self.guesses.is_cut()
    }

    /// On a new connection, where only what was held for it arrives.
    pub fn attached(&mut self) {
        let asked = self.asking.attached(&self.held);
        self.guesses.attached(asked);
        self.mending = self.guesses.is_cut().then(Default::default);
    }

    /// Another program has the terminal, and gets nothing typed for the last one.
    pub fn forget(&mut self) {
        self.held.clear();
        self.mending = None;
        self.guesses.forget();
    }

    /// Whether everything typed waits for the program to say what it has.
    pub fn is_mending(&self) -> bool {
        self.mending.is_some()
    }

    /// What was held, once nothing holds it any more.
    pub fn release(&mut self, around: Around) -> Vec<Vec<u8>> {
        if !around.attached || around.waiting || self.mending.is_some() || self.held.is_empty() {
            return Vec::new();
        }
        self.release_held(around)
    }

    fn release_held(&mut self, around: Around) -> Vec<Vec<u8>> {
        self.guesses.released(self.drained);
        let mut held = std::mem::take(&mut self.held);
        self.asking.released(&held, around.now);
        // The program it was typed for may be gone by now.
        if !self.has_focus(around) {
            self.asking.withdraw(&mut held);
        }
        held
    }

    /// The program said what's in its prompt, or `None` when a repaint left that out. The answer
    /// is what to send it.
    pub fn hear(&mut self, prompt: Option<Prompt>, around: Around) -> Vec<Vec<u8>> {
        let now = around.now;
        let Some(prompt) = prompt else {
            if self.asking.unanswered() {
                self.guesses.answer_lost();
            }
            self.asking.repainted(now);
            if let Some(mending) = &mut self.mending {
                mending.doubted = mending.question.map(|_| now);
            }
            return Vec::new();
        };
        let prompting = prompt.focus.then_some(prompt.pid);
        let mut releases = false;
        if prompting.is_none() || self.prompting != prompting {
            self.asking.asked = None;
            self.asking.doubted = None;
            self.guesses.forget();
            releases = self.mending.take().is_some();
        }
        self.asking.owed = false;
        self.prompting = prompting;
        let answers = self.asking.hear(prompt.ack, now);
        let trip = self.asking.trip.filter(|_| answers);
        let trip = trip.map(|trip| trip.answered - trip.asked);
        let mut lost = Vec::new();
        let mending = &mut self.mending;
        if (mending.take_if(|m| m.question == Some(prompt.ack))).is_some() {
            releases = true;
            lost = self.guesses.mend(&prompt);
            // It may quit Pi.
            if lost.contains(&Edit::Return) {
                self.asking.unasked = Some(now);
                self.asking.withdraw(&mut self.held);
            }
        }
        self.guesses.hear(&prompt, trip, self.keyed.get(), now);
        self.prompt = Some(prompt);
        let mut sends: Vec<Vec<u8>> = lost.into_iter().map(Edit::key).collect();
        if releases {
            sends.extend(self.release_held(around));
        }
        sends
    }

    /// Asks the program what it has of the typing that was lost with the connection, or gives up
    /// on it. Also when to do this again.
    pub fn mend(&mut self, around: Around, prompts: &mut Prompts) -> (Vec<Mends>, Option<f64>) {
        let prompting = self.has_focus(around);
        let now = around.now;
        let Some(mending) = self.mending.as_mut().filter(|_| around.attached) else {
            return (Vec::new(), None);
        };
        if prompting && around.waiting {
            mending.since = None;
            return (Vec::new(), None);
        }
        let until = *mending.since.get_or_insert(now) + GIVES_UP;
        if !prompting || now >= until {
            self.mending = None;
            let word = self.guesses.leave_cut();
            let word = word.into_iter().filter(|_| prompting);
            return (word.map(|edit| Mends::Typed(edit.key())).collect(), None);
        }
        let again = mending.doubted.map(|at| self.asking.settles(at));
        let due = mending.question.map_or(now, |_| again.unwrap_or(until));
        if now < due {
            return (Vec::new(), Some(due));
        }
        let question = prompts.next();
        mending.question = Some(question);
        mending.doubted = None;
        (
            vec![Mends::Question(Prompt::question(question))],
            Some(until),
        )
    }

    /// The question for text that's owed, or when to come back for it.
    pub fn ask_owed(
        &mut self,
        around: Around,
        prompts: &mut Prompts,
    ) -> (Option<Vec<u8>>, Option<f64>) {
        if !around.in_use || !self.has_focus(around) {
            return (None, None);
        }
        let holding = self.holding(around);
        if self.asking.owed && !holding && self.asking.may_ask(around.now, holding) {
            return (self.question(around, prompts), None);
        }
        let until = self.asking.waits_until();
        (None, until.filter(|&at| around.now < at && !holding))
    }

    /// The prompt's row in `screen` with what's typed that it doesn't have yet, and the cursor's
    /// column in it. Also when to look again.
    pub fn draw(
        &mut self,
        screen: Option<&Snapshot>,
        around: Around,
    ) -> (Option<(u16, Row, u16)>, Option<f64>) {
        let (now, keyed) = (around.now, self.keyed.get());
        let holding = self.holding(around);
        let answer = self.asking.answer(keyed, now, holding);
        let prompting = self.has_focus(around);
        let prompt = self.prompt.as_ref().filter(|p| prompting && p.focus);
        let guesses = &mut self.guesses;
        guesses.look(keyed, holding, now);
        if let Some(prompt) = prompt
            && around.in_use
            && !guesses.is_cut()
            && guesses.lost()
        {
            match answer {
                Answer::Current => guesses.start(prompt),
                Answer::Stale => self.asking.owe(),
                Answer::Awaited => {}
            }
        }
        let due = guesses.due().filter(|_| around.in_use && !holding);
        if due.is_some_and(|due| now >= due) {
            self.asking.owe();
        }
        let row = match (screen, prompt) {
            (Some(screen), Some(prompt)) if !prompt.raw => guesses.row(screen),
            _ => None,
        };
        (row, due.filter(|&due| now < due))
    }
}

impl State {
    fn around(&self, address: &str) -> Around {
        let viewer = self.viewers.get(address);
        let terminal = self.model.world().terminal(address);
        let foreground = terminal.and_then(|t| t.foreground.as_ref());
        Around {
            now: self.now,
            attached: viewer.is_some_and(|v| v.attach == Attach::Attached),
            takes_input: viewer.is_some_and(|v| v.takes_input()),
            waiting: self.waiting,
            foreground: foreground.map(|f| f.pid),
            in_use: self.in_use.as_deref() == Some(address),
            mobile: self.mobile.is_some(),
        }
    }

    /// The prompt box that what's typed now goes to.
    pub fn prompt(&self, focused: Option<&str>) -> Option<Seen<'_>> {
        let elsewhere = self.model.mode().holds_keyboard()
            || focused.is_some_and(crate::view::overlay::is_text_field);
        let address = self.model.keyboard_terminal().filter(|_| !elsewhere)?;
        self.viewers.get(address)?.typing.seen(self.around(address))
    }

    pub(super) fn typed_text(&mut self, address: &str, text: &str) {
        let around = self.around(address);
        if let Some(viewer) = self.viewers.get_mut(address) {
            viewer.typing.text(text, around);
        }
    }

    pub(super) fn typed_key(&mut self, address: &str, ev: &KeyEvent) -> Option<Vec<u8>> {
        let around = self.around(address);
        let viewer = self.viewers.get_mut(address)?;
        viewer.typing.key(ev, around, &mut self.prompts)
    }

    pub(super) fn release_held(&mut self) {
        let holding = self.viewers.iter().filter(|(_, v)| v.typing.holds_any());
        let holding: Vec<String> = holding.map(|(address, _)| address.clone()).collect();
        for address in holding {
            let around = self.around(&address);
            let viewer = self.viewers.get_mut(&address).expect("found above");
            for bytes in viewer.typing.release(around) {
                self.send_data(&address, bytes);
            }
        }
    }

    pub(super) fn hear_prompt(&mut self, address: &str, prompt: Option<Prompt>) {
        let around = self.around(address);
        let Some(viewer) = self.viewers.get_mut(address) else {
            return;
        };
        for bytes in viewer.typing.hear(prompt, around) {
            self.send_data(address, bytes);
        }
    }

    pub(super) fn mend_prompts(&mut self) {
        let mending = self.viewers.iter().filter(|(_, v)| v.typing.is_mending());
        let mending: Vec<String> = mending.map(|(address, _)| address.clone()).collect();
        for address in mending {
            let around = self.around(&address);
            let viewer = self.viewers.get_mut(&address).expect("found above");
            let automatic_input = viewer.automatic_input;
            let (sends, wake) = viewer.typing.mend(around, &mut self.prompts);
            for send in sends {
                match send {
                    Mends::Question(question) if automatic_input => {
                        self.link.send(&address, Out::Automatic(question));
                    }
                    Mends::Question(bytes) | Mends::Typed(bytes) => {
                        self.send_data(&address, bytes);
                    }
                }
            }
            if let Some(at) = wake {
                self.wake_at(at);
            }
        }
    }

    /// Asks for text that's owed, and wakes when there's something to wait for first.
    pub(super) fn ask_owed(&mut self) {
        let Some(address) = self.in_use.clone() else {
            return;
        };
        let around = self.around(&address);
        let Some(viewer) = self.viewers.get_mut(&address) else {
            return;
        };
        let (question, wake) = viewer.typing.ask_owed(around, &mut self.prompts);
        if let Some(question) = question {
            viewer.terminal.automatic(question);
        }
        if let Some(at) = wake {
            self.wake_at(at);
        }
    }

    pub(super) fn draw_guesses(&mut self) -> bool {
        if self.mobile.is_none() {
            return false;
        }
        let mut changed = false;
        for address in self.model.terminals_on_screen() {
            let around = self.around(&address);
            let Some(viewer) = self.viewers.get_mut(&address) else {
                continue;
            };
            let screen = viewer.pane.as_ref().map(|pane| &pane.snapshot);
            let (row, wake) = viewer.typing.draw(screen, around);
            if let Some(pane) = &mut viewer.pane {
                changed |= pane.guess(row);
            }
            if let Some(at) = wake {
                self.wake_at(at);
            }
        }
        changed
    }
}
