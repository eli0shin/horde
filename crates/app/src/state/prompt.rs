use rune::{Key, KeyEvent};
use terminal::Prompt;

use super::{Attach, State, Viewer, wall_ms};

pub(super) struct Prompts {
    question: u32,
    pub(super) keyed: u64,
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
pub(super) struct Asking {
    asked: Option<Asked>,
    /// When the last key that went without a question did.
    unasked: Option<f64>,
    /// When a repaint may have left out the answer to `asked`.
    doubted: Option<f64>,
    /// The program's text has to be asked for: nothing it said still counts.
    owed: bool,
    /// Goes up whenever what the program said before stops counting.
    era: u64,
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

impl Asking {
    pub(super) fn owe(&mut self) {
        self.owed = true;
    }

    /// Nothing sent on the connection before is still on its way. `held` hasn't been sent.
    /// Also whether the last question is one of those `held`.
    pub(super) fn attached(&mut self, held: &[Vec<u8>]) -> bool {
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
        self.era += 1;
        asked
    }

    fn released(&mut self, held: &[Vec<u8>], now: f64) {
        self.unasked = self.unasked.map(|_| now);
        if self.asked_in(held) {
            self.doubted = None;
            self.timed = self.timed.map(|(question, _)| (question, now));
        }
    }

    fn repainted(&mut self, now: f64) {
        if self.asked.as_ref().is_some_and(|asked| !asked.answered) {
            self.doubted = Some(now);
        } else {
            self.asked = None;
        }
        self.owed = true;
        self.era += 1;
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

    pub(super) fn answer(&self, keyed: u64, now: f64, holding: bool) -> Answer {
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
            keyed: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub address: &'a str,
    pub prompt: &'a Prompt,
    /// Another one means letters sent before may never have arrived.
    pub era: u64,
    /// Whether what's typed waits for a connection that isn't answering.
    pub holding: bool,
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

impl State {
    /// The prompt box that what's typed now goes to.
    pub fn prompt(&self, focused: Option<&str>) -> Option<Seen<'_>> {
        let elsewhere = self.model.mode().holds_keyboard()
            || focused.is_some_and(crate::view::overlay::is_text_field);
        let address = self.in_use().filter(|_| !elsewhere)?;
        let viewer = self.viewers.get(address)?;
        let prompt = viewer.prompt.as_ref()?;
        if !self.prompting(address) {
            return None;
        }
        let holding = self.holding(viewer);
        let answer = viewer.asking.answer(self.prompts.keyed, self.now, holding);
        Some(Seen {
            address,
            prompt,
            era: viewer.asking.era,
            holding,
            answer,
        })
    }

    pub fn ask_prompt(&mut self) {
        let address = self.in_use.as_deref();
        if let Some(viewer) = address.and_then(|a| self.viewers.get_mut(a)) {
            viewer.asking.owe();
        }
        self.ask_owed();
    }

    /// `held` is about to be sent. The program it was typed for may be gone by now.
    pub(super) fn release_questions(&mut self, address: &str, held: &mut Vec<Vec<u8>>) {
        let prompting = self.prompting(address);
        let Some(viewer) = self.viewers.get_mut(address) else {
            return;
        };
        viewer.asking.released(held, self.now);
        if !prompting && let Some(asked) = viewer.asking.asked.take() {
            let question = Prompt::question(asked.question);
            for bytes in held.iter_mut() {
                let at = bytes.windows(question.len()).position(|w| w == question);
                if let Some(at) = at {
                    bytes.drain(at..at + question.len());
                }
            }
            held.retain(|bytes| !bytes.is_empty());
        }
    }

    /// How many keys, pastes and clicks have gone to terminals.
    pub fn keyed(&self) -> u64 {
        self.prompts.keyed
    }

    pub(super) fn hear_prompt(&mut self, address: &str, prompt: Option<Prompt>) {
        let Some(viewer) = self.viewers.get_mut(address) else {
            return;
        };
        match &prompt {
            None => {
                viewer.asking.repainted(self.now);
                viewer.guesses.lose();
            }
            Some(prompt) => {
                let prompting = prompt.focus.then_some(prompt.pid);
                if prompting.is_none() || viewer.prompting != prompting {
                    viewer.asking.asked = None;
                    viewer.asking.doubted = None;
                    viewer.guesses.forget();
                }
                viewer.asking.owed = false;
                viewer.prompting = prompting;
                let answers = viewer.asking.hear(prompt.ack, self.now);
                let trip = viewer.asking.trip.filter(|_| answers);
                let trip = trip.map(|trip| trip.answered - trip.asked);
                let guesses = &mut viewer.guesses;
                guesses.hear(prompt, trip, self.prompts.keyed, self.now);
            }
        }
        viewer.prompt = prompt;
    }

    /// Whether what's typed now waits here rather than going to the program.
    pub(super) fn holding(&self, viewer: &Viewer) -> bool {
        self.waiting || viewer.attach != Attach::Attached || !viewer.held.is_empty()
    }

    /// Asked without its prompt focused, a program may have given the terminal to an editor, which
    /// takes the question as typing. A program that crashed never says its prompt is gone.
    pub(super) fn prompting(&self, address: &str) -> bool {
        let pid = self.viewers.get(address).and_then(|v| v.prompting);
        let terminal = self.model.world().terminal(address);
        let foreground = terminal.and_then(|t| t.foreground.as_ref());
        pid.is_some() && foreground.map(|f| f.pid) == pid
    }

    pub(super) fn ask_prompt_of(&mut self, address: &str) {
        if let Some(question) = self.question(address)
            && let Some(viewer) = self.viewers.get(address)
        {
            viewer.terminal.automatic(question);
        }
    }

    /// The question to send in the key's own write.
    pub(super) fn question_with(&mut self, address: &str, ev: &KeyEvent) -> Option<Vec<u8>> {
        let letter = matches!(ev.key, Key::Text(_) | Key::Backspace);
        if self.mobile.is_none() || letter && !ev.mods.ctrl && !ev.mods.alt {
            return None;
        }
        let now = self.now;
        let viewer = self.viewers.get(address)?;
        let may_ask = viewer.asking.may_ask(now, self.holding(viewer));
        let question = may_ask.then(|| self.question(address)).flatten();
        self.viewers.get_mut(address)?.asking.unasked = question.is_none().then_some(now);
        question
    }

    /// Asks for text that's owed, and wakes when there's something to wait for first.
    pub(super) fn ask_owed(&mut self) {
        let Some(address) = self.in_use.clone().filter(|a| self.prompting(a)) else {
            return;
        };
        let Some(viewer) = self.viewers.get(&address) else {
            return;
        };
        let holding = self.holding(viewer);
        let until = viewer.asking.waits_until().filter(|&at| self.now < at);
        if viewer.asking.owed && !holding && viewer.asking.may_ask(self.now, holding) {
            self.ask_prompt_of(&address);
        } else if let Some(until) = until.filter(|_| !holding) {
            self.wake_at(until);
        }
    }

    fn question(&mut self, address: &str) -> Option<Vec<u8>> {
        if self.mobile.is_none() || !self.prompting(address) {
            return None;
        }
        let viewer = self.viewers.get_mut(address)?;
        self.prompts.question = self.prompts.question.wrapping_add(1);
        viewer.asking.asked = Some(Asked {
            question: self.prompts.question,
            keyed: self.prompts.keyed,
            answered: false,
        });
        viewer.guesses.asked(self.prompts.keyed);
        viewer.asking.doubted = None;
        viewer.asking.owed = false;
        viewer.asking.timed = Some((self.prompts.question, self.now));
        Some(Prompt::question(self.prompts.question))
    }
}
