use crate::action::Popup;
use crate::actions::answer_unsent;
use crate::effect::{Effect, Effects};
use crate::mode::{Mode, PopupState};
use crate::model::Model;
use crate::questions::{self, Key};

/// What he's in the middle of, for the model of another core to go on with.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    mode: Mode,
    peek: Option<String>,
    questions: questions::Moving,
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
        let address = |here: &str| {
            let address = there.world.address_at(&self.world.place_of(here)?)?;
            there.world.is_live(&address).then_some(address)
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
        let questions = self.questions.moving(&there.questions, showing, |key| {
            let core = self.world.core_of(key.machine.as_deref())?;
            Some(Key {
                machine: there.world.machine_with(core)?,
                ..key.clone()
            })
        })?;
        let peek = match &self.peek {
            Some(peek) => Some(address(peek)?),
            None => None,
        };
        Some(Carried {
            mode,
            peek,
            questions,
        })
    }

    pub(crate) fn go_on(&mut self, carried: Carried, fx: &mut Effects) {
        self.mode = carried.mode;
        self.peek = carried.peek;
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
