use rune::{Key, KeyEvent};
use terminal::Prompt;

use super::{State, wall_ms};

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
/// program has had time to say it's gone.
#[derive(Default)]
pub(super) struct Asking {
    asked: Option<Asked>,
    /// When the last key that went without a question did.
    unasked: Option<f64>,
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
    pub(super) fn forget(&mut self) {
        self.asked = None;
        self.unasked = None;
        self.timed = None;
    }

    fn waits_until(&self) -> Option<f64> {
        let at = self.unasked?;
        let trip = self.trip.map_or(UNMEASURED, |t| t.answered - t.asked);
        let until = at + trip.min(SLOWEST) + trip.clamp(MARGIN, SLOWEST);
        // What a key did shows as long after the answer as the key went after the question.
        let shows = self
            .trip
            .filter(|t| at < t.answered)
            .map(|t| t.answered + (at - t.asked).clamp(0.0, 2.0 * SLOWEST) + MARGIN);
        Some(shows.map_or(until, |shows| until.max(shows)))
    }

    pub(super) fn may_ask(&self, now: f64) -> bool {
        self.asked.as_ref().is_none_or(|asked| asked.answered)
            && self.waits_until().is_none_or(|until| now >= until)
    }

    fn hear(&mut self, ack: u32, now: f64) {
        if let Some((_, asked)) = self.timed.take_if(|(question, _)| *question == ack) {
            self.trip = Some(Trip {
                asked,
                answered: now,
            });
        }
        if let Some(asked) = self.asked.as_mut().filter(|a| a.question == ack) {
            asked.answered = true;
        }
    }

    fn answer(&self, keyed: u64, now: f64) -> Answer {
        match &self.asked {
            Some(asked) if asked.answered && asked.keyed == keyed => Answer::Current,
            _ if self.may_ask(now) => Answer::Stale,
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
        let answer = viewer.asking.answer(self.prompts.keyed, self.now);
        Some(Seen {
            address,
            prompt,
            answer,
        })
    }

    pub fn ask_prompt(&mut self) {
        if let Some(address) = self.in_use.clone() {
            self.ask_prompt_of(&address);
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
        let forgotten =
            prompt.is_none() && (viewer.prompt.is_some() || viewer.asking.asked.is_some());
        match &prompt {
            None => viewer.asking.forget(),
            Some(prompt) => {
                let prompting = prompt.focus.then_some(prompt.pid);
                if prompting.is_none() || viewer.prompting != prompting {
                    viewer.asking.asked = None;
                }
                viewer.prompting = prompting;
                viewer.asking.hear(prompt.ack, self.now);
            }
        }
        viewer.prompt = prompt;
        if forgotten && self.in_use.as_deref() == Some(address) {
            self.ask_prompt_of(address);
        }
    }

    /// Asked without its prompt focused, a program may have given the terminal to an editor, which
    /// takes the question as typing. A program that crashed never says its prompt is gone.
    fn prompting(&self, address: &str) -> bool {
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
        let may_ask = self.viewers.get(address)?.asking.may_ask(now);
        let question = may_ask.then(|| self.question(address)).flatten();
        self.viewers.get_mut(address)?.asking.unasked = question.is_none().then_some(now);
        question
    }

    pub(super) fn wake_to_ask(&mut self) {
        let Some(address) = self.in_use.as_deref().filter(|a| self.prompting(a)) else {
            return;
        };
        let until = self
            .viewers
            .get(address)
            .and_then(|v| v.asking.waits_until());
        if let Some(until) = until.filter(|&until| self.now < until) {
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
        viewer.asking.timed = Some((self.prompts.question, self.now));
        Some(Prompt::question(self.prompts.question))
    }
}
