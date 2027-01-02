use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use herdr_frontend::State;
use herdr_frontend::chats::targeted;
use herdr_frontend::link::Link;
use herdr_frontend::mobile::Machine;
use herdr_frontend::state::Status;
use model::{Carried, Place};
use rune::{Runtime, Waker};

use crate::boot::{Boot, Connection};
use crate::log::{Log, span};
use crate::session::{Session, Waiting};

/// The chosen machine is back sooner than this from any drop it recovers from
/// (`docs/research/durable-transport.md` §10).
pub const PATIENCE: Duration = Duration::from_secs(5);

const GONE: &str = "It was edited or deleted";

const FINDS_ITS_PLACE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reached {
    pub switched: bool,
    pub wake_after: Option<f64>,
}

type Dial = Box<dyn Fn(&Connection) -> Box<dyn Link>>;

pub(crate) struct Reach {
    since: Option<Instant>,
    tries: Vec<Try>,
    refused: Vec<Machine>,
    next: Option<Next>,
    moved: Option<Moved>,
    dial: Dial,
}

impl Default for Reach {
    fn default() -> Reach {
        Reach {
            since: None,
            tries: Vec::new(),
            refused: Vec::new(),
            next: None,
            moved: None,
            dial: Box::new(Connection::link),
        }
    }
}

struct Try {
    machine: Machine,
    dialed: Option<(Connection, Box<dyn Link>)>,
}

impl Drop for Try {
    fn drop(&mut self) {
        if let Some((_, link)) = self.dialed.take() {
            link.close_in_background();
        }
    }
}

impl Try {
    fn connected(&self) -> bool {
        self.dialed
            .as_ref()
            .is_some_and(|(_, link)| link.connected())
    }
}

struct Next {
    machine: Machine,
    by: Instant,
    loading: Option<(Connection, Box<State>)>,
}

impl Drop for Next {
    fn drop(&mut self) {
        if let Some((_, mut state)) = self.loading.take() {
            state.release_link();
        }
    }
}

impl Next {
    fn connected(&self) -> bool {
        self.loading
            .as_ref()
            .is_some_and(|(_, state)| state.status == Status::Connected)
    }
}

struct Moved {
    from: u64,
    to: u64,
    terminals: BTreeMap<String, String>,
}

impl Reach {
    pub(crate) fn stop(&mut self, log: &Log, why: &str) {
        let tried = self.tries.iter().filter(|t| t.connected());
        let next = self.next.iter().filter(|n| n.connected());
        for machine in tried.map(|t| &t.machine).chain(next.map(|n| &n.machine)) {
            log.let_go(&machine.name, why);
        }
        self.since = None;
        self.tries.clear();
        self.refused.clear();
        self.next = None;
    }

    /// Files chosen before a move go to the same terminal after it.
    pub(crate) fn follow(&self, waiting: Waiting) -> Option<Waiting> {
        let Some(moved) = &self.moved else {
            return Some(waiting);
        };
        Some(match waiting {
            Waiting::Files {
                era,
                address,
                uploads,
            } if era == moved.from && targeted(&address).is_none() => Waiting::Files {
                era: moved.to,
                address: moved.terminals.get(&address)?.clone(),
                uploads,
            },
            Waiting::Toast { era, title, body } if era == moved.from => Waiting::Toast {
                era: moved.to,
                title,
                body,
            },
            other => other,
        })
    }

    fn try_all(&mut self, boot: &Boot, others: Vec<Machine>, waker: &Waker) {
        let refused = &mut self.refused;
        self.tries.retain(|t| {
            let answered_no = t.dialed.as_ref().is_some_and(|(_, link)| link.refused());
            if answered_no {
                refused.push(t.machine.clone());
            }
            let gone = !others.contains(&t.machine);
            if gone && t.connected() {
                boot.log.let_go(&t.machine.name, GONE);
            }
            !answered_no && !gone
        });
        for machine in others {
            let known = self.tries.iter().any(|t| t.machine == machine);
            let next = self.next.as_ref().is_some_and(|n| n.machine == machine);
            if known || next || self.refused.contains(&machine) {
                continue;
            }
            let connection = boot.connection(machine.clone());
            let mut link = (self.dial)(&connection);
            link.start(waker.clone());
            self.tries.push(Try {
                machine,
                dialed: Some((connection, link)),
            });
        }
    }
}

impl Session {
    pub fn network_changed(&mut self, state: &mut State) {
        self.reach.stop(&self.boot.log, "The network changed");
        state.network_changed();
    }

    /// Goes over to another saved machine once the chosen one has been out of reach for longer than
    /// a drop takes.
    pub fn reach(&mut self, rt: &mut Runtime<State>, now: Instant, waker: &Waker) -> Reached {
        let reached = self.try_others(rt, now, waker);
        if let Some(mobile) = rt.state.mobile.as_mut() {
            let next = self.reach.next.iter().map(|n| &n.machine.name);
            let tried = self.reach.tries.iter().map(|t| &t.machine.name);
            mobile.trying = tried.chain(next).cloned().collect();
        }
        reached
    }

    fn try_others(&mut self, rt: &mut Runtime<State>, now: Instant, waker: &Waker) -> Reached {
        let connection = self.connection.as_ref().filter(|_| !self.away());
        let Some(chosen) = connection.map(|c| c.machine.name.clone()) else {
            self.reach
                .stop(&self.boot.log, "Horde has no machine to stand in for");
            return Reached::default();
        };
        if rt.state.answered() || rt.state.refused() {
            self.reach
                .stop(&self.boot.log, "The chosen machine answered");
            return Reached::default();
        }
        let since = *self.reach.since.get_or_insert(now);
        let left = (since + PATIENCE).saturating_duration_since(now);
        if !left.is_zero() {
            return Reached {
                switched: false,
                wake_after: Some(left.as_secs_f64()),
            };
        }
        // A first contact trusts whoever answers, so it takes a tap.
        let others: Vec<Machine> = rt.state.mobile().map_or_else(Vec::new, |mobile| {
            let list = mobile.machines.list.iter();
            list.filter(|m| m.name != chosen && m.host_key.is_some())
                .cloned()
                .collect()
        });
        let next = self.reach.next.take();
        self.reach.next = next.filter(|n| {
            let kept = others.contains(&n.machine);
            if !kept && n.connected() {
                self.boot.log.let_go(&n.machine.name, GONE);
            }
            kept
        });
        self.reach.try_all(&self.boot, others, waker);
        if self.reach.next.is_none() {
            self.reach.next = self.load_first(rt, now, waker);
        }
        let Some(mut next) = self.reach.next.take() else {
            return Reached::default();
        };
        let Some((_, state)) = &mut next.loading else {
            return Reached::default();
        };
        state.follow_behind(&rt.state);
        let place = rt.state.place();
        let loaded = state.answered() && (state.model.found(place.as_ref()) || now >= next.by);
        let dropped = matches!(state.status, Status::Down(_)) || now >= next.by && !loaded;
        let carried = rt.state.model.carried_to(&state.model);
        if let Some(carried) = carried.filter(|_| loaded) {
            self.go_over(rt, next, place.as_ref(), carried, now - since);
            return Reached {
                switched: true,
                wake_after: None,
            };
        }
        let left = next.by.saturating_duration_since(now);
        if !dropped {
            self.reach.next = Some(next);
        } else if next.connected() {
            self.boot
                .log
                .let_go(&next.machine.name, "It stopped answering");
        }
        Reached {
            switched: false,
            // Once it's loaded, closing what's open draws a frame.
            wake_after: (dropped || !left.is_zero()).then_some(match dropped {
                true => 0.0,
                false => left.as_secs_f64(),
            }),
        }
    }

    fn load_first(&mut self, rt: &Runtime<State>, now: Instant, waker: &Waker) -> Option<Next> {
        let first = self.reach.tries.iter().position(Try::connected)?;
        let mut first = self.reach.tries.remove(first);
        let (connection, link) = first.dialed.take()?;
        let machine = first.machine.clone();
        let mobile = rt.state.mobile()?.clone();
        let (_, mut state) = self
            .boot
            .state_over(link, Some(machine.name.clone()), mobile);
        state.laid_out_as(&rt.state);
        State::setup(&mut state, waker.clone());
        Some(Next {
            machine,
            by: now + FINDS_ITS_PLACE,
            loading: Some((connection, Box::new(state))),
        })
    }

    fn go_over(
        &mut self,
        rt: &mut Runtime<State>,
        mut next: Next,
        place: Option<&Place>,
        carried: Carried,
        waited: Duration,
    ) {
        let Some((connection, mut state)) = next.loading.take() else {
            return;
        };
        let terminals = state.take_over(&mut rt.state, place, carried);
        rt.state = *state;
        let (log, new) = (&self.boot.log, &connection.machine.name);
        if let Some(Connection { machine: old, .. }) = &self.connection {
            let (old, waited) = (&old.name, span(waited));
            let why = format!("It was out of reach for {waited}, and {new} answered");
            log.let_go(old, &why);
            let why = format!("{old} was out of reach for {waited}");
            log.machine(new, &format!("Horde switched to {new}"), &why);
        }
        self.reach.stop(log, "Another machine answered first");
        self.connection = Some(connection);
        self.era += 1;
        self.reach.moved = Some(Moved {
            from: self.era - 1,
            to: self.era,
            terminals,
        });
        let waiting = std::mem::take(&mut self.waiting);
        self.waiting = waiting
            .into_iter()
            .filter_map(|w| self.reach.follow(w))
            .collect();
    }
}

#[cfg(test)]
mod tests;
