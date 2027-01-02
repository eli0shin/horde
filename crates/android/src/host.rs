mod settings;

use std::ffi::c_void;
use std::path::Path;
use std::time::Instant;

use herdr_frontend::State;
use herdr_frontend::mobile::view::SWIPE;
use herdr_frontend::mobile::{Device, Link, MachineRow, Request};
use herdr_frontend::state::Attach;
use herdr_frontend_mobile::boot::Boot;
use herdr_frontend_mobile::keys::Raw;
use herdr_frontend_mobile::network::{self, Path as NetworkPath};
use herdr_frontend_mobile::session::{Core, Waiting};
use herdr_frontend_mobile::settings::Page;
use herdr_frontend_mobile::{Session, keys, session};
use ndk::native_window::NativeWindow;
use rune::embed::LayerHost;
use rune::{AppSpec, TouchPhase, Waker};

use crate::corners::clear_of_corners;
use crate::keep;
use crate::pinch::{Pinch, Step};

pub enum Effect {
    Frame,
    WakeAfter(f64),
    Keyboard(bool),
    Copy(String),
    KeepFromBack(Vec<i32>),
    CloseButton(bool),
    OpenSettings(Vec<Page>),
    SettingsChanged,
    PickFonts,
    PasteField,
    Paste(Target),
    PasteImage(Target),
    Share { address: String, at: (f32, f32) },
    Open(Link),
    Keep(i64),
    StopKeeping,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub address: String,
    pub era: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub bars: [f32; 4],
    pub corners: [f32; 4],
    pub keyboard: f32,
}

pub struct Surface {
    pub window: NativeWindow,
    pub size: (f32, f32),
    pub scale: f32,
    pub dark: bool,
}

pub struct Host {
    session: Session,
    start: Option<(AppSpec<State>, State)>,
    layer: Option<LayerHost<State>>,
    window: Option<NativeWindow>,
    size: (f32, f32),
    scale: f32,
    waker: Waker,
    insets: Insets,
    safe: [f32; 4],
    long_press: f64,
    pinch: Pinch,
    pinched_from: f32,
    kept_from_back: Vec<i32>,
    close_button: bool,
    keyboard: bool,
    hardware_keyboard: bool,
    focused: bool,
    launched: Option<Instant>,
    seen: (Vec<MachineRow>, Vec<bool>, u64),
    left: i64,
    network: Option<NetworkPath>,
    picking: Option<u64>,
    effects: Vec<Effect>,
}

fn state_of<'a>(
    layer: &'a mut Option<LayerHost<State>>,
    start: &'a mut Option<(AppSpec<State>, State)>,
) -> Option<&'a mut State> {
    match layer {
        Some(layer) => Some(&mut layer.runtime_mut().state),
        None => start.as_mut().map(|(_, state)| state),
    }
}

impl Host {
    pub fn new(
        folder: &Path,
        device_name: &str,
        system: &str,
        launched: Instant,
        waker: Waker,
    ) -> Host {
        let boot = Boot::new(folder, Device::Phone, device_name, system);
        let (session, spec, mut state) = Session::start(boot);
        if let Some(mobile) = state.mobile.as_mut() {
            mobile.host_opens_links = true;
        }
        Host {
            session,
            start: Some((spec, state)),
            layer: None,
            window: None,
            size: (0.0, 0.0),
            scale: 1.0,
            waker,
            insets: Insets::default(),
            safe: [0.0; 4],
            long_press: 0.0,
            pinch: Pinch::default(),
            pinched_from: 0.0,
            kept_from_back: Vec::new(),
            close_button: false,
            keyboard: false,
            hardware_keyboard: false,
            focused: false,
            launched: Some(launched),
            seen: Default::default(),
            left: 0,
            network: None,
            picking: None,
            effects: Vec::new(),
        }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn view_replaced(&mut self) {
        self.keyboard = false;
        self.kept_from_back.clear();
        self.close_button = false;
        self.pinch = Pinch::default();
    }

    pub fn wake(&mut self) {
        if self.window.is_some() {
            self.effects.push(Effect::Frame);
        }
    }

    pub fn attach(&mut self, surface: Surface) {
        let Surface {
            window,
            size,
            scale,
            dark,
        } = surface;
        self.detach();
        let native = window.ptr().as_ptr().cast::<c_void>();
        let attached = match (&mut self.layer, self.start.take()) {
            (Some(layer), _) => unsafe { layer.attach_native_window(native, size, scale) },
            (None, Some((spec, state))) => unsafe {
                LayerHost::from_native_window(
                    native,
                    &spec,
                    state,
                    size,
                    scale,
                    dark,
                    self.waker.clone(),
                )
            }
            .map(|mut layer| {
                herdr_frontend::embedded_runtime(layer.runtime_mut());
                self.layer = Some(layer);
            }),
            (None, None) => Err("an earlier surface couldn't be drawn on".into()),
        };
        match attached {
            Ok(()) => self.window = Some(window),
            Err(e) => {
                eprintln!("horde: can't draw: {e}");
                return;
            }
        }
        self.resize(size, scale);
        self.apply_long_press();
        self.apply_hardware_keyboard();
        self.apply_focus();
    }

    pub fn detach(&mut self) {
        if let Some(layer) = &mut self.layer {
            layer.detach_surface();
        }
        self.window = None;
    }

    pub fn resize(&mut self, size: (f32, f32), scale: f32) {
        self.size = size;
        self.scale = scale;
        if let Some(layer) = &mut self.layer {
            layer.resize(size, scale);
            layer.runtime_mut().state.window_sized(size.0, size.1);
        }
        self.apply_insets();
    }

    pub fn insets(&mut self, insets: Insets) {
        let hidden = self.insets.keyboard > 0.0 && insets.keyboard <= 0.0;
        let shown = self.insets.keyboard <= 0.0 && insets.keyboard > 0.0;
        self.insets = insets;
        if hidden
            && self.focused
            && self.keyboard
            && !self.hardware_keyboard
            && let Some(layer) = &mut self.layer
        {
            self.keyboard = false;
            let rt = layer.runtime_mut();
            let focused = rt.presented_focus_key().map(str::to_owned);
            rt.state.mobile_keyboard_dismissed(focused.as_deref());
        }
        // Turning the phone takes the keyboard away for a moment, and Android brings it back unasked.
        if shown
            && self.focused
            && !self.keyboard
            && !self.hardware_keyboard
            && let Some(layer) = &mut self.layer
        {
            self.keyboard = true;
            let rt = layer.runtime_mut();
            let focused = rt.presented_focus_key().map(str::to_owned);
            rt.state.mobile_keyboard_returned(focused.as_deref());
        }
        self.apply_insets();
    }

    fn apply_insets(&mut self) {
        self.safe = clear_of_corners(self.size, self.insets.bars, self.insets.corners);
        if let Some(layer) = &mut self.layer {
            let rt = layer.runtime_mut();
            rt.set_safe_area(self.safe);
            rt.set_keyboard_inset(self.insets.keyboard);
        }
        self.wake();
    }

    pub fn long_press(&mut self, secs: f64) {
        self.long_press = secs;
        self.apply_long_press();
    }

    fn apply_long_press(&mut self) {
        if let Some(layer) = &mut self.layer {
            layer.runtime_mut().set_touch_long_press(self.long_press);
        }
    }

    pub fn hardware_keyboard(&mut self, connected: bool) {
        if self.hardware_keyboard && !connected {
            self.ask_for_keyboard_again();
        }
        self.hardware_keyboard = connected;
        self.apply_hardware_keyboard();
    }

    fn apply_hardware_keyboard(&mut self) {
        let connected = self.hardware_keyboard;
        if let Some(layer) = &mut self.layer
            && layer
                .runtime()
                .state
                .mobile()
                .is_some_and(|m| m.hardware_keyboard != connected)
        {
            layer
                .runtime_mut()
                .update(|s, _| s.mobile_hardware_keyboard(connected));
        }
        self.wake();
    }

    pub fn dark(&mut self, dark: bool) {
        if let Some(layer) = &mut self.layer {
            layer.runtime_mut().set_system_dark(dark);
        }
        self.wake();
    }

    // Android put it away for a reason of its own, so it's shown again if it's still wanted.
    fn ask_for_keyboard_again(&mut self) {
        if self.insets.keyboard <= 0.0 {
            self.keyboard = false;
        }
    }

    pub fn focus(&mut self, focused: bool) {
        if focused {
            self.ask_for_keyboard_again();
        }
        self.focused = focused;
        self.apply_focus();
    }

    pub fn leave(&mut self, now: i64) {
        if self.session.away() {
            return;
        }
        let Some(state) = state_of(&mut self.layer, &mut self.start) else {
            return;
        };
        self.left = now;
        if self.session.leave(state) == Core::Kept {
            self.effects.push(Effect::Keep(keep::KEEP_MS));
        }
    }

    pub fn let_go(&mut self) {
        if let Some(state) = state_of(&mut self.layer, &mut self.start) {
            self.session.let_go(state);
        }
        self.effects.push(Effect::StopKeeping);
    }

    pub fn back(&mut self, now: i64) {
        if !self.session.away() {
            return;
        }
        if let Some(state) = state_of(&mut self.layer, &mut self.start) {
            if keep::over(self.left, now) {
                self.session.let_go(state);
            }
            self.session.back(state);
        }
        self.effects.push(Effect::StopKeeping);
        self.wake();
    }

    pub fn network(&mut self, path: NetworkPath) {
        self.session.networks(&path);
        let before = self.network.replace(path.clone());
        if network::matters(before.as_ref(), &path)
            && let Some(layer) = &mut self.layer
        {
            self.session.network_changed(&mut layer.runtime_mut().state);
            self.wake();
        }
    }

    pub fn picked(&mut self, address: String) -> Target {
        let era = self.picking.take().unwrap_or(self.session.era);
        Target { address, era }
    }

    pub fn read(&mut self, read: Vec<Waiting>) {
        for waiting in read {
            self.session.wait(waiting);
        }
        self.wake();
    }

    pub fn opened(&mut self, link: &Link, opened: bool) {
        if let Some(layer) = &mut self.layer {
            layer.runtime_mut().state.mobile_opened_link(link, opened);
        }
        self.wake();
    }

    pub fn failed(&mut self, title: String, body: String) {
        let era = self.session.era;
        self.read(vec![Waiting::Toast { era, title, body }]);
    }

    fn apply_focus(&mut self) {
        let focused = self.focused;
        if let Some(layer) = &mut self.layer {
            let rt = layer.runtime_mut();
            rt.update(|s, tx| State::on_focus(s, focused, tx));
            rt.window_focus(focused);
        }
        self.wake();
    }

    pub fn touch(
        &mut self,
        id: u64,
        phase: TouchPhase,
        at: (f32, f32),
        time: f64,
        sample_ends: bool,
    ) {
        let Some(layer) = &mut self.layer else {
            return;
        };
        let rt = layer.runtime_mut();
        if rt.state.model.pictures().is_some() {
            self.pinch = Pinch::default();
            self.session.touch(rt, id, phase, at, time);
            self.wake();
            return;
        }
        match self.pinch.touch(id, phase, at, sample_ends) {
            Step::Pass => self.session.touch(rt, id, phase, at, time),
            Step::Began(fingers) => {
                for (id, at) in fingers {
                    self.session.touch(rt, id, TouchPhase::Cancelled, at, time);
                }
                self.pinched_from = rt.state.config.settings.font_size;
            }
            Step::Scaled(scale) => rt.state.mobile_font_size(self.pinched_from * scale),
            Step::Taken => {}
        }
        self.wake();
    }

    pub fn swiped_left(&mut self, from: f32, by: f32) {
        if by < SWIPE || self.pinch.pinching() {
            return;
        }
        if let Some(layer) = &mut self.layer {
            let rt = layer.runtime_mut();
            let x = from - self.safe[3];
            rt.update(|s, tx| s.mobile_swiped_left(x, tx));
        }
        self.wake();
    }

    pub fn flung(&mut self, velocity: f32) {
        if let Some(layer) = &mut self.layer {
            let rt = layer.runtime_mut();
            let (_, velocity) = session::in_view(rt, (0.0, velocity));
            rt.state.mobile_flung(velocity);
        }
    }

    pub fn back_pressed(&mut self) {
        if let Some(layer) = &mut self.layer {
            layer.runtime_mut().update(|s, tx| s.mobile_back(tx));
        }
        self.wake();
    }

    pub fn close_pressed(&mut self) {
        if let Some(layer) = &mut self.layer {
            layer.runtime_mut().update(|s, tx| s.close_picture(tx));
        }
        self.wake();
    }

    pub fn typed_key(&mut self, raw: &Raw, down: bool) -> bool {
        let Some(layer) = &mut self.layer else {
            return false;
        };
        let rt = layer.runtime_mut();
        match keys::press(raw) {
            Some(keys::Press::Modifiers(_)) => return true,
            Some(_) if !down => return true,
            Some(keys::Press::Key { event, .. }) => {
                for press in rt.state.mobile_typed(event) {
                    session::send(rt, press);
                }
            }
            None if raw.characters.is_empty() => return false,
            None if down => session::type_text(rt, &raw.characters),
            None => return true,
        }
        self.wake();
        true
    }

    pub fn key(&mut self, raw: &Raw, down: bool, repeat: bool) -> bool {
        let Some(layer) = &mut self.layer else {
            return false;
        };
        let rt = layer.runtime_mut();
        match keys::press(raw) {
            Some(press) => session::deliver(rt, press, down, repeat),
            None if raw.characters.is_empty() => return false,
            None if down => session::type_text(rt, &raw.characters),
            None => return true,
        }
        self.wake();
        true
    }

    pub fn text(&mut self, text: &str) {
        if let Some(layer) = &mut self.layer {
            session::type_text(layer.runtime_mut(), text);
        }
        self.wake();
    }

    pub fn pasted(&mut self, address: Option<&str>, text: String) {
        if text.is_empty() {
            return;
        }
        if let Some(layer) = &mut self.layer {
            let rt = layer.runtime_mut();
            match address {
                Some(address) => rt.update(|s, tx| s.mobile_pasted(address, &text, tx)),
                None => rt.paste(text),
            }
        }
        self.wake();
    }

    pub fn frame(&mut self) {
        if self.window.is_none() {
            return;
        }
        let Some(layer) = &mut self.layer else {
            return;
        };
        let frame = layer.frame();
        let mut asked = self.serve();
        self.keep_from_back();
        let Some(layer) = &mut self.layer else {
            return;
        };
        let rt = layer.runtime_mut();
        self.session.pinned(rt);
        asked |= self.session.unwait(rt);
        let reached = self.session.reach(rt, Instant::now(), &self.waker);
        if reached.switched {
            rt.state.window_sized(self.size.0, self.size.1);
            asked = true;
        }
        let want = rt.state.wants_soft_keyboard(rt.presented_focus_key());
        if want != self.keyboard {
            self.keyboard = want;
            self.effects.push(Effect::Keyboard(want));
        }
        let picture = rt.state.model.pictures().is_some();
        if picture != self.close_button {
            self.close_button = picture;
            self.effects.push(Effect::CloseButton(picture));
        }
        if frame.drew
            && terminal_shown(&rt.state)
            && let Some(launched) = self.launched.take()
        {
            eprintln!(
                "horde: first terminal drawn {} ms after launch",
                launched.elapsed().as_millis()
            );
        }
        let more = asked || frame.animating || rt.has_pending_input();
        self.see_connections();
        if more {
            self.effects.push(Effect::Frame);
        } else {
            let due = [frame.wake_after_secs, reached.wake_after];
            let after = due.into_iter().flatten().reduce(f64::min);
            self.effects.extend(after.map(Effect::WakeAfter));
        }
    }

    fn keep_from_back(&mut self) {
        let Some(layer) = &self.layer else {
            return;
        };
        let rt = layer.runtime();
        let handles = ["mobile-handle-start", "mobile-handle-end"];
        let kept: Vec<i32> = handles
            .iter()
            .filter_map(|key| rt.presented(key))
            .map(|(rect, _)| rt.to_window(rect))
            .flat_map(|[x, y, w, h]| [x, y, x + w, y + h])
            .map(|at| (at * self.scale).round() as i32)
            .collect();
        if kept != self.kept_from_back {
            self.kept_from_back.clone_from(&kept);
            self.effects.push(Effect::KeepFromBack(kept));
        }
    }

    fn serve(&mut self) -> bool {
        let era = self.session.era;
        let requests = self
            .state_mut()
            .map(State::take_mobile_requests)
            .unwrap_or_default();
        let asked = !requests.is_empty();
        for request in requests {
            match request {
                Request::Connect(machine) => self.switch(Some(machine)),
                Request::Copy(text) => self.effects.push(Effect::Copy(text)),
                Request::Open(link) => self.effects.push(Effect::Open(link)),
                Request::Paste(address) => {
                    self.effects.push(Effect::Paste(Target { address, era }));
                }
                Request::PasteImage(address) => {
                    self.effects
                        .push(Effect::PasteImage(Target { address, era }));
                }
                Request::PasteField => self.effects.push(Effect::PasteField),
                Request::Share(address) => {
                    self.picking = Some(era);
                    let key = self.layer.as_ref().and_then(|layer| {
                        let rt = layer.runtime();
                        let button = herdr_frontend::mobile::share_button(&address);
                        rt.presented(button).map(|key| rt.to_window(key.0))
                    });
                    let [x, y, w, _] = key.unwrap_or([0.0, self.size.1, self.size.0, 0.0]);
                    let at = ((x + w / 2.0) * self.scale, y * self.scale);
                    self.effects.push(Effect::Share { address, at });
                }
                Request::Keys(presses) => {
                    if let Some(layer) = &mut self.layer {
                        for press in presses {
                            session::send(layer.runtime_mut(), press);
                        }
                    }
                }
                Request::OpenSettings => {
                    self.effects
                        .push(Effect::OpenSettings(vec![Page::Settings]));
                }
                Request::OpenMachines => {
                    let pages = vec![Page::Settings, Page::Machines];
                    self.effects.push(Effect::OpenSettings(pages));
                }
                Request::ImportFont => self.effects.push(Effect::PickFonts),
            }
        }
        asked
    }
}

fn terminal_shown(state: &State) -> bool {
    let shown = state.model.visible_terminals();
    !shown.is_empty()
        && shown.iter().all(|address| {
            state
                .viewers
                .get(address)
                .is_some_and(|v| v.attach == Attach::Attached && v.pane.is_some())
        })
}
