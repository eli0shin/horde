use std::path::PathBuf;

use herdr_frontend::State;
use herdr_frontend::mobile::Machine;
use herdr_frontend_mobile::boot;
use herdr_frontend_mobile::settings::{
    self, Act, Page, SIZE_MAX, SIZE_MIN, SIZE_STEP, Section, sections,
};
use serde::Serialize;

use super::{Effect, Host, state_of};

#[derive(Serialize)]
pub struct Screen {
    title: String,
    save: Option<&'static str>,
    sections: Vec<Section>,
    size_min: f64,
    size_max: f64,
    size_step: f64,
}

#[derive(Default, Serialize)]
pub struct Next {
    open: Option<Page>,
    pick_fonts: bool,
    share: Option<PathBuf>,
    refused: Option<String>,
    close: bool,
}

impl Host {
    fn state(&self) -> Option<&State> {
        match (&self.layer, &self.start) {
            (Some(layer), _) => Some(&layer.runtime().state),
            (None, Some((_, state))) => Some(state),
            (None, None) => None,
        }
    }

    pub(super) fn state_mut(&mut self) -> Option<&mut State> {
        state_of(&mut self.layer, &mut self.start)
    }

    pub fn settings_screen(&self, page: &Page) -> Option<Screen> {
        let settings = self.state()?.mobile_settings()?;
        Some(Screen {
            title: page.title().to_owned(),
            save: page.save_label(),
            sections: sections(page, &settings, &self.session.boot.log),
            size_min: SIZE_MIN,
            size_max: SIZE_MAX,
            size_step: SIZE_STEP,
        })
    }

    pub fn settings_act(&mut self, act: &Act) -> Next {
        let mut next = Next::default();
        match act {
            Act::AddFontFiles => next.pick_fonts = true,
            Act::ShareLog(machine) => match self.session.boot.log.share(machine.as_deref()) {
                Ok(file) => next.share = Some(file),
                Err(e) => next.refused = Some(e.to_string()),
            },
            Act::Delete(name) => {
                self.delete_machine(name);
                next.close = true;
            }
            act => {
                next.open = self.state().and_then(|s| settings::opens(act, s));
                let copied = self.state_mut().and_then(|s| settings::carry_out(act, s));
                self.effects.extend(copied.map(Effect::Copy));
            }
        }
        self.wake();
        next
    }

    pub fn save_machine(&mut self, page: &Page, fields: &[String]) -> Result<(), String> {
        let Page::Form(machine) = page else {
            return Ok(());
        };
        let Some(layer) = &mut self.layer else {
            return Err("The app is still starting; try again.".into());
        };
        let old = machine.as_ref().map(|m| m.name.as_str());
        let s = &mut layer.runtime_mut().state;
        if let Some(machine) = self.session.save_machine(s, old, fields)? {
            self.switch(Some(machine));
        }
        self.wake();
        Ok(())
    }

    fn delete_machine(&mut self, name: &str) {
        let Some(layer) = &mut self.layer else {
            return;
        };
        if self
            .session
            .delete_machine(&mut layer.runtime_mut().state, name)
        {
            self.switch(None);
        }
    }

    pub(super) fn switch(&mut self, machine: Option<Machine>) {
        let Some(layer) = &mut self.layer else {
            return;
        };
        let rt = layer.runtime_mut();
        self.session.switch(rt, machine, self.waker.clone());
        rt.state.window_sized(self.size.0, self.size.1);
        self.effects.push(Effect::SettingsChanged);
    }

    pub fn font_size(&mut self, size: f32) {
        if let Some(s) = self.state_mut() {
            s.mobile_font_size(size);
        }
        self.wake();
    }

    pub fn import_fonts(&mut self, picked: &[PathBuf]) -> bool {
        let folder = boot::fonts(&self.session.boot.home);
        let Some(family) = settings::import_fonts(picked, &folder) else {
            return false;
        };
        if let Some(s) = self.state_mut() {
            s.mobile_font(Some(family));
        }
        self.wake();
        true
    }

    pub(super) fn see_connections(&mut self) {
        let Some(s) = self.state() else {
            return;
        };
        let relayed = s.model.world().machines().map(|(_, m)| m.reachable());
        let seen = (
            s.mobile_machines(),
            relayed.collect(),
            self.session.boot.log.written(),
        );
        if seen != self.seen {
            self.seen = seen;
            self.effects.push(Effect::SettingsChanged);
        }
    }
}
