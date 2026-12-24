mod settings;

use std::ffi::c_void;
use std::path::Path;
use std::time::Instant;

use herdr_frontend::State;
use herdr_frontend::mobile::{Device, Request};
use herdr_frontend::state::{Attach, Status};
use herdr_frontend_mobile::boot::Boot;
use herdr_frontend_mobile::keys::Raw;
use herdr_frontend_mobile::settings::Page;
use herdr_frontend_mobile::{Session, keys, session};
use ndk::native_window::NativeWindow;
use rune::embed::LayerHost;
use rune::{AppSpec, TouchPhase, Waker};

pub enum Effect {
    Frame,
    WakeAfter(f64),
    Keyboard(bool),
    Copy(String),
    Paste(Option<String>),
    OpenSettings(Vec<Page>),
    SettingsChanged,
    PickFonts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub safe: [f32; 4],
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
    waker: Waker,
    insets: Insets,
    keyboard: bool,
    hardware_keyboard: bool,
    focused: bool,
    launched: Option<Instant>,
    seen: (Status, Vec<bool>),
    effects: Vec<Effect>,
}

impl Host {
    pub fn new(folder: &Path, device_name: &str, launched: Instant, waker: Waker) -> Host {
        let boot = Boot::new(folder, Device::Phone, device_name);
        let (session, spec, state) = Session::start(boot);
        Host {
            session,
            start: Some((spec, state)),
            layer: None,
            window: None,
            size: (0.0, 0.0),
            waker,
            insets: Insets::default(),
            keyboard: false,
            hardware_keyboard: false,
            focused: false,
            launched: Some(launched),
            seen: (Status::Offline, Vec::new()),
            effects: Vec::new(),
        }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn view_replaced(&mut self) {
        self.keyboard = false;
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
        self.apply_insets();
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
        if let Some(layer) = &mut self.layer {
            layer.resize(size, scale);
            layer.runtime_mut().state.window_sized(size.0, size.1);
        }
        self.wake();
    }

    pub fn insets(&mut self, insets: Insets) {
        let hidden = self.insets.keyboard > 0.0 && insets.keyboard <= 0.0;
        self.insets = insets;
        if hidden
            && self.keyboard
            && !self.hardware_keyboard
            && let Some(layer) = &mut self.layer
        {
            self.keyboard = false;
            let rt = layer.runtime_mut();
            let focused = rt.presented_focus_key().map(str::to_owned);
            rt.state.mobile_keyboard_dismissed(focused.as_deref());
        }
        self.apply_insets();
    }

    fn apply_insets(&mut self) {
        if let Some(layer) = &mut self.layer {
            let rt = layer.runtime_mut();
            rt.set_safe_area(self.insets.safe);
            rt.set_keyboard_inset(self.insets.keyboard);
        }
        self.wake();
    }

    pub fn hardware_keyboard(&mut self, connected: bool) {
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

    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
        self.apply_focus();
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

    pub fn touch(&mut self, id: u64, phase: TouchPhase, at: (f32, f32), time: f64) {
        if let Some(layer) = &mut self.layer {
            self.session.touch(layer.runtime_mut(), id, phase, at, time);
        }
        self.wake();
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
        let asked = self.serve();
        self.see_connections();
        let Some(layer) = &mut self.layer else {
            return;
        };
        let rt = layer.runtime_mut();
        self.session.pinned(rt);
        let want = rt.state.wants_soft_keyboard(rt.presented_focus_key());
        if want != self.keyboard {
            self.keyboard = want;
            self.effects.push(Effect::Keyboard(want));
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
        if asked || frame.animating || rt.has_pending_input() {
            self.effects.push(Effect::Frame);
        } else if let Some(after) = frame.wake_after_secs {
            self.effects.push(Effect::WakeAfter(after));
        }
    }

    fn serve(&mut self) -> bool {
        let requests = self
            .state_mut()
            .map(State::take_mobile_requests)
            .unwrap_or_default();
        let asked = !requests.is_empty();
        for request in requests {
            match request {
                Request::Connect(machine) => self.switch(Some(machine)),
                Request::Copy(text) => self.effects.push(Effect::Copy(text)),
                Request::Paste(address) => self.effects.push(Effect::Paste(Some(address))),
                Request::PasteField => self.effects.push(Effect::Paste(None)),
                Request::Keys(presses) => {
                    if let Some(layer) = &mut self.layer {
                        for press in presses {
                            session::send(layer.runtime_mut(), press);
                        }
                    }
                }
                Request::PasteImage(_) | Request::Share(_) => {
                    if let Some(s) = self.state_mut() {
                        s.mobile_error(
                            "Not on Android yet",
                            "Horde can't send photos and files from Android yet.",
                        );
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
