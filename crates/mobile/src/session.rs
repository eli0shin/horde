use herdr_frontend::State;
use herdr_frontend::mobile::{Machine, Press};
use rune::{AppSpec, Runtime, TouchPhase, Waker};

use crate::boot::{Boot, Connection};
use crate::keys;

pub struct Session {
    pub boot: Boot,
    pub connection: Option<Connection>,
    pub era: u64,
    landed: Option<(u64, f32, f32)>,
}

impl Session {
    pub fn start(boot: Boot) -> (Session, AppSpec<State>, State) {
        let (spec, state, connection) = boot.state(None, None);
        let session = Session {
            boot,
            connection,
            era: 0,
            landed: None,
        };
        (session, spec, state)
    }

    pub fn switch(&mut self, rt: &mut Runtime<State>, machine: Option<Machine>, waker: Waker) {
        rt.state.release_link();
        let mobile = rt.state.mobile.take().map(|mobile| *mobile);
        let (_, state, connection) = self.boot.state(machine, mobile);
        rt.state = state;
        State::setup(&mut rt.state, waker);
        self.connection = connection;
        self.era += 1;
    }

    pub fn pinned(&mut self, rt: &mut Runtime<State>) {
        let Some(connection) = &mut self.connection else {
            return;
        };
        let pinned = connection.host_key.lock().ok().and_then(|k| k.clone());
        if let Some(key) = pinned
            && connection.machine.host_key.as_deref() != Some(key.as_str())
        {
            rt.state.mobile_pinned(&connection.machine.name, &key);
            connection.machine.host_key = Some(key);
        }
    }

    pub fn land(&mut self, id: u64, x: f32, y: f32) {
        self.landed = Some((id, x, y));
    }

    pub fn lift(&mut self, id: u64, x: f32, y: f32) -> bool {
        const SLOP: f32 = 10.0;
        self.landed
            .take()
            .is_some_and(|(i, lx, ly)| i == id && (x - lx).abs() < SLOP && (y - ly).abs() < SLOP)
    }

    pub fn touch(
        &mut self,
        rt: &mut Runtime<State>,
        id: u64,
        phase: TouchPhase,
        (x, y): (f32, f32),
        time: f64,
    ) {
        match phase {
            TouchPhase::Started => {
                rt.state.mobile_finger(true);
                self.land(id, x, y);
            }
            TouchPhase::Moved => {}
            TouchPhase::Ended => {
                if self.lift(id, x, y) {
                    rt.state.mobile_tapped();
                }
            }
            TouchPhase::Cancelled => self.landed = None,
        }
        rt.touch(id, phase, x, y, time);
    }
}

pub fn send(rt: &mut Runtime<State>, press: Press) {
    match press
        .base
        .and_then(keys::physical_of)
        .or_else(|| keys::physical_of_key(&press.event.key))
    {
        Some(physical) => rt.key_with(press.event, physical, press.base),
        None => rt.key(press.event),
    }
}

pub fn type_text(rt: &mut Runtime<State>, text: &str) {
    for event in keys::typed(text) {
        for press in rt.state.mobile_typed(event) {
            send(rt, press);
        }
    }
}

pub fn deliver(rt: &mut Runtime<State>, press: keys::Press, down: bool, repeat: bool) {
    match press {
        keys::Press::Key {
            event,
            physical,
            base,
        } => {
            let input = rune::PhysicalInput::Key {
                key: physical,
                mods: event.mods,
                pressed: down,
                repeat,
                text: None,
                consumed_mods: Default::default(),
            };
            rt.physical_key_input(input, event, base);
        }
        keys::Press::Modifiers(mods) => rt.update(|s, tx| State::on_modifiers(s, mods, tx)),
    }
}
