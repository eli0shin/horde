use crate::action::Popup;
use crate::actions::answer_unsent;
use crate::effect::{Effect, Effects};
use crate::mode::{Mode, PopupState};
use crate::model::Model;
use crate::questions::{self, Behind, Key};

/// What he's in the middle of, for the model of another core to go on with.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    mode: Mode,
    peek: Option<String>,
    questions: questions::Moving,
    peeked_from: Option<Key>,
    question_behind: Option<Behind>,
}

impl Carried {
    pub fn question(&self) -> Option<&Key> {
        self.questions.selected.as_ref()
    }
}

impl Model {
    /// `None` while something is open that means nothing `there`. What he types into it would go
    /// to a terminal instead.
    pub fn carried_to(&self, there: &Model) -> Option<Carried> {
        let id = |here: &str| there.world.address_at(&self.world.place_of(here)?);
        let address = |here: &str| id(here).filter(|id| there.world.is_live(id));
        let question = |key: &Key| {
            let core = self.world.core_of(key.machine.as_deref())?;
            Some(Key {
                machine: there.world.machine_with(core)?,
                ..key.clone()
            })
        };
        let showing = self.questions_showing();
        let mode = match &self.mode {
            Mode::Normal | Mode::Prefix { .. } => self.mode.clone(),
            Mode::Copy(copy) => {
                let mut copy = copy.clone();
                copy.address = address(&copy.address)?;
                Mode::Copy(copy)
            }
            Mode::Popup(PopupState::List(list))
                if list.popup == Popup::Questions && list.copy.is_none() =>
            {
                self.mode.clone()
            }
            Mode::Popup(_) => return None,
        };
        let questions = self.questions.moving(&there.questions, showing, question)?;
        let peek = match &self.peek {
            Some(peek) => Some(address(peek)?),
            None => None,
        };
        let question_behind = self.question_behind.as_ref().and_then(|behind| {
            Some(Behind {
                key: question(&behind.key)?,
                address: id(&behind.address)?,
                file: id(&behind.file)?,
                on_file: behind.on_file,
            })
        });
        Some(Carried {
            mode,
            peek,
            questions,
            peeked_from: self.peeked_from.as_ref().and_then(question),
            question_behind,
        })
    }

    pub(crate) fn go_on(&mut self, carried: Carried, fx: &mut Effects) {
        self.mode = carried.mode;
        self.peek = carried.peek;
        self.peeked_from = carried.peeked_from;
        self.question_behind = carried.question_behind;
        for _ in 0..carried.questions.unsent {
            fx.push(Effect::Toast(answer_unsent("herdr-core isn't connected")));
        }
        self.questions.go_on(carried.questions);
        if self.questions_showing() {
            let lookups = self.questions.lookups();
            self.look_up_questions(lookups, fx);
        }
    }
}
