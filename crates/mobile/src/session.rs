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
        let (_, mut state, connection) = self.boot.state(machine, mobile);
        state.laid_out_as(&rt.state);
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use herdr_frontend::link::Out;
    use herdr_frontend::mobile::{Device, Machines};
    use herdr_frontend::{app, fixtures};
    use rune::Env;

    use super::*;

    #[test]
    fn a_switch_that_never_draws_without_a_terminal_still_sizes_the_new_one() {
        const PHONE: (f32, f32) = (402.0, 874.0);
        let folder = std::env::temp_dir().join(format!("horde-switch-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("state")).unwrap();
        let mut machines = Machines::default();
        machines.add("MacBook", "eli@127.0.0.1:1").unwrap();
        let devbox = machines.add("devbox", "eli@127.0.0.1:1").unwrap().clone();
        machines.last = Some("MacBook".into());
        std::fs::write(folder.join("state/machines.json"), machines.to_json()).unwrap();

        let boot = Boot::new(&folder, Device::Phone, "a phone");
        let (mut session, _, state) = Session::start(boot);
        let mut rt = app().headless_runtime(PHONE, Env::new(true, 2.0));
        rt.state = state;
        let connect = |rt: &mut Runtime<State>| {
            let core = fixtures::demo_core();
            rt.state.window_sized(PHONE.0, PHONE.1);
            rt.state.connect(Box::new(core.clone()));
            rt.state.settle();
            for _ in 0..3 {
                rt.invalidate();
                rt.frame(1.0 / 60.0);
            }
            let core = core.core();
            let resized = core.sent.iter().filter_map(|(address, out)| match out {
                Out::Resize { cols, rows } => Some((address.clone(), *cols, *rows)),
                _ => None,
            });
            resized.collect::<Vec<_>>()
        };
        let first = connect(&mut rt);
        session.switch(&mut rt, Some(devbox), Arc::new(|| {}));
        let second = connect(&mut rt);
        std::fs::remove_dir_all(&folder).unwrap();

        assert!(!first.is_empty());
        assert_eq!(second.last(), first.last());
    }
}
