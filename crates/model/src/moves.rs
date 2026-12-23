use std::collections::{BTreeMap, BTreeSet};

use herdr_proto::methods::MachineAdd;
use herdr_proto::types::{MachineState, MachineView};
use herdr_proto::{ErrorKind, RpcError};
use herdr_shared::{Raise, machine_of};
use serde::{Deserialize, Serialize};

use crate::effect::{Effect, Effects, Level, Toast};
use crate::machines::{MachineCall, shell_arg};
use crate::model::Model;
use crate::view::SeenRecord;

const RETRY: f64 = 3.0;
const RETRY_MOST: f64 = 30.0;
const RELIST: f64 = 5.0;
const NAME_MOST: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub address: String,
    pub via: bool,
    pub session: Option<String>,
    pub temporary: bool,
}

impl Entry {
    fn of(view: &MachineView) -> Entry {
        let m = &view.machine;
        Entry {
            name: m.name.clone(),
            address: m.target.clone(),
            via: m.via,
            session: m.session.clone(),
            temporary: m.temporary,
        }
    }

    pub fn params(&self) -> MachineAdd {
        let address = Some(self.address.clone());
        let (target, via) = if self.via {
            (None, address)
        } else {
            (address, None)
        };
        MachineAdd {
            target,
            via,
            name: Some(self.name.clone()),
            session: self.session.clone(),
            temporary: self.temporary,
            ..Default::default()
        }
    }

    pub fn command(&self) -> String {
        let mut out = String::from("hc machine add ");
        if self.via {
            out.push_str("--via ");
        }
        out.push_str(&format!(
            "{} --name {}",
            shell_arg(&self.address),
            self.name
        ));
        if let Some(session) = &self.session {
            out.push_str(&format!(" --session {}", shell_arg(session)));
        }
        if self.temporary {
            out.push_str(" --temp");
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Add(Entry),
    Remove(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveCall {
    pub machine: String,
    pub ask: Ask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    New,
    Old,
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Check,
    Uncheck { unusable: Option<String> },
    Remove,
    Add(At),
    Listed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub core: Option<String>,
    pub to: String,
    pub view: MachineView,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Moving {
    old: Entry,
    new: Entry,
    check: String,
    view: MachineView,
    place: usize,
    listed: bool,
    gone: bool,
    step: Step,
    why: Option<String>,
    rounds: u32,
    due: Option<f64>,
}

impl Moving {
    fn new(view: MachineView, to: &str, check: String, place: usize) -> Moving {
        let old = Entry::of(&view);
        Moving {
            new: Entry {
                address: to.to_owned(),
                ..old.clone()
            },
            old,
            check,
            view,
            place,
            listed: true,
            gone: false,
            step: Step::Check,
            why: None,
            rounds: 0,
            due: None,
        }
    }

    fn away(&self) -> bool {
        !matches!(self.step, Step::Check | Step::Uncheck { .. })
    }

    fn ask(&self) -> Option<Ask> {
        Some(match &self.step {
            Step::Check => Ask::Add(Entry {
                name: self.check.clone(),
                temporary: true,
                ..self.new.clone()
            }),
            Step::Uncheck { .. } => Ask::Remove(self.check.clone()),
            Step::Remove => Ask::Remove(self.old.name.clone()),
            Step::Add(At::New) => Ask::Add(self.new.clone()),
            Step::Add(At::Old) => Ask::Add(self.old.clone()),
            Step::Listed => return None,
        })
    }

    fn back(&self) -> bool {
        self.listed && (self.gone || self.view.machine.target != self.old.address)
    }

    fn held(&self) -> MachineView {
        MachineView {
            state: MachineState::Connecting,
            why: None,
            ..self.view.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Away {
    record: SeenRecord,
    gone: bool,
}

fn check_name(machine: &str, n: usize) -> String {
    let end = format!("-check{n}");
    let start: String = machine.chars().take(NAME_MOST - end.len()).collect();
    start + &end
}

fn answers_as(error: &RpcError) -> Option<&str> {
    if error.kind != ErrorKind::AlreadyAdded {
        return None;
    }
    let (_, name) = error
        .message
        .rsplit_once(" already added as ")
        .or_else(|| error.message.rsplit_once(" it looks like a copy of "))?;
    Some(name.trim_matches(|c: char| c.is_whitespace() || c == '"'))
}

fn said(error: &RpcError) -> String {
    let message = match error.message.trim() {
        "" => error.kind.as_str(),
        message => message,
    };
    match error.hint.as_deref().map(str::trim) {
        Some(hint) if !hint.is_empty() => format!("{message}; {hint}"),
        _ => message.to_owned(),
    }
}

impl Model {
    pub fn moving(&self, machine: &str) -> bool {
        self.moves.contains_key(machine)
    }

    pub fn stuck(&self, machine: &str) -> bool {
        self.moves
            .get(machine)
            .is_some_and(|m| m.rounds > 0 && matches!(m.step, Step::Add(_)))
    }

    pub fn not_moved(&self, machine: &str) -> Option<&str> {
        self.not_moved.get(machine).map(String::as_str)
    }

    pub(crate) fn away(&self, id: &str) -> bool {
        machine_of(id)
            .and_then(|m| self.moves.get(m))
            .is_some_and(Moving::away)
    }

    pub(crate) fn start_move(&mut self, machine: &str, to: &str, fx: &mut Effects) {
        let Some(view) = self
            .world
            .machine(Some(machine))
            .and_then(|m| m.status.clone())
        else {
            return;
        };
        let old = Entry::of(&view);
        if to.is_empty() || to == old.address || self.moving(machine) {
            return;
        }
        let taken = |name: &str| self.world.listed_place(name) != usize::MAX;
        let check = (1..)
            .map(|n| check_name(machine, n))
            .find(|name| !taken(name))
            .expect("a name nobody has");
        self.not_moved.remove(machine);
        self.dropped.remove(machine);
        let place = self.world.listed_place(machine);
        self.moves
            .insert(machine.to_owned(), Moving::new(view, to, check, place));
        self.ask(machine, fx);
    }

    pub(crate) fn unfinished_moves(&self) -> BTreeMap<String, Unfinished> {
        let mut out = self.unfinished.clone();
        for (name, moving) in &self.moves {
            if moving.away() && moving.step != Step::Listed {
                let unfinished = Unfinished {
                    core: self.world.core_id().map(str::to_owned),
                    to: moving.new.address.clone(),
                    view: moving.view.clone(),
                };
                out.insert(name.clone(), unfinished);
            }
        }
        out
    }

    pub(crate) fn resume_moves(&mut self, list: &[MachineView], fx: &mut Effects) {
        let core = self.world.core_id().map(str::to_owned);
        let (here, elsewhere) = std::mem::take(&mut self.unfinished)
            .into_iter()
            .partition(|(_, u)| u.core == core);
        self.unfinished = elsewhere;
        for (name, Unfinished { to, view, .. }) in here {
            if list.iter().any(|v| v.machine.name == name) {
                continue;
            }
            let moving = Moving {
                step: Step::Add(At::New),
                listed: false,
                ..Moving::new(view, &to, check_name(&name, 1), usize::MAX)
            };
            self.moves.insert(name.clone(), moving);
            self.ask(&name, fx);
        }
    }

    fn left_from_a_check(&self, machine: &str, name: &str) -> bool {
        (1..10).any(|n| check_name(machine, n) == name) && self.world.is_temporary(name)
    }

    fn ask(&mut self, machine: &str, fx: &mut Effects) {
        let Some(moving) = self.moves.get_mut(machine) else {
            return;
        };
        moving.due = None;
        if let Some(ask) = moving.ask() {
            fx.push(Effect::Machine(MachineCall::Move(MoveCall {
                machine: machine.to_owned(),
                ask,
            })));
        }
    }

    fn take_step(&mut self, machine: &str, step: Step, fx: &mut Effects) {
        if step == Step::Remove {
            self.hold(machine);
        }
        if let Some(moving) = self.moves.get_mut(machine) {
            moving.step = step.clone();
        }
        if step == Step::Remove {
            fx.push(Effect::SaveView);
        }
        self.ask(machine, fx);
    }

    fn ask_later(&mut self, machine: &str, step: Step, fx: &mut Effects) {
        let Some(moving) = self.moves.get_mut(machine) else {
            return;
        };
        let due = self.now + (RETRY * f64::from(moving.rounds.max(1))).min(RETRY_MOST);
        moving.step = step;
        moving.due = Some(due);
        fx.push(Effect::WakeAt(due));
    }

    pub(crate) fn moves_due(&self) -> impl Iterator<Item = f64> {
        self.moves.values().filter_map(|m| m.due)
    }

    pub(crate) fn retry_moves(&mut self, fx: &mut Effects) {
        let due: Vec<String> = self
            .moves
            .iter()
            .filter(|(_, m)| m.due.is_some_and(|due| due <= self.now))
            .map(|(name, _)| name.clone())
            .collect();
        for machine in due {
            if self.moves[&machine].step != Step::Listed {
                self.ask(&machine, fx);
            } else if self.connected {
                self.end_listed(&machine);
            } else {
                self.listed_again(&machine, fx);
            }
        }
    }

    fn hold(&mut self, machine: &str) {
        let Some(m) = self.world.machine_mut(Some(machine)) else {
            return;
        };
        m.mirror.reconnected();
        if let Some(status) = &mut m.status {
            status.state = MachineState::Connecting;
            status.why = None;
        }
        self.retry_at.remove(&Some(machine.to_owned()));
        for t in self.world.live() {
            if machine_of(&t.address) == Some(machine)
                && let Some(agent) = self.attention.get(&t.address)
            {
                let record = SeenRecord {
                    word: agent.word.clone(),
                    seen: agent.seen,
                };
                self.away.insert(
                    t.address.clone(),
                    Away {
                        record,
                        gone: false,
                    },
                );
            }
        }
    }

    fn let_go(&mut self, machine: &str) {
        let Some(moving) = self.moves.remove(machine) else {
            return;
        };
        if moving.away() {
            self.away.retain(|a, _| machine_of(a) != Some(machine));
            if let Some(m) = self.world.machine_mut(Some(machine)) {
                m.status = Some(moving.view);
            }
            self.scan = true;
        }
    }

    pub(crate) fn drop_move(&mut self, machine: &str, fx: &mut Effects) {
        let Some(moving) = self.moves.get(machine) else {
            return;
        };
        let listed = moving.listed;
        if moving.due.is_none() {
            self.dropped.insert(machine.to_owned());
        }
        self.not_moved.remove(machine);
        if listed {
            self.end_listed(machine);
            let remove = MachineCall::Remove(machine.to_owned());
            fx.push(Effect::Machine(remove));
            return;
        }
        self.moves.remove(machine);
        self.away.retain(|a, _| machine_of(a) != Some(machine));
        self.world.forget(machine);
        self.scan = true;
        let done = MachineCall::Remove(machine.to_owned()).done();
        fx.push(Effect::Toast(Toast::new(Level::Success, done, "")));
    }

    fn end_listed(&mut self, machine: &str) {
        let Some(moving) = self.moves.remove(machine) else {
            return;
        };
        if !moving.listed {
            self.world.forget(machine);
        } else if let Some(m) = self.world.machine_mut(Some(machine)) {
            m.status = Some(moving.view);
        }
        self.scan = true;
    }

    pub(crate) fn hold_moving(&mut self, list: &mut Vec<MachineView>) {
        self.moves.retain(|name, moving| {
            if !moving.away() {
                return true;
            }
            let at = list.iter().position(|v| v.machine.name == *name);
            moving.listed = at.is_some();
            moving.gone |= !moving.listed;
            if moving.step == Step::Listed && moving.listed {
                return false;
            }
            match at {
                Some(i) => {
                    moving.view = list[i].clone();
                    list[i] = moving.held();
                }
                None => list.insert(moving.place.min(list.len()), moving.held()),
            }
            true
        });
    }

    pub(crate) fn back_from_move(&mut self, raises: &mut Vec<Raise>) {
        let mut same = BTreeSet::new();
        for (address, mut away) in std::mem::take(&mut self.away) {
            match self.attention.get_mut(&address) {
                Some(agent) if away.gone => {
                    if agent.word == away.record.word {
                        agent.seen = away.record.seen;
                        same.insert(address);
                    }
                    continue;
                }
                Some(_) => {}
                None => away.gone = true,
            }
            self.away.insert(address, away);
        }
        raises.retain(|r| !same.contains(&r.terminal));
    }

    fn listed_again(&mut self, machine: &str, fx: &mut Effects) {
        if self.moves.get(machine).is_some_and(Moving::back) {
            self.end_listed(machine);
            return;
        }
        let due = self.now + RELIST;
        if let Some(moving) = self.moves.get_mut(machine) {
            moving.step = Step::Listed;
            moving.due = Some(due);
            fx.push(Effect::WakeAt(due));
        }
    }

    fn not_moved_to(&mut self, machine: &str, why: &str, fx: &mut Effects) {
        let Some(moving) = self.moves.get(machine) else {
            return;
        };
        let to = &moving.new.address;
        self.not_moved.insert(
            machine.to_owned(),
            format!("Couldn't change the address to {to}: {why}"),
        );
        fx.push(Effect::Toast(Toast::new(
            Level::Error,
            format!("Couldn't change {machine}'s address"),
            why,
        )));
    }

    fn give_up(&mut self, machine: &str, why: &str, fx: &mut Effects) {
        self.not_moved_to(machine, why, fx);
        self.let_go(machine);
    }

    fn added_at(&mut self, machine: &str, at: At, fx: &mut Effects) {
        let Some(moving) = self.moves.get(machine) else {
            return;
        };
        match at {
            At::New => {
                fx.push(Effect::Toast(Toast::new(
                    Level::Success,
                    format!("Changed {machine}'s address"),
                    moving.new.address.clone(),
                )));
                self.not_moved.remove(machine);
            }
            At::Old => {
                let why = moving.why.clone().unwrap_or_default();
                self.not_moved_to(machine, &why, fx);
            }
        }
        self.listed_again(machine, fx);
    }

    fn neither_took(&mut self, machine: &str, why: String, fx: &mut Effects) {
        let Some(moving) = self.moves.get_mut(machine) else {
            return;
        };
        moving.rounds += 1;
        let command = moving.old.command();
        self.not_moved.insert(
            machine.to_owned(),
            format!(
                "herdr-core dropped {machine} and can't add it back yet: {why}. Horde keeps \
                 trying; to do it yourself, run `{command}`."
            ),
        );
        if moving.rounds == 1 {
            fx.push(Effect::Toast(Toast {
                copy: Some(command.clone()),
                ..Toast::new(
                    Level::Error,
                    format!("Can't add {machine} back yet; still trying"),
                    command,
                )
            }));
        }
        self.ask_later(machine, Step::Add(At::New), fx);
    }

    pub(crate) fn move_answered(
        &mut self,
        machine: &str,
        result: Result<(), RpcError>,
        fx: &mut Effects,
    ) {
        let Some(moving) = self.moves.get_mut(machine) else {
            if self.dropped.remove(machine) && result.is_ok() {
                fx.push(Effect::Machine(MachineCall::Move(MoveCall {
                    machine: machine.to_owned(),
                    ask: Ask::Remove(machine.to_owned()),
                })));
            }
            return;
        };
        let step = moving.step.clone();
        let error = result.err();
        let kind = error.as_ref().map(|e| e.kind.clone());
        let why = error.as_ref().map(said).unwrap_or_default();
        let unanswered = kind == Some(ErrorKind::Unavailable);
        match step {
            Step::Check => match (&error, error.as_ref().and_then(answers_as)) {
                (None, _) => self.take_step(machine, Step::Uncheck { unusable: None }, fx),
                (_, Some(name)) if name == machine => self.take_step(machine, Step::Remove, fx),
                (_, Some(left)) if self.left_from_a_check(machine, left) => {
                    if let Some(moving) = self.moves.get_mut(machine) {
                        moving.check = left.to_owned();
                    }
                    self.take_step(machine, Step::Uncheck { unusable: None }, fx);
                }
                (_, Some(other)) => {
                    let why = format!("{other} answers there, and it's already added");
                    self.give_up(machine, &why, fx);
                }
                _ if unanswered => {
                    let unusable = Some(why);
                    self.take_step(machine, Step::Uncheck { unusable }, fx);
                }
                _ => self.give_up(machine, &why, fx),
            },
            Step::Uncheck { unusable } => {
                let left = !matches!(kind, None | Some(ErrorKind::MachineUnknown));
                match unusable.or_else(|| left.then_some(why)) {
                    Some(why) => self.give_up(machine, &why, fx),
                    None => self.take_step(machine, Step::Remove, fx),
                }
            }
            Step::Remove => match kind {
                None | Some(ErrorKind::MachineUnknown) => {
                    self.take_step(machine, Step::Add(At::New), fx);
                }
                _ if unanswered => self.ask_later(machine, Step::Remove, fx),
                _ => self.give_up(machine, &why, fx),
            },
            Step::Add(at) => match kind {
                None => self.added_at(machine, at, fx),
                _ if unanswered => self.ask_later(machine, Step::Add(at), fx),
                Some(ErrorKind::NameTaken) if !moving.listed => {
                    self.ask_later(machine, Step::Add(at), fx);
                }
                Some(ErrorKind::NameTaken) if moving.view.machine.target != moving.old.address => {
                    moving.new.address = moving.view.machine.target.clone();
                    self.added_at(machine, At::New, fx);
                }
                Some(ErrorKind::NameTaken) => {
                    moving
                        .why
                        .get_or_insert("it was added back at its old address".into());
                    self.added_at(machine, At::Old, fx);
                }
                Some(ErrorKind::AlreadyAdded) => {
                    let why = moving.why.clone().unwrap_or(why);
                    self.not_moved_to(machine, &why, fx);
                    self.listed_again(machine, fx);
                }
                _ if at == At::New => {
                    moving.why.get_or_insert(why);
                    self.take_step(machine, Step::Add(At::Old), fx);
                }
                _ => self.neither_took(machine, why, fx),
            },
            Step::Listed => {}
        }
    }
}

pub(crate) type Moves = BTreeMap<String, Moving>;
pub(crate) type AwayAgents = BTreeMap<String, Away>;

#[cfg(test)]
mod tests {
    use super::*;

    fn already(message: &str) -> RpcError {
        RpcError {
            code: -32000,
            message: message.into(),
            kind: ErrorKind::AlreadyAdded,
            hint: None,
            data: Default::default(),
        }
    }

    #[test]
    fn a_refused_add_names_the_machine_that_answered() {
        let same = already("that core is already added as devbox");
        assert_eq!(answers_as(&same), Some("devbox"));
        let copy = already("can@vps answers as devbox's core: it looks like a copy of devbox");
        assert_eq!(answers_as(&copy), Some("devbox"));
        assert_eq!(answers_as(&already("no idea")), None);
        let mut other = same;
        other.kind = ErrorKind::Unreachable;
        assert_eq!(answers_as(&other), None);
    }

    #[test]
    fn the_command_that_adds_a_machine_back_keeps_what_it_had() {
        let mut entry = Entry {
            name: "devbox".into(),
            address: "can@vps".into(),
            via: false,
            session: None,
            temporary: false,
        };
        assert_eq!(entry.command(), "hc machine add can@vps --name devbox");
        entry.via = true;
        entry.address = "wsl.exe -e sh -c".into();
        entry.session = Some("work".into());
        entry.temporary = true;
        assert_eq!(
            entry.command(),
            "hc machine add --via 'wsl.exe -e sh -c' --name devbox --session work --temp"
        );
        let params = entry.params();
        assert_eq!(params.target, None);
        assert_eq!(params.via.as_deref(), Some("wsl.exe -e sh -c"));
    }
}
