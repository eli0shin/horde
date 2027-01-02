use std::collections::BTreeMap;

use model::{Carried, Event, Place};
use rune::{Key, KeyEvent};

use super::State;
use crate::config::fonts::files::DEFAULT_NAME;
use crate::config::{Config, SETTINGS};
use crate::mobile::{
    Asked, Device, Edit, Ends, Handle, Line, Link, Machine, MachineRow, Mobile, Modifier, Press,
    Request, machines,
};
use terminal::{MouseAction, MouseButton, MouseEvent, SelectAction, SelectEvent, SelectionEnd};

use super::TerminalCommand;
use crate::link::Offline;

pub const NO_MACHINE: &str = "No machine";

impl State {
    pub fn mobile(&self) -> Option<&Mobile> {
        self.mobile.as_deref()
    }

    pub fn set_mobile(&mut self, mobile: Mobile) {
        let name = mobile
            .connected
            .clone()
            .unwrap_or_else(|| NO_MACHINE.to_owned());
        self.model.set_local_name(Some(name));
        let device = match mobile.device {
            _ if cfg!(target_os = "android") => "android",
            Device::Pad => "ipad",
            Device::Phone => "iphone",
        };
        self.model
            .set_window_id(crate::owner::window_id(Some(device)));
        self.model
            .set_links_open_tabs(mobile.device == Device::Phone);
        self.mobile = Some(Box::new(mobile));
        self.offer_chats();
    }

    pub fn mobile_add_machine(&mut self, name: &str, destination: &str) -> Result<Machine, String> {
        let Some(mobile) = self.mobile.as_mut() else {
            return Err("not the phone app".into());
        };
        let added = mobile.machines.add(name, destination)?.clone();
        self.mobile_save_machines();
        Ok(added)
    }

    pub fn mobile_edit_machine(
        &mut self,
        old: &str,
        name: &str,
        destination: &str,
    ) -> Result<Machine, String> {
        let Some(mobile) = self.mobile.as_mut() else {
            return Err("not the phone app".into());
        };
        let edited = mobile.machines.edit(old, name, destination)?.clone();
        if mobile.connected.as_deref() == Some(old) {
            mobile.connected = Some(edited.name.clone());
            self.model.set_local_name(Some(edited.name.clone()));
        }
        self.mobile_save_machines();
        Ok(edited)
    }

    pub fn mobile_machines(&self) -> Vec<MachineRow> {
        let Some(mobile) = self.mobile.as_ref() else {
            return Vec::new();
        };
        let (status, line) = match &self.status {
            super::Status::Connected if self.waiting => ("Connecting…", Line::Connecting),
            super::Status::Connected => ("Connected", Line::Up),
            super::Status::Connecting => ("Connecting…", Line::Connecting),
            super::Status::Down(why) => (why.as_str(), Line::Connecting),
            super::Status::Offline => ("Not connected", Line::Down),
        };
        let row = |m: &Machine| {
            let connected = mobile.connected.as_deref() == Some(m.name.as_str());
            let (status, line) = match connected {
                true => (status, line),
                false if mobile.trying.contains(&m.name) => ("", Line::Connecting),
                false => ("", Line::Down),
            };
            MachineRow {
                name: m.name.clone(),
                destination: m.destination(),
                connected,
                status: status.to_owned(),
                line,
            }
        };
        mobile.machines.list.iter().map(row).collect()
    }

    pub fn mobile_settings(&self) -> Option<crate::mobile::Settings> {
        let mobile = self.mobile.as_ref()?;
        let mut fonts = crate::config::fonts::files::families();
        if !fonts.iter().any(|f| f == DEFAULT_NAME) {
            fonts.insert(0, DEFAULT_NAME.to_owned());
        }
        Some(crate::mobile::Settings {
            font: self.config.settings.font.clone(),
            size: self.config.settings.font_size,
            fonts,
            finished_notifications: self.config.settings.finished_notifications,
            chat_view: self.config.settings.chat_view,
            machines: self.mobile_machines(),
            connected: mobile.connected.clone(),
            relayed: self
                .model
                .world()
                .machines()
                .filter_map(|(key, m)| Some((key.clone()?, m.reachable())))
                .collect(),
            key: mobile.key.clone(),
        })
    }

    pub fn mobile_remove_machine(&mut self, name: &str) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.machines.remove(name);
        }
        self.mobile_save_machines();
    }

    pub fn mobile_pinned(&mut self, name: &str, host_key: &str) {
        let changed = self
            .mobile
            .as_mut()
            .is_some_and(|mobile| mobile.machines.pin(name, host_key));
        if changed {
            self.mobile_save_machines();
        }
    }

    pub fn mobile_save_machines(&self) {
        if let (Some(mobile), Some(home)) = (self.mobile.as_ref(), self.home.as_ref()) {
            home.save(machines::FILE, mobile.machines.to_json());
        }
    }

    pub fn mobile_font_size(&mut self, size: f32) {
        let size = (size * 2.0).round() / 2.0;
        let size = size.clamp(crate::mobile::FONT_MIN, crate::mobile::FONT_MAX);
        if size != self.config.settings.font_size {
            self.write_settings(&[("font_size", serde_json::json!(size))]);
        }
    }

    pub fn mobile_pinch(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.mobile_font_size(self.config.settings.font_size * scale);
        }
    }

    pub fn mobile_font(&mut self, family: Option<String>) {
        let family = family.unwrap_or_else(|| DEFAULT_NAME.to_owned());
        let none = serde_json::Value::Null;
        self.write_settings(&[
            ("font", serde_json::json!(family)),
            ("font_style", none.clone()),
            ("font_style_bold", none.clone()),
            ("font_style_italic", none.clone()),
            ("font_style_bold_italic", none),
        ]);
    }

    pub fn mobile_finished_notifications(&mut self, on: bool) {
        self.write_settings(&[("finished_notifications", serde_json::json!(on))]);
    }

    pub fn mobile_chat_view(&mut self, on: bool) {
        self.write_settings(&[("chat_view", serde_json::json!(on))]);
    }

    fn write_settings(&mut self, keys: &[(&str, serde_json::Value)]) {
        let Some(home) = self.home.as_ref() else {
            return;
        };
        let path = home.config().join(SETTINGS);
        let mut object = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text).ok()
            })
            .unwrap_or_default();
        for (key, value) in keys {
            if value.is_null() {
                object.remove(*key);
            } else {
                object.insert((*key).to_owned(), value.clone());
            }
        }
        let text = serde_json::to_string_pretty(&object).expect("a JSON object serializes");
        if let Err(e) =
            std::fs::create_dir_all(home.config()).and_then(|()| std::fs::write(&path, text))
        {
            eprintln!("horde: can't write {}: {e}", path.display());
            return;
        }
        let config = Config::load(&self.sources, Some(&self.config.settings));
        self.configure(config);
    }

    pub fn mobile_key_bar_key(&mut self, key: Key) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.key_bar_key(key);
        }
    }

    pub fn mobile_tap_modifier(&mut self, m: Modifier, now: f64) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.keybar.tap(m, now);
        }
        self.now = self.now.max(now);
        self.arm_which_key();
    }

    pub(crate) fn rearm_which_key(&mut self) {
        let spent = self
            .mobile
            .as_ref()
            .is_some_and(|mobile| mobile.keybar.armed() == (model::Mods::NONE, false));
        if !spent || !crate::mobile::view::bar_shown(self) {
            self.arm_which_key();
        }
    }

    pub(crate) fn arm_which_key(&mut self) {
        let Some(armed) = self.mobile.as_ref().map(|mobile| mobile.keybar.armed()) else {
            return;
        };
        let (mods, prefix) = match crate::mobile::view::bar_shown(self) {
            true => armed,
            false => (model::Mods::NONE, false),
        };
        if (mods, prefix) != self.model.key_bar() {
            let effects = self
                .model
                .step(self.now, model::Event::KeyBar { mods, prefix });
            for effect in effects {
                self.carry_out(effect);
            }
            self.redraw = true;
        }
    }

    pub fn mobile_typed(&mut self, event: KeyEvent) -> Vec<Press> {
        match self.mobile.as_mut() {
            Some(mobile) => mobile.typed(event),
            None => vec![Press::of(event.key.clone(), event.mods)],
        }
    }

    pub fn mobile_keyboard(&mut self, on: bool) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.keyboard = on;
        }
    }

    pub fn mobile_keyboard_button(&mut self, on: bool, focused: Option<&str>) {
        match focused.filter(|f| crate::view::overlay::is_text_field(f)) {
            Some(field) if !on => self.mobile_keyboard_dismissed(Some(field)),
            _ => {
                self.mobile_tapped();
                if on && self.write_in_chat() {
                    return;
                }
                self.mobile_keyboard(on);
                if on {
                    self.mobile_refocus_answer();
                }
            }
        }
    }

    pub fn mobile_strip(&mut self, strip: Option<crate::mobile::Strip>) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.strip = strip.filter(|_| mobile.device == Device::Phone);
        }
    }

    pub fn mobile_bar_at(&mut self, bottom: Option<f32>) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.bar_at = bottom;
        }
    }

    pub fn mobile_hardware_keyboard(&mut self, connected: bool) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.hardware_keyboard = connected;
        }
        self.mobile_refocus_answer();
        self.arm_which_key();
    }

    pub(crate) fn mobile_answering(&self) -> bool {
        self.mobile.is_some()
            && self
                .model
                .mode()
                .popup()
                .and_then(model::mode::PopupState::popup)
                == Some(model::Popup::Questions)
            && self.model.questions().shown().is_some()
    }

    /// The message to a Pi session, while what's typed goes into it.
    pub fn mobile_message(&self, focused: Option<&str>) -> Option<&rune::TextEdit> {
        let key = self.chat_writing_to()?;
        let writes = focused == Some(&*crate::view::chat::field_key(&key));
        self.mobile.as_ref().filter(|_| writes)?;
        self.chats.drafts.get(&key)
    }

    /// The answer to a question, while what's typed goes into it.
    pub fn mobile_answer(&self, focused: Option<&str>) -> Option<&rune::TextEdit> {
        let copying = |popup: &model::mode::PopupState| popup.copying().is_some();
        let types = self.mobile_answering()
            && focused == Some(crate::view::overlay::FIELD)
            && self.model.questions().withdrawn().is_none()
            && !self.model.mode().popup().is_some_and(copying);
        types.then_some(&self.answer)
    }

    pub(crate) fn mobile_refocus_answer(&mut self) {
        if self.mobile_answering() {
            self.mobile_tapped();
            self.ui.focus = Some(model::Focus::Popup);
        }
    }

    pub fn mobile_finger(&mut self, finger: bool) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.finger = finger;
            mobile.flung = None;
            mobile.strip_coast = None;
        }
    }

    pub fn mobile_on_toast(&mut self, on_toast: bool) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.on_toast = on_toast;
        }
    }

    pub fn mobile_flung(&mut self, velocity: f32) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.flung = Some(velocity);
        }
    }

    pub(crate) fn mobile_strip_fling(&mut self, coast: Option<crate::mobile::StripCoast>) {
        let Some(mobile) = self.mobile.as_mut() else {
            return;
        };
        mobile.strip_coast = coast;
        if let Some(at) = mobile.strip_coast.as_ref().map(|c| c.at) {
            self.wake_at(at);
        }
    }

    pub(crate) fn mobile_strip_coast(&mut self, tx: &mut rune::Tx) {
        use crate::view::{tabs::SCROLL, wheel::Axis};
        let now = tx.clock();
        let Some(mobile) = self.mobile.as_mut() else {
            return;
        };
        let step = mobile.strip_coast.as_mut().and_then(|c| c.step(now));
        let at = self.wheel.offset(SCROLL, Axis::X);
        let (Some(d), Some(at)) = (step, at) else {
            mobile.strip_coast = None;
            return;
        };
        self.wheel.scroll_to(SCROLL, Axis::X, at + d, tx);
        if self.wheel.offset(SCROLL, Axis::X) != Some(at + d) {
            mobile.strip_coast = None;
            return;
        }
        self.wake_at(now + 1.0 / 120.0);
    }

    pub fn mobile_tapped(&mut self) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.dismissed = None;
        }
    }

    pub(crate) fn finger_drag(&mut self, pane: &str, d: &rune::Drag, tx: &mut rune::Tx) -> bool {
        const SLOP: f32 = 8.0;
        let now = tx.clock();
        if d.phase == rune::Phase::Down
            && let Some(mobile) = self.mobile.as_mut()
        {
            mobile.tapped_link = None;
        }
        let Some(mobile) = self.mobile.as_mut().filter(|mobile| mobile.finger) else {
            return false;
        };
        let mut wheel = rune::WheelEvent::default();
        wheel.x = d.x;
        wheel.y = d.y;
        wheel.precise = true;
        match d.phase {
            rune::Phase::Down => {
                mobile.dragged = 0.0;
                mobile.moved = false;
                mobile.velocity = 0.0;
                mobile.moved_at = now;
                mobile.caught = mobile.coast.take().map(|c| c.velocity);
                return true;
            }
            rune::Phase::Move => {
                if !mobile.moved && d.dy.abs() < SLOP && d.dx.abs() < SLOP {
                    return true;
                }
                mobile.moved = true;
                wheel.dy = d.dy - mobile.dragged;
                mobile.dragged = d.dy;
                mobile.track(wheel.dy, now);
                wheel.phase = rune::GesturePhase::Moved;
            }
            _ if d.cancelled() => {
                mobile.moved = false;
                mobile.caught = None;
                return true;
            }
            _ => {
                if !mobile.moved {
                    mobile.caught = None;
                    if mobile.selection.is_some() {
                        self.mobile_clear_selection();
                    } else if !self.tap_link(pane, d) {
                        let picture = self.taps_picture(pane, d);
                        if let Some(mobile) = self.mobile.as_mut().filter(|_| !picture) {
                            mobile.keyboard = true;
                        }
                        self.tap_click(pane, d);
                    }
                    self.after_input(tx);
                    return true;
                }
                wheel.phase = rune::GesturePhase::Ended;
                if let Some(coast) = mobile.flick(pane, now) {
                    mobile.coast = Some(coast);
                    self.wake_at(now);
                }
            }
        }
        self.pane_wheel(pane, &wheel, tx);
        true
    }

    fn tap_click(&mut self, pane: &str, d: &rune::Drag) {
        let Some(address) = self.surface_address(pane) else {
            return;
        };
        let (x, y) = self.grid_px(&address, d.x, d.y);
        let Some(viewer) = self.viewers.get(&address).filter(|v| v.tracks_mouse()) else {
            return;
        };
        viewer.typing.keyed();
        viewer.terminal.clear_selection();
        for event in left_click(x, y) {
            viewer.terminal.mouse(event);
        }
        viewer.terminal.handled(super::ENCODE_WAIT);
    }

    /// Whether the tap is the program's, on a picture it can open.
    fn taps_picture(&self, pane: &str, d: &rune::Drag) -> bool {
        self.surface_address(pane).is_some_and(|address| {
            let (x, y) = self.shown_px(&address, d.x, d.y);
            let viewer = self.viewers.get(&address);
            viewer.is_some_and(|v| v.tracks_mouse() && v.picture_at(x, y))
        })
    }

    fn tap_link(&mut self, pane: &str, d: &rune::Drag) -> bool {
        let Some(address) = self.surface_address(pane) else {
            return false;
        };
        let (x, y) = self.grid_px(&address, d.x, d.y);
        let (sx, sy) = self.shown_px(&address, d.x, d.y);
        let Some(viewer) = self.viewers.get(&address) else {
            return false;
        };
        let tracks = viewer.tracks_mouse();
        let hyperlink = viewer.hyperlink_at(sx, sy).is_some();
        if !hyperlink && (tracks || !viewer.url_text_at(sx, sy)) {
            return false;
        }
        let takes = super::Takes {
            urls: true,
            paths: self.takes_paths(&address),
        };
        let events = if tracks {
            left_click(x, y).to_vec()
        } else {
            Vec::new()
        };
        viewer.typing.keyed();
        viewer
            .terminal
            .click_link(x, y, move |link| takes.link(link), d.clicks > 1, events);
        viewer.terminal.handled(super::ENCODE_WAIT);
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.tapped_link = Some(address);
        }
        true
    }

    pub(crate) fn mobile_tap_answered(&mut self, address: &str, took: bool) {
        let Some(mobile) = self
            .mobile
            .as_mut()
            .filter(|mobile| mobile.tapped_link.as_deref() == Some(address))
        else {
            return;
        };
        mobile.tapped_link = None;
        if !took {
            mobile.keyboard = true;
        }
    }

    pub(crate) fn mobile_coast(&mut self, tx: &mut rune::Tx) {
        let now = tx.clock();
        let Some(mobile) = self.mobile.as_mut() else {
            return;
        };
        let Some((pane, dy)) = mobile.coast.as_mut().and_then(|c| c.step(now)) else {
            mobile.coast = None;
            return;
        };
        let mut wheel = rune::WheelEvent::default();
        wheel.dy = dy;
        wheel.precise = true;
        wheel.momentum = true;
        self.pane_wheel(&pane, &wheel, tx);
        self.wake_at(now + 1.0 / 120.0);
    }

    pub(crate) fn mobile_long_press(&mut self, pane: &str, p: rune::PointerEvent) -> bool {
        if pane == super::PEEK || !self.mobile.as_ref().is_some_and(|mobile| mobile.finger) {
            return false;
        }
        let Some(address) = self.surface_address(pane) else {
            return false;
        };
        let (x, y) = self.grid_px(&address, p.x, p.y);
        let mut select_seq = 0;
        if let Some(viewer) = self.viewers.get(&address) {
            for action in [SelectAction::Press, SelectAction::Release] {
                select_seq = viewer.terminal.select(SelectEvent {
                    clicks: 2,
                    ..SelectEvent::new(action, x, y)
                });
            }
        }
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.selection = Some(pane.to_owned());
            mobile.selected = false;
            mobile.select_seq = select_seq;
        }
        true
    }

    pub fn mobile_selection_ends(&self, pane: &str) -> Option<Ends> {
        let address = self.surface_address(pane)?;
        let viewer = self.viewers.get(&address)?;
        let shown = viewer.pane.as_ref()?;
        let snap = &shown.snapshot;
        let face = self.face(self.scale);
        let rows: Vec<(usize, (u16, u16))> = snap
            .screen
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.selection.map(|cols| (i, cols)))
            .collect();
        let (first, (start_col, _)) = *rows.first()?;
        let (last, (_, end_col)) = *rows.last()?;
        let scale = self.scale;
        let left = shown.padding.left as f32;
        let top = shown.padding.top as f32 + shown.nudge_px(&face);
        let (cw, ch) = (snap.cell_width as f32, snap.cell_height as f32);
        Some(Ends {
            start: (
                (left + f32::from(start_col) * cw) / scale,
                (top + first as f32 * ch) / scale,
            ),
            end: (
                (left + (f32::from(end_col) + 1.0) * cw) / scale,
                (top + last as f32 * ch) / scale,
            ),
            height: ch / scale,
        })
    }

    /// The end being dragged, which can go past the other.
    pub fn mobile_held(&self, pane: &str) -> Option<Handle> {
        let (grabbed, _) = self.mobile.as_ref()?.handle?;
        let address = self.surface_address(pane)?;
        let snap = &self.viewers.get(&address)?.pane.as_ref()?.snapshot;
        Some(match snap.moving {
            Some(SelectionEnd::First) => Handle::Start,
            Some(SelectionEnd::Last) => Handle::End,
            None => grabbed,
        })
    }

    pub fn mobile_handle_drag(
        &mut self,
        pane: &str,
        which: Handle,
        d: &rune::Drag,
        tx: &mut rune::Tx,
    ) {
        let let_go = !matches!(d.phase, rune::Phase::Down | rune::Phase::Move);
        let Some(held) = self.mobile.as_mut().map(|mobile| match let_go {
            true => mobile.handle.take(),
            false => mobile.handle,
        }) else {
            return;
        };
        let Some(address) = self.surface_address(pane) else {
            return;
        };
        let Some(ends) = self.mobile_selection_ends(pane) else {
            return;
        };
        let mid = ends.height / 2.0;
        let (tip, anchor) = match which {
            Handle::Start => (
                (ends.start.0, ends.start.1 + mid),
                (ends.end.0 - 0.5, ends.end.1 + mid),
            ),
            Handle::End => (
                (ends.end.0, ends.end.1 + mid),
                (ends.start.0 + 0.5, ends.start.1 + mid),
            ),
        };
        let from = match (d.phase, held) {
            (rune::Phase::Down, _) => {
                if let Some(mobile) = self.mobile.as_mut() {
                    mobile.handle = Some((which, tip));
                }
                tip
            }
            (_, Some((_, from))) => from,
            (_, None) => return,
        };
        let finger = (from.0 + d.dx, from.1 + d.dy);
        let (fx, fy) = self.grid_px(&address, finger.0, finger.1);
        let Some(viewer) = self.viewers.get(&address) else {
            return;
        };
        match d.phase {
            rune::Phase::Down => {
                let (ax, ay) = self.grid_px(&address, anchor.0, anchor.1);
                viewer
                    .terminal
                    .select(SelectEvent::new(SelectAction::Press, ax, ay));
                let select_seq =
                    viewer
                        .terminal
                        .select(SelectEvent::new(SelectAction::Drag, fx, fy));
                // The press alone clears the selection.
                if let Some(mobile) = self.mobile.as_mut() {
                    mobile.select_seq = select_seq;
                }
            }
            rune::Phase::Move => {
                let select_seq =
                    viewer
                        .terminal
                        .select(SelectEvent::new(SelectAction::Drag, fx, fy));
                // It selects again if the text went just before it.
                if let Some(mobile) = self.mobile.as_mut() {
                    mobile.select_seq = select_seq;
                }
            }
            _ => {
                viewer
                    .terminal
                    .select(SelectEvent::new(SelectAction::Release, fx, fy));
            }
        }
        self.after_input(tx);
    }

    /// Ends the touch selection when the terminal's goes, such as when a key is typed.
    pub(super) fn mobile_follow_selection(&mut self) {
        let Some(mobile) = self.mobile.as_ref() else {
            return;
        };
        let shown = mobile
            .selection
            .as_deref()
            .and_then(|pane| self.surface_address(pane))
            .and_then(|address| self.viewers.get(&address)?.pane.as_ref())
            .map(|pane| &pane.snapshot)
            .filter(|snapshot| snapshot.select_seq >= mobile.select_seq);
        let Some(selected) = shown.map(|snapshot| snapshot.selected) else {
            return;
        };
        if mobile.selected && !selected {
            self.mobile_end_selection();
        } else if let Some(mobile) = self.mobile.as_mut() {
            mobile.selected = selected;
        }
    }

    pub fn mobile_edit(&mut self, edit: Edit, tx: &mut rune::Tx) {
        let Some(pane) = self
            .mobile
            .as_ref()
            .and_then(|mobile| mobile.selection.clone())
        else {
            return;
        };
        let address = self.surface_address(&pane);
        match edit {
            Edit::Copy => {
                if let Some(viewer) = address.as_deref().and_then(|a| self.viewers.get(a)) {
                    viewer.terminal.copy(None);
                    viewer.terminal.clear_selection();
                }
                self.mobile_end_selection();
            }
            Edit::Paste => {
                self.mobile_clear_selection();
                self.mobile_paste(None);
            }
            Edit::SelectAll => {
                if let Some(address) = address {
                    self.terminal_command(
                        &address,
                        TerminalCommand::Action(model::TerminalAction::SelectAll),
                    );
                }
            }
            Edit::More => {
                self.mobile_clear_selection();
                self.step(tx.clock(), model::Action::TerminalMenu(pane));
            }
        }
        self.after_input(tx);
    }

    pub(crate) fn mobile_clear_selection(&mut self) {
        let pane = self
            .mobile
            .as_ref()
            .and_then(|mobile| mobile.selection.clone());
        if let Some(viewer) = pane
            .and_then(|p| self.address_in(&p))
            .and_then(|a| self.viewers.get(&a))
        {
            viewer.terminal.clear_selection();
        }
        self.mobile_end_selection();
    }

    fn mobile_end_selection(&mut self) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.selection = None;
            mobile.selected = false;
            mobile.handle = None;
        }
    }

    pub fn mobile_keyboard_dismissed(&mut self, focused: Option<&str>) {
        if focused.is_some_and(|f| f.starts_with(crate::view::chat::MESSAGE)) {
            self.leave_the_box();
        }
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.keyboard = false;
            mobile.dismissed = Some(focused.unwrap_or_default().to_owned());
        }
    }

    pub fn mobile_keyboard_returned(&mut self, focused: Option<&str>) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.dismissed = None;
            mobile.keyboard |= !focused.is_some_and(crate::view::overlay::is_text_field);
        }
        if !focused.is_some_and(crate::view::overlay::is_text_field) {
            self.write_in_chat();
        }
    }

    pub fn wants_soft_keyboard(&self, focused: Option<&str>) -> bool {
        let Some(mobile) = self
            .mobile
            .as_ref()
            .filter(|_| self.model.pictures().is_none())
        else {
            return false;
        };
        let put_away = mobile.dismissed.as_deref() == Some(focused.unwrap_or_default());
        let field = !put_away && focused.is_some_and(crate::view::overlay::is_text_field);
        let terminal = mobile.keyboard && self.keyboard_surface().is_some() && !self.chat_focused();
        field || terminal
    }

    pub fn mobile_drawer(&self) -> bool {
        self.mobile
            .as_ref()
            .is_some_and(|mobile| crate::mobile::drawer(mobile.device, self.window_points))
    }

    pub fn mobile_sidebar(&mut self, shown: bool, tx: &mut rune::Tx) {
        if self.sidebar.shown().is_some() != shown {
            self.act(model::Action::App(model::AppCommand::ToggleSidebar), tx);
        }
    }

    pub fn mobile_back(&mut self, tx: &mut rune::Tx) {
        if !self.mobile_close_top(tx) {
            self.mobile_sidebar(true, tx);
        }
    }

    fn mobile_close_top(&mut self, tx: &mut rune::Tx) -> bool {
        use model::{Action, CopyAction, Mode, PopupAction};
        if self.chat_tap() {
            return true;
        }
        let Some(mobile) = self.mobile.as_ref() else {
            return false;
        };
        if mobile.selection.is_some() {
            self.mobile_clear_selection();
            self.after_input(tx);
            return true;
        }
        if self.reader_touch().is_some() {
            self.reader_tap();
            return true;
        }
        if mobile.keybar.active() && crate::view::which_key::shown(self).is_some() {
            if let Some(mobile) = self.mobile.as_mut() {
                mobile.keybar.clear();
            }
            self.arm_which_key();
            self.after_input(tx);
            return true;
        }
        match self.model.mode() {
            Mode::Popup(_) => {
                self.act(Action::Popup(PopupAction::Close), tx);
                return true;
            }
            Mode::Copy(_) => {
                self.act(Action::Copy(CopyAction::Quit), tx);
                return true;
            }
            Mode::Prefix { .. } => {
                let escape = KeyEvent {
                    key: Key::Escape,
                    mods: Default::default(),
                };
                return self.keymap_key(&escape, true, tx);
            }
            Mode::Normal => {}
        }
        if self.mobile_drawer() && self.sidebar.shown().is_some() {
            self.mobile_sidebar(false, tx);
            return true;
        }
        let surface = self.keyboard_surface();
        let address = surface.and_then(|pane| self.surface_address(&pane));
        let finding = address.filter(|a| {
            let bar = self.viewers.get(a).and_then(|v| v.find.as_ref());
            bar.is_some_and(|b| b.open)
        });
        if let Some(address) = finding {
            self.close_find(&address, tx);
            return true;
        }
        if self.model.peeked().is_some() {
            self.act(Action::ClosePeek, tx);
            return true;
        }
        false
    }

    pub fn mobile_swiped_left(&mut self, x: f32, tx: &mut rune::Tx) {
        let Some(w) = self
            .sidebar
            .shown()
            .filter(|_| self.model.pictures().is_none())
            .filter(|_| !self.mobile.as_ref().is_some_and(|mobile| mobile.on_toast))
        else {
            return;
        };
        let wide = if self.mobile_drawer() {
            crate::mobile::view::drawer_width(self, w)
        } else {
            w
        };
        if x / self.zoom() <= wide {
            self.mobile_sidebar(false, tx);
        }
    }

    /// Whether this finger's swipe opened the sidebar. Its first `SWIPE` points of travel decide.
    pub(crate) fn mobile_swiped_right(&mut self, d: &rune::Drag, tx: &mut rune::Tx) -> bool {
        use crate::mobile::{Swipe, view::SWIPE};
        let far = d.dx.hypot(d.dy) * self.zoom() >= SWIPE;
        let popup = matches!(self.model.mode(), model::Mode::Popup(_));
        let opens = d.dx > 2.0 * d.dy.abs() && self.sidebar.shown().is_none() && !popup;
        let Some(mobile) = self.mobile.as_mut().filter(|mobile| mobile.finger) else {
            return false;
        };
        if d.phase == rune::Phase::Down {
            mobile.swipe = Swipe::Pending;
        } else if far && !d.cancelled() && mobile.swipe == Swipe::Pending {
            mobile.swipe = if opens { Swipe::Opened } else { Swipe::Other };
            if opens {
                self.mobile_sidebar(true, tx);
                return true;
            }
        }
        mobile.swipe == Swipe::Opened
    }

    pub(crate) fn mobile_opened(&mut self) {
        if self.mobile_drawer() && self.sidebar.shown().is_some() {
            self.app_command(model::AppCommand::ToggleSidebar);
        }
    }

    pub(crate) fn mobile_native_popups(&mut self) {
        if self.mobile.is_none() {
            return;
        }
        let popup = self
            .model
            .mode()
            .popup()
            .and_then(model::mode::PopupState::popup);
        let page = match popup {
            Some(model::Popup::Settings) => Request::OpenSettings,
            Some(model::Popup::Machines | model::Popup::MachineAdd) => Request::OpenMachines,
            _ => return,
        };
        self.step(self.now, model::Action::Popup(model::PopupAction::Close));
        self.mobile_request(page);
    }

    pub fn mobile_request(&mut self, request: Request) {
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.requests.push(request);
        }
    }

    pub(crate) fn mobile_open(&mut self, url: &str, asked: Option<Asked>) -> bool {
        let Some(mobile) = self
            .mobile
            .as_mut()
            .filter(|mobile| mobile.host_opens_links && model::links::device_opens(url))
        else {
            return false;
        };
        mobile.requests.push(Request::Open(Link {
            url: url.to_owned(),
            asked,
        }));
        true
    }

    pub fn mobile_opened_link(&mut self, link: &Link, opened: bool) {
        if !opened {
            self.mobile_error("Can't open the link", "No app on this phone opens it");
        } else if let Some(asked) = &link.asked {
            let answer = self.model.link_opened(&asked.terminal, &asked.nonce);
            self.carry_out(answer);
        }
    }

    pub fn mobile_paste(&mut self, focused: Option<&str>) {
        let chat = self.chat_writing_to().filter(|key| {
            let other = |f: &str| f != crate::view::chat::field_key(key);
            !focused.is_some_and(|f| crate::view::overlay::is_text_field(f) && other(f))
        });
        if let Some(key) = chat {
            self.mobile_request(Request::Paste(crate::chats::target(&key)));
            return;
        }
        if focused.is_some_and(crate::view::overlay::is_text_field) {
            self.mobile_request(Request::PasteField);
            return;
        }
        if matches!(self.model.mode(), model::Mode::Popup(_)) {
            return;
        }
        let Some(address) = self
            .keyboard_surface()
            .and_then(|pane| self.surface_address(&pane))
        else {
            return;
        };
        if let Some(mobile) = self.mobile.as_mut() {
            mobile.requests.push(Request::Paste(address));
        }
    }

    pub fn mobile_share(&mut self) {
        if let Some(key) = self.chat_writing_to() {
            self.mobile_request(Request::Share(crate::chats::target(&key)));
            return;
        }
        let Some(address) = self
            .keyboard_surface()
            .and_then(|pane| self.surface_address(&pane))
        else {
            return;
        };
        self.mobile_request(Request::Share(address));
    }

    pub fn mobile_pasted(&mut self, address: &str, text: &str, tx: &mut rune::Tx) {
        match crate::chats::targeted(address) {
            Some(key) => self.chat_pasted(&key, text),
            None => self.paste_text(address, text),
        }
        self.after_input(tx);
    }

    pub fn mobile_send(
        &mut self,
        address: &str,
        uploads: Vec<crate::link::Upload>,
        tx: &mut rune::Tx,
    ) {
        match crate::chats::targeted(address) {
            Some(key) => self.chat_attach(&key, uploads),
            None => self.send(address, uploads),
        }
        self.after_input(tx);
    }

    pub fn mobile_error(&mut self, title: &str, body: &str) {
        self.toast(model::Toast::new(model::Level::Error, title, body));
    }

    pub fn take_mobile_requests(&mut self) -> Vec<Request> {
        self.mobile
            .as_mut()
            .map(|mobile| std::mem::take(&mut mobile.requests))
            .unwrap_or_default()
    }

    pub fn release_link(&mut self) {
        self.keep_written();
        std::mem::replace(&mut self.link, Box::new(Offline)).close_in_background();
    }

    /// Whether the core has all that was typed.
    pub fn all_arrived(&self) -> bool {
        self.link.in_doubt().is_empty()
    }

    pub fn answered(&self) -> bool {
        self.status == super::Status::Connected && !self.waiting
    }

    pub fn refused(&self) -> bool {
        matches!(self.status, super::Status::Down(_)) && self.link.refused()
    }

    /// The terminal he's on. While the one from the last launch is still to load, that's it, unless
    /// he has started on the one shown meanwhile.
    pub fn place(&self) -> Option<Place> {
        let used = self.model.focused_pane().and_then(|pane| {
            let world = self.model.world();
            let address = world.address_of(&pane)?;
            let viewer = self.viewers.get(address)?;
            viewer.used.get().then(|| world.place_of(address))?
        });
        used.or_else(|| self.model.view().place.clone())
    }

    /// Follows its core while `shown` is the one on screen, attaching and saving nothing.
    pub fn follow_behind(&mut self, shown: &State) {
        if !self.behind {
            self.behind = true;
            self.pause();
            self.window_active = false;
            self.step(shown.now, Event::WindowActive(false));
        }
        self.pump(shown.now);
    }

    /// Goes on from `shown`, which was on the same terminals through another core. Returns where
    /// each of its terminals is now.
    pub fn take_over(
        &mut self,
        shown: &mut State,
        place: Option<&Place>,
        carried: Carried,
    ) -> BTreeMap<String, String> {
        self.now = self.now.max(shown.now);
        self.sidebar = shown.sidebar;
        self.laid_out_as(shown);
        self.behind = false;
        let world = self.model.world();
        let pane = place
            .and_then(|place| world.address_at(place))
            .and_then(|address| world.pane_of(&address));
        if let Some(pane) = pane {
            self.step(self.now, model::Action::FocusPane(pane));
        }
        let (before, world) = (shown.model.world(), self.model.world());
        let moved: BTreeMap<String, String> = before
            .live()
            .filter_map(|t| {
                let here = world.address_at(&before.place_of(&t.address)?)?;
                world.is_live(&here).then(|| (t.address.clone(), here))
            })
            .collect();
        shown.doubt(shown.link.in_doubt());
        for (address, mut viewer) in std::mem::take(&mut shown.viewers) {
            if let Some(here) = moved.get(&address) {
                viewer.address.clone_from(here);
                viewer.lost();
                // Only the core it left can say whether what went out just before got there.
                if viewer.typing.is_cut() || viewer.in_doubt {
                    viewer.forget_input();
                }
                self.viewers.insert(here.clone(), viewer);
            }
        }
        self.prompts = std::mem::take(&mut shown.prompts);
        self.chats_taken_from(shown);
        self.typing_in = shown.typing_in.as_ref().and_then(|a| moved.get(a)).cloned();
        for toast in shown.unsent("herdr-core isn't connected") {
            self.toast(toast);
        }
        if let Some(mut mobile) = shown.mobile.take() {
            mobile.moved_to(self.mobile().and_then(|m| m.connected.as_deref()));
            mobile.selection = mobile.selection.take().and_then(|pane| {
                let address = shown.model.world().address_of(&pane)?;
                self.model.world().pane_of(moved.get(address)?)
            });
            self.set_mobile(*mobile);
        }
        self.resume();
        self.window_active = shown.window_active;
        self.step(self.now, Event::WindowActive(self.window_active));
        self.answer = shown.answer.clone();
        self.answer_for = carried.question().cloned();
        self.step(self.now, Event::Carried(Box::new(carried)));
        let finding = self.model.keyboard_terminal().and_then(|address| {
            let bar = self.viewers.get(address)?.find.as_ref()?;
            (bar.open && bar.edit.focused).then(|| self.surface_of(address))?
        });
        self.ui.focus_key = finding.map(|pane| crate::view::find::field_key(&pane));
        self.save_view();
        self.mobile_save_machines();
        std::mem::replace(&mut shown.link, Box::new(Offline)).abandon_in_background();
        moved
    }

    pub fn pause(&mut self) {
        self.paused = true;
        self.model.set_away(true);
        self.in_use = None;
        for viewer in self.viewers.values_mut() {
            viewer.let_go(self.link.as_mut());
        }
    }

    pub fn resume(&mut self) {
        self.paused = false;
        self.returning = true;
        self.model.set_away(false);
        self.redraw = true;
    }

    pub fn network_changed(&mut self) {
        self.link.network_changed();
    }

    pub fn disconnect(&mut self, why: &str) {
        self.doubt(self.link.in_doubt());
        std::mem::replace(&mut self.link, Box::new(Offline)).close_in_background();
        self.end_sends("the app went to the background before it was sent");
        self.started = false;
        self.lost(why.to_owned());
    }
}

fn left_click(x: f32, y: f32) -> [MouseEvent; 2] {
    [MouseAction::Press, MouseAction::Release].map(|action| MouseEvent {
        action,
        button: Some(MouseButton::Left),
        mods: Default::default(),
        x,
        y,
        any_button_pressed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobile::{AppKey, Device, Machines};

    fn state() -> State {
        let mut s = State::default();
        let mut machines = Machines::default();
        machines.add("MacBook", "eli@macbook.local").unwrap();
        machines.last = Some("MacBook".into());
        s.set_mobile(Mobile::new(Device::Pad, machines, AppKey::default()));
        s
    }

    #[test]
    fn the_core_goes_by_the_connected_machines_name() {
        assert_eq!(state().model.local_name(), "MacBook");
        assert_eq!(State::default().model.local_name(), "This computer");
        let mut s = State::default();
        s.set_mobile(Mobile::new(
            Device::Pad,
            Machines::default(),
            AppKey::default(),
        ));
        assert_eq!(s.model.local_name(), NO_MACHINE);
    }

    #[test]
    fn a_text_field_takes_the_keyboard_and_a_terminal_only_when_tapped() {
        let mut s = state();
        let field = Some(crate::view::overlay::FIELD);
        assert!(s.wants_soft_keyboard(field));
        s.mobile_keyboard_dismissed(field);
        assert!(!s.wants_soft_keyboard(field));
        assert!(s.wants_soft_keyboard(Some("find-pane-1")));
        s.mobile_finger(true);
        assert!(!s.wants_soft_keyboard(field));
        s.mobile_tapped();
        assert!(s.wants_soft_keyboard(field));
        assert!(!s.wants_soft_keyboard(Some("pane-1")));
        s.mobile_keyboard(true);
        assert!(!s.wants_soft_keyboard(Some("pane-1")));
        assert!(!State::default().wants_soft_keyboard(field));
    }

    #[test]
    fn a_keyboard_that_comes_back_by_itself_is_wanted_again() {
        let mut s = state();
        let field = Some(crate::view::overlay::FIELD);
        s.mobile_keyboard_dismissed(field);
        s.mobile_keyboard_returned(field);
        assert!(s.wants_soft_keyboard(field));
        assert!(!s.mobile().unwrap().keyboard, "only the field wanted it");

        s.mobile_keyboard(true);
        s.mobile_keyboard_dismissed(Some("pane-1"));
        s.mobile_keyboard_returned(Some("pane-1"));
        assert!(s.mobile().unwrap().keyboard);
    }

    #[test]
    fn a_machine_is_added_or_refused_with_why() {
        let mut s = state();
        assert!(s.mobile_add_machine("", "devbox").is_err());
        assert_eq!(
            s.mobile_add_machine("", "eli@devbox.local").unwrap().name,
            "devbox"
        );
        assert!(s.mobile_add_machine("devbox", "eli@other").is_err());
        assert!(State::default().mobile_add_machine("", "eli@x").is_err());
    }

    #[test]
    fn the_settings_show_the_font_the_machines_and_an_edit_renames_the_connected_one() {
        let mut s = state();
        let settings = s.mobile_settings().unwrap();
        assert!(settings.fonts.iter().any(|f| f == DEFAULT_NAME));
        assert_eq!(settings.machines.len(), 1);
        assert!(settings.machines[0].connected);
        assert_eq!(settings.machines[0].destination, "eli@macbook.local");
        s.mobile_edit_machine("MacBook", "Laptop", "eli@laptop.local")
            .unwrap();
        assert_eq!(s.model.local_name(), "Laptop");
        let settings = s.mobile_settings().unwrap();
        assert_eq!(settings.connected.as_deref(), Some("Laptop"));
        assert_eq!(settings.machines[0].destination, "eli@laptop.local");
    }

    #[test]
    fn connecting_and_the_key_bar_ask_the_host_once() {
        let mut s = state();
        s.mobile_key_bar_key(Key::Escape);
        s.mobile.as_mut().unwrap().connect("MacBook");
        let requests = s.take_mobile_requests();
        assert!(
            matches!(&requests[..], [Request::Keys(_), Request::Connect(m)] if m.name == "MacBook")
        );
        assert!(s.take_mobile_requests().is_empty());
    }
}
