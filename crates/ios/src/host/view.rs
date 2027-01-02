use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSArray, NSComparisonResult, NSDefaultRunLoopMode, NSDictionary, NSNotification,
    NSNotificationCenter, NSNumber, NSObject, NSObjectProtocol, NSRange, NSRunLoop, NSSet,
    NSString, NSValue,
};
use objc2_game_controller::{
    GCKeyboard, GCKeyboardDidConnectNotification, GCKeyboardDidDisconnectNotification,
};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange, CAMetalLayer};
use objc2_ui_kit::{
    NSWritingDirection, UIApplication, UIBackgroundTaskIdentifier, UIBackgroundTaskInvalid,
    UICoordinateSpace, UIDevice, UIEvent, UIGestureRecognizerState, UIKeyInput,
    UIKeyboardAnimationDurationUserInfoKey, UIKeyboardAppearance,
    UIKeyboardDidChangeFrameNotification, UIKeyboardFrameBeginUserInfoKey,
    UIKeyboardFrameEndUserInfoKey, UIKeyboardWillChangeFrameNotification, UIPanGestureRecognizer,
    UIPinchGestureRecognizer, UIPress, UIPressesEvent, UIResponder, UIScrollTypeMask,
    UISwipeGestureRecognizer, UISwipeGestureRecognizerDirection, UITextAutocapitalizationType,
    UITextAutocorrectionType, UITextInlinePredictionType, UITextInput,
    UITextInputCurrentInputModeDidChangeNotification, UITextInputDelegate,
    UITextInputStringTokenizer, UITextInputTokenizer, UITextInputTraits, UITextLayoutDirection,
    UITextPosition, UITextRange, UITextSelectionRect, UITextSmartDashesType,
    UITextSmartInsertDeleteType, UITextSmartQuotesType, UITextSpellCheckingType,
    UITextStorageDirection, UITouch, UITouchType, UITraitEnvironment, UIUserInterfaceIdiom,
    UIUserInterfaceStyle, UIView, UIViewController, UIViewControllerTransitionCoordinator,
};
use rune::embed::LayerHost;
use rune::{GesturePhase, MagnifyEvent, TouchPhase, WheelEvent};

use herdr_frontend::State;
use herdr_frontend::mobile::view::HELD_END;
use herdr_frontend::mobile::{Device, Machine, MachineRow, Request};

use herdr_frontend_mobile::boot::{self, Boot};
use herdr_frontend_mobile::keyboard::{Keyboard, Kind, SHORTCUTS_BAR};
use herdr_frontend_mobile::network::Path;
use herdr_frontend_mobile::prompt::{self, Field, Typed};
use herdr_frontend_mobile::session::{Core, Waiting};
use herdr_frontend_mobile::settings::{self, Act, Page, Section};
use herdr_frontend_mobile::{Session, keys, session};

use super::close::CloseButton;
use super::loupe::Loupe;
use super::text;
use super::trace::Trace;

const REPEAT_DELAY: f64 = 0.375;
const REPEAT_EVERY: f64 = 0.09;

/// How Hordex knows Pi's prompt, and the box for an answer, which it treats the same.
const PROMPT: &str = "com.eli0shin.horde.prompt";

static KEEPING: AtomicUsize = AtomicUsize::new(0);

fn end_keeping(mtm: MainThreadMarker) {
    let task: UIBackgroundTaskIdentifier = KEEPING.swap(0, Ordering::AcqRel);
    if task != unsafe { UIBackgroundTaskInvalid } {
        UIApplication::sharedApplication(mtm).endBackgroundTask(task);
    }
}

pub struct Host {
    layer: LayerHost<State>,
    view: Retained<MetalView>,
    link: Retained<CADisplayLink>,
    session: Session,
    trace: Trace,
    timer: Option<f64>,
    pinch: Retained<UIPinchGestureRecognizer>,
    /// What the pinch takes with no picture open.
    pinch_touches: Retained<NSArray<NSNumber>>,
    pinch_from: Option<f32>,
    pinched: f32,
    keyboard_height: f32,
    keyboard: Keyboard,
    held: Option<(keys::Press, u64)>,
    scrolled: (f32, f32),
    seen: (Vec<MachineRow>, u64),
    loupe: Loupe,
    close: CloseButton,
}

impl Host {
    pub fn wake(&mut self) {
        if !self.session.away() {
            self.link.setPaused(false);
        }
    }

    fn tick(&mut self) {
        let frame = self.layer.frame();
        let mut asked = self.serve();
        asked |= self.session.unwait(self.layer.runtime_mut());
        let reached = self
            .session
            .reach(self.layer.runtime_mut(), Instant::now(), &super::waker());
        if reached.switched {
            self.trace.note("over to another machine");
            self.layout();
            asked = true;
        }
        let machines = self.layer.runtime().state.mobile_machines();
        let seen = (machines, self.session.boot.log.written());
        if seen != self.seen {
            self.seen = seen;
            super::settings::refresh_soon();
        }
        self.keyboard();
        self.prompt();
        self.magnify();
        self.picture();
        self.session.pinned(self.layer.runtime_mut());
        self.trace.frame(&self.layer.runtime().state);
        let busy = asked || frame.animating || self.layer.runtime().has_pending_input();
        if !busy {
            self.link.setPaused(true);
            let due = [frame.wake_after_secs, reached.wake_after];
            if let Some(after) = due.into_iter().flatten().reduce(f64::min) {
                self.wake_after(after);
            }
        }
    }

    fn magnify(&mut self) {
        let rt = self.layer.runtime();
        let end = rt.presented(HELD_END).map(|(rect, _)| {
            let [x, y, w, h] = rt.to_window(rect).map(f64::from);
            CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
        });
        self.loupe.follow(&self.view, end);
    }

    fn picture(&mut self) {
        let open = self.layer.runtime().state.model.pictures().is_some();
        if self.close.show(&self.view, open) {
            // Rune takes two fingers on a picture itself, which leaves only a trackpad's pinch.
            let touches = match open {
                true => NSArray::new(),
                false => self.pinch_touches.clone(),
            };
            self.pinch.setAllowedTouchTypes(&touches);
        }
    }

    pub fn close_pressed(&mut self) {
        self.layer.runtime_mut().update(|s, tx| s.close_picture(tx));
        self.wake();
    }

    fn serve(&mut self) -> bool {
        for url in self.layer.runtime_mut().take_url_requests() {
            super::ui::open_url(MainThreadMarker::from(&*self.view), &url);
        }
        let requests = self.layer.runtime_mut().state.take_mobile_requests();
        let mut more = false;
        for request in requests {
            match request {
                Request::Connect(machine) => {
                    self.switch(Some(machine));
                    more = true;
                }
                Request::Copy(text) => super::ui::copy(&text),
                Request::Open(link) => {
                    super::ui::open_url(MainThreadMarker::from(&*self.view), &link.url);
                }
                Request::Paste(address) => more |= self.paste(address, false),
                Request::PasteField => {
                    if let Some(text) = super::ui::pasted().filter(|t| !t.is_empty()) {
                        self.layer.runtime_mut().paste(text);
                        more = true;
                    }
                }
                Request::PasteImage(address) => more |= self.paste(address, true),
                Request::Share(address) => {
                    let rt = self.layer.runtime();
                    let from = rt.presented(herdr_frontend::mobile::share_button(&address));
                    let from = from.map(|p| rt.to_window(p.0));
                    let target = super::share::Target {
                        address,
                        era: self.session.era,
                    };
                    super::share::choose(&self.view, from, target);
                }
                Request::ImportFont => {
                    super::ui::pick_fonts(&self.view, boot::fonts(&self.session.boot.home));
                }
                Request::OpenSettings | Request::OpenMachines => {
                    let pad = self.session.boot.device == Device::Pad;
                    let machines = request == Request::OpenMachines;
                    dispatch2::DispatchQueue::main().exec_async(move || {
                        let root = super::ask_host(|host| {
                            host.view.window().and_then(|w| w.rootViewController())
                        })
                        .flatten();
                        let pages = if machines {
                            vec![Page::Machines]
                        } else {
                            Vec::new()
                        };
                        if let Some(root) = root {
                            super::settings::open_at(&root, pad, &pages);
                        }
                    });
                }
                Request::Keys(presses) => {
                    for press in presses {
                        session::send(self.layer.runtime_mut(), press);
                    }
                    more = true;
                }
            }
        }
        more
    }

    fn switch(&mut self, machine: Option<Machine>) {
        self.session
            .switch(self.layer.runtime_mut(), machine, super::waker());
        self.layout();
        super::settings::refresh_soon();
    }

    fn keyboard(&mut self) {
        let rt = self.layer.runtime();
        let want = rt.state.wants_soft_keyboard(rt.presented_focus_key());
        if self.view.set_soft_keyboard(want) {
            self.apply_keyboard_inset();
        }
    }

    fn prompt(&mut self) {
        let view = &self.view.ivars();
        let rt = self.layer.runtime_mut();
        let hardware = rt.state.mobile().is_some_and(|m| m.hardware_keyboard);
        let on_screen = !hardware || self.keyboard_height > SHORTCUTS_BAR;
        let news = prompt::turn(&view.field, rt, view.soft.get() && on_screen);
        let caret = prompt::caret(rt).unwrap_or_default();
        view.caret.set(caret.map(|v| v * rt.zoom()));
        // In this order: told of the text first, a third-party keyboard gets the traits one change late.
        if news.traits {
            self.view.reloadInputViews();
        }
        if news.text {
            self.view.text_changed();
        }
        if news.traits {
            self.apply_keyboard_inset();
        }
    }

    fn apply_keyboard_inset(&mut self) {
        let view = self.view.ivars();
        let covers = if view.soft.get() {
            self.keyboard_height
        } else {
            0.0
        };
        let kind = Kind {
            prompt: view.field.borrow().traits().prompt,
            language: self.view.language(),
        };
        let hinge = super::strip::hinge(&self.view);
        let place = self.keyboard.place(covers, hinge, kind);
        let rt = self.layer.runtime_mut();
        rt.set_keyboard_inset(place.inset);
        if rt
            .state
            .mobile()
            .is_some_and(|mobile| mobile.bar_at != place.bar_at)
        {
            rt.update(|s, _| s.mobile_bar_at(place.bar_at));
        }
        self.wake();
    }

    fn wake_after(&mut self, secs: f64) {
        let now = self.link.timestamp();
        let due = now + secs.max(0.0);
        if self.timer.is_some_and(|t| t <= due && t > now) {
            return;
        }
        self.timer = Some(due);
        let Ok(when) = dispatch2::DispatchTime::try_from(Duration::from_secs_f64(secs.max(0.001)))
        else {
            return;
        };
        let _ = dispatch2::DispatchQueue::main().after(when, || {
            super::with_host(|host| {
                host.timer = None;
                host.wake();
            });
        });
    }

    fn layout(&mut self) {
        let bounds = self.view.bounds();
        let scale = self.view.contentScaleFactor() as f32;
        let strip = super::strip::of(&self.view, self.view.ivars().corners.get().map(|v| &**v));
        let size = (bounds.size.width as f32, bounds.size.height as f32);
        self.layer.resize(size, scale);
        let rt = self.layer.runtime_mut();
        rt.set_safe_area(super::strip::insets(self.view.safeAreaInsets()));
        if rt
            .state
            .mobile()
            .is_some_and(|mobile| mobile.strip != strip)
        {
            rt.update(|s, _| s.mobile_strip(strip));
        }
        rt.state.window_sized(size.0, size.1);
        if self.keyboard_height > 0.0
            && let Some(covers) = super::strip::keyboard(&self.view)
        {
            self.keyboard_height = covers;
        }
        self.apply_keyboard_inset();
    }

    pub fn background(&mut self, background: bool) {
        if self.session.away() == background {
            return;
        }
        let mtm = MainThreadMarker::from(&*self.view);
        if background {
            self.held = None;
            self.loupe.follow(&self.view, None);
            self.link.setPaused(true);
            self.trace.start("background", &self.layer.runtime().state);
            self.keep_core(mtm);
        } else {
            end_keeping(mtm);
            let core = self.session.back(&mut self.layer.runtime_mut().state);
            let what = match core {
                Some(Core::LetGo) => "back, connecting",
                _ => "back, core kept",
            };
            self.trace.start(what, &self.layer.runtime().state);
            self.layout();
            self.hardware_keyboard_changed();
        }
    }

    fn keep_core(&mut self, mtm: MainThreadMarker) {
        if self.session.leave(&mut self.layer.runtime_mut().state) == Core::LetGo {
            self.trace.note("core let go");
            return;
        }
        let expired = RcBlock::new(move || {
            super::with_host(Host::let_go);
            end_keeping(mtm);
        });
        let name = NSString::from_str("horde: the core's connection");
        let task = UIApplication::sharedApplication(mtm)
            .beginBackgroundTaskWithName_expirationHandler(Some(&name), Some(&expired));
        if task == unsafe { UIBackgroundTaskInvalid } {
            self.let_go();
        } else {
            KEEPING.store(task, Ordering::Release);
        }
    }

    fn let_go(&mut self) {
        if self.session.let_go(&mut self.layer.runtime_mut().state) {
            self.trace.note("core let go");
        }
    }

    pub fn path_reported(&mut self, path: &Path, described: &str, matters: bool) {
        self.session.networks(path);
        self.trace.note(&format!(
            "path: satisfied {}, interfaces [{}], {described}, matters {matters}",
            path.satisfied,
            path.interfaces.join(", ")
        ));
    }

    pub fn network_changed(&mut self, path: &Path) {
        let what = format!("network: {}", path.interfaces.join(", "));
        self.session
            .network_changed(&mut self.layer.runtime_mut().state);
        self.trace.start(&what, &self.layer.runtime().state);
        self.wake();
    }

    pub fn active(&mut self, active: bool) {
        self.layer
            .runtime_mut()
            .update(|s, tx| State::on_focus(s, active, tx));
        self.layer.runtime_mut().window_focus(active);
        self.wake();
    }

    fn touch(&mut self, id: u64, phase: TouchPhase, x: f32, y: f32, time: f64) {
        self.session
            .touch(self.layer.runtime_mut(), id, phase, (x, y), time);
        self.wake();
    }

    fn pointer(&mut self, phase: TouchPhase, x: f32, y: f32) {
        let rt = self.layer.runtime_mut();
        let (view_x, view_y) = session::in_view(rt, (x, y));
        match phase {
            TouchPhase::Started => {
                rt.state.mobile_finger(false);
                self.session.land(rt, 0, x, y);
                rt.pointer_move(view_x, view_y);
                rt.pointer_down(view_x, view_y);
            }
            TouchPhase::Moved => rt.pointer_move(view_x, view_y),
            TouchPhase::Ended => {
                if self.session.lift(0, x, y) {
                    rt.state.mobile_tapped();
                }
                rt.pointer_up(view_x, view_y)
            }
            TouchPhase::Cancelled => rt.cancel_pointer(),
        }
        self.wake();
    }

    fn scroll(
        &mut self,
        state: UIGestureRecognizerState,
        at: (f32, f32),
        moved: (f32, f32),
        flags: u32,
    ) {
        let rt = self.layer.runtime_mut();
        let mods = match rt.state.model.pictures() {
            Some(_) => keys::mods(flags),
            None => Default::default(),
        };
        let (phase, delta) = match state {
            UIGestureRecognizerState::Began => {
                rt.state.mobile_finger(false);
                (GesturePhase::Began, moved)
            }
            UIGestureRecognizerState::Changed => (
                GesturePhase::Moved,
                (moved.0 - self.scrolled.0, moved.1 - self.scrolled.1),
            ),
            _ => (GesturePhase::Ended, (0.0, 0.0)),
        };
        self.scrolled = if phase == GesturePhase::Ended {
            (0.0, 0.0)
        } else {
            moved
        };
        let at = session::in_view(rt, at);
        let delta = session::in_view(rt, delta);
        rt.wheel_event(
            WheelEvent::new(delta.0, delta.1)
                .at(at.0, at.1)
                .mods(mods)
                .precise(true)
                .phase(phase),
        );
        self.wake();
    }

    fn pinch(&mut self, state: UIGestureRecognizerState, scale: f32, at: (f32, f32)) {
        let rt = self.layer.runtime_mut();
        if rt.state.model.pictures().is_some() {
            let (phase, before) = match state {
                UIGestureRecognizerState::Began => (GesturePhase::Began, 1.0),
                UIGestureRecognizerState::Changed => (GesturePhase::Moved, self.pinched),
                _ => (GesturePhase::Ended, scale),
            };
            self.pinched = scale;
            let at = session::in_view(rt, at);
            rt.magnify_event(
                MagnifyEvent::new(scale / before.max(0.01) - 1.0)
                    .at(at.0, at.1)
                    .phase(phase),
            );
            self.wake();
            return;
        }
        let s = &mut rt.state;
        match state {
            UIGestureRecognizerState::Began => self.pinch_from = Some(s.config.settings.font_size),
            UIGestureRecognizerState::Changed => {
                if let Some(from) = self.pinch_from {
                    s.mobile_font_size(from * scale);
                }
            }
            _ => self.pinch_from = None,
        }
        self.wake();
    }

    fn key(&mut self, press: keys::Press, down: bool) {
        if let keys::Press::Key { physical, .. } = &press {
            if down {
                let turn = self.held.as_ref().map_or(0, |(_, t)| t + 1);
                self.held = Some((press.clone(), turn));
                self.repeat_after(turn, REPEAT_DELAY);
            } else if self.held.as_ref().is_some_and(
                |(p, _)| matches!(p, keys::Press::Key { physical: h, .. } if h == physical),
            ) {
                self.held = None;
            }
        }
        self.deliver(press, down, false);
    }

    fn deliver(&mut self, press: keys::Press, down: bool, repeat: bool) {
        session::deliver(self.layer.runtime_mut(), press, down, repeat);
        self.wake();
    }

    fn repeat_after(&self, turn: u64, secs: f64) {
        let Ok(when) = dispatch2::DispatchTime::try_from(Duration::from_secs_f64(secs)) else {
            return;
        };
        let _ = dispatch2::DispatchQueue::main().after(when, move || {
            super::with_host(move |host| {
                let Some((press, t)) = host.held.clone() else {
                    return;
                };
                if t != turn || host.session.away() {
                    return;
                }
                host.deliver(press, true, true);
                host.repeat_after(turn, REPEAT_EVERY);
            });
        });
    }

    fn typed(&mut self, typed: Typed) {
        prompt::enter(&self.view.ivars().field, self.layer.runtime_mut(), typed);
        self.wake();
    }

    fn compose(&mut self, text: String) {
        self.layer
            .runtime_mut()
            .ime(rune::Ime::Preedit(text, None, Vec::new()));
        self.wake();
    }

    pub fn settings_sections(&self, page: &Page) -> Option<Vec<Section>> {
        let settings = self.layer.runtime().state.mobile_settings()?;
        Some(settings::sections(page, &settings, &self.session.boot.log))
    }

    pub fn share_log(&self, machine: Option<&str>) -> Result<PathBuf, String> {
        self.session
            .boot
            .log
            .share(machine)
            .map_err(|e| e.to_string())
    }

    pub fn settings_open(&self, act: &Act) -> Option<Page> {
        settings::opens(act, &self.layer.runtime().state)
    }

    pub fn save_machine(&mut self, old: Option<&str>, fields: &[String]) -> Result<(), String> {
        let s = &mut self.layer.runtime_mut().state;
        if let Some(machine) = self.session.save_machine(s, old, fields)? {
            self.switch(Some(machine));
        }
        self.wake();
        Ok(())
    }

    pub fn delete_machine(&mut self, name: &str) {
        let s = &mut self.layer.runtime_mut().state;
        if self.session.delete_machine(s, name) {
            self.switch(None);
        }
        self.wake();
    }

    pub fn font_size(&mut self, size: f32) {
        self.layer.runtime_mut().state.mobile_font_size(size);
        self.wake();
    }

    pub fn pick_fonts_from(&self, page: &objc2_ui_kit::UIViewController) {
        super::ui::pick_fonts_over(page, boot::fonts(&self.session.boot.home));
    }

    pub fn settings_act(&mut self, act: &Act) {
        if let Some(text) = settings::carry_out(act, &mut self.layer.runtime_mut().state) {
            super::ui::copy(&text);
        }
        self.wake();
    }

    fn paste(&mut self, address: String, image_only: bool) -> bool {
        let Some(text) = super::send::paste(address.clone(), image_only, self.session.era) else {
            return false;
        };
        self.layer
            .runtime_mut()
            .update(|s, tx| s.mobile_pasted(&address, &text, tx));
        true
    }

    pub fn send_files(
        &mut self,
        era: u64,
        address: &str,
        uploads: Vec<herdr_frontend::link::Upload>,
    ) {
        self.wait(Waiting::Files {
            era,
            address: address.to_owned(),
            uploads,
        });
    }

    pub fn toast_error(&mut self, era: u64, title: &str, body: &str) {
        self.wait(Waiting::Toast {
            era,
            title: title.to_owned(),
            body: body.to_owned(),
        });
    }

    fn wait(&mut self, waiting: Waiting) {
        self.session.wait(waiting);
        self.session.unwait(self.layer.runtime_mut());
        self.wake();
    }

    pub fn fonts_imported(&mut self, family: String) {
        self.layer.runtime_mut().state.mobile_font(Some(family));
        self.wake();
    }

    fn keyboard_inset(&mut self, points: f32, before: Option<((f32, f32), f64)>, by_horde: bool) {
        self.keyboard_height = points;
        if points <= 0.0
            && let Some((edges, secs)) = before
        {
            let hinge = super::strip::hinge(&self.view);
            self.keyboard.left(edges, secs, hinge, Instant::now());
        }
        if !by_horde {
            self.keyboard_away();
        }
        self.apply_keyboard_inset();
    }

    /// A keyboard away without Horde having asked was put away by the person, unless the phone is
    /// turning and it comes back.
    fn keyboard_away(&mut self) {
        if self.keyboard_height > 0.0 || !self.view.ivars().soft.get() || hardware_keyboard() {
            return;
        }
        if let Some(left) = self.keyboard.may_return(Instant::now())
            && let Ok(when) = dispatch2::DispatchTime::try_from(left)
        {
            let _ = dispatch2::DispatchQueue::main().after(when, || {
                super::with_host(|host| {
                    host.keyboard_away();
                    host.wake();
                });
            });
            return;
        }
        let rt = self.layer.runtime_mut();
        let focused = rt.presented_focus_key().map(str::to_owned);
        rt.state.mobile_keyboard_dismissed(focused.as_deref());
    }

    fn turns(&mut self) {
        self.keyboard.turns(Instant::now());
    }

    fn hardware_keyboard_changed(&mut self) {
        let connected = hardware_keyboard();
        let rt = self.layer.runtime_mut();
        if rt
            .state
            .mobile()
            .is_some_and(|i| i.hardware_keyboard != connected)
        {
            rt.update(|s, _| s.mobile_hardware_keyboard(connected));
            self.wake();
        }
    }
}

fn support_folder() -> PathBuf {
    std::env::var_os("HOME")
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
        .join("Library/Application Support/horde")
}

fn hardware_keyboard() -> bool {
    unsafe { GCKeyboard::coalescedKeyboard() }.is_some()
}

define_class!(
    #[unsafe(super(UIViewController, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HerdrViewController"]
    pub struct Controller;

    impl Controller {
        #[unsafe(method(loadView))]
        fn load_view(&self) {
            let view = MetalView::new(self.mtm());
            let _: () = unsafe { msg_send![self, setView: &*view] };
        }

        #[unsafe(method(viewDidLayoutSubviews))]
        fn view_did_layout_subviews(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidLayoutSubviews] };
            if let Some(view) = self.view().and_then(|v| v.downcast::<MetalView>().ok()) {
                view.start();
            }
            super::ask_host(Host::layout);
        }

        #[unsafe(method(viewWillTransitionToSize:withTransitionCoordinator:))]
        fn view_will_transition(
            &self,
            size: CGSize,
            coordinator: &ProtocolObject<dyn UIViewControllerTransitionCoordinator>,
        ) {
            super::with_host(Host::turns);
            let _: () = unsafe {
                msg_send![super(self), viewWillTransitionToSize: size, withTransitionCoordinator: coordinator]
            };
        }

        #[unsafe(method(viewSafeAreaInsetsDidChange))]
        fn view_safe_area_insets_did_change(&self) {
            let _: () = unsafe { msg_send![super(self), viewSafeAreaInsetsDidChange] };
            super::ask_host(Host::layout);
        }

        #[unsafe(method(viewDidAppear:))]
        fn view_did_appear(&self, animated: bool) {
            let _: () = unsafe { msg_send![super(self), viewDidAppear: animated] };
            if let Some(view) = self.view() {
                view.becomeFirstResponder();
            }
        }

        #[unsafe(method(prefersHomeIndicatorAutoHidden))]
        fn prefers_home_indicator_auto_hidden(&self) -> bool {
            true
        }
    }
);

impl Controller {
    pub fn new(mtm: MainThreadMarker) -> Retained<Controller> {
        unsafe { msg_send![Controller::alloc(mtm), init] }
    }
}

pub struct ViewIvars {
    started: Cell<bool>,
    soft: Cell<bool>,
    none: RefCell<Option<Retained<UIView>>>,
    corners: OnceCell<Retained<UIView>>,
    field: RefCell<Field>,
    caret: Cell<[f32; 4]>,
    delegate: RefCell<Option<Weak<ProtocolObject<dyn UITextInputDelegate>>>>,
    tokenizer: OnceCell<Retained<UITextInputStringTokenizer>>,
}

define_class!(
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HerdrMetalView"]
    #[ivars = ViewIvars]
    pub struct MetalView;

    impl MetalView {
        #[unsafe(method(layerClass))]
        fn layer_class() -> &'static AnyClass {
            CAMetalLayer::class()
        }

        #[unsafe(method(canBecomeFirstResponder))]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method_id(inputView))]
        fn input_view(&self) -> Option<Retained<UIView>> {
            if self.ivars().soft.get() {
                None
            } else {
                self.ivars().none.borrow().clone()
            }
        }

        #[unsafe(method(step:))]
        fn step(&self, _link: &CADisplayLink) {
            super::with_host(Host::tick);
        }

        #[unsafe(method(pinch:))]
        fn pinch(&self, recognizer: &UIPinchGestureRecognizer) {
            let state = recognizer.state();
            let scale = recognizer.scale() as f32;
            let at = recognizer.locationInView(Some(self));
            super::with_host(move |host| host.pinch(state, scale, (at.x as f32, at.y as f32)));
        }

        #[unsafe(method(closePicture:))]
        fn close_picture(&self, _button: &AnyObject) {
            super::with_host(Host::close_pressed);
        }

        #[unsafe(method(scroll:))]
        fn scroll(&self, recognizer: &UIPanGestureRecognizer) {
            let state = recognizer.state();
            let at = recognizer.locationInView(Some(self));
            let moved = recognizer.translationInView(Some(self));
            let flags = recognizer.modifierFlags().0 as u32;
            super::with_host(move |host| {
                host.scroll(
                    state,
                    (at.x as f32, at.y as f32),
                    (moved.x as f32, moved.y as f32),
                    flags,
                )
            });
        }

        #[unsafe(method(swipeLeft:))]
        fn swipe_left(&self, recognizer: &UISwipeGestureRecognizer) {
            let at = recognizer.locationInView(Some(self));
            let safe = super::strip::insets(self.safeAreaInsets());
            super::with_host(move |host| {
                let strip = host.layer.runtime().state.mobile().and_then(|mobile| mobile.strip);
                let [_, _, _, left] = strip.map_or(safe, |strip| strip.room(safe, 1.0));
                let x = at.x as f32 - left;
                host.layer
                    .runtime_mut()
                    .update(|s, tx| s.mobile_swiped_left(x, tx));
                host.wake();
            });
        }

        #[unsafe(method(keyboardWillChange:))]
        fn keyboard_will_change(&self, note: &NSNotification) {
            self.keyboard_changed(note);
        }

        /// With a hardware keyboard, iPadOS can take its suggestion bar away and say so only here.
        #[unsafe(method(keyboardDidChange:))]
        fn keyboard_did_change(&self, note: &NSNotification) {
            if hardware_keyboard() {
                self.keyboard_changed(note);
            }
        }

        #[unsafe(method(inputModeDidChange:))]
        fn input_mode_did_change(&self, _note: &NSNotification) {
            super::with_host(Host::apply_keyboard_inset);
        }

        #[unsafe(method(hardwareKeyboard:))]
        fn hardware_keyboard(&self, _note: &NSNotification) {
            super::with_host(Host::hardware_keyboard_changed);
        }

        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.touches(touches, TouchPhase::Started);
        }

        #[unsafe(method(touchesMoved:withEvent:))]
        fn touches_moved(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.touches(touches, TouchPhase::Moved);
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.touches(touches, TouchPhase::Ended);
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.touches(touches, TouchPhase::Cancelled);
        }

        #[unsafe(method(pressesBegan:withEvent:))]
        fn presses_began(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            if !self.presses(presses, true) {
                let _: () = unsafe { msg_send![super(self), pressesBegan: presses, withEvent: event] };
            }
        }

        #[unsafe(method(pressesEnded:withEvent:))]
        fn presses_ended(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            if !self.presses(presses, false) {
                let _: () = unsafe { msg_send![super(self), pressesEnded: presses, withEvent: event] };
            }
        }

        #[unsafe(method(pressesCancelled:withEvent:))]
        fn presses_cancelled(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            if !self.presses(presses, false) {
                let _: () =
                    unsafe { msg_send![super(self), pressesCancelled: presses, withEvent: event] };
            }
        }
    }

    unsafe impl NSObjectProtocol for MetalView {}

    unsafe impl UITextInputTraits for MetalView {
        #[unsafe(method(autocapitalizationType))]
        fn autocapitalization_type(&self) -> UITextAutocapitalizationType {
            UITextAutocapitalizationType::None
        }

        #[unsafe(method(autocorrectionType))]
        fn autocorrection_type(&self) -> UITextAutocorrectionType {
            if self.ivars().field.borrow().traits().corrects {
                UITextAutocorrectionType::Default
            } else {
                UITextAutocorrectionType::No
            }
        }

        #[unsafe(method(inlinePredictionType))]
        fn inline_prediction_type(&self) -> UITextInlinePredictionType {
            UITextInlinePredictionType::No
        }

        #[unsafe(method_id(textContentType))]
        fn text_content_type(&self) -> Option<Retained<NSString>> {
            let prompt = self.ivars().field.borrow().traits().prompt;
            prompt.then(|| NSString::from_str(PROMPT))
        }

        #[unsafe(method(spellCheckingType))]
        fn spell_checking_type(&self) -> UITextSpellCheckingType {
            let traits = self.ivars().field.borrow().traits();
            // Keeps the suggestion bar, and so the keyboard's height, through a command.
            if traits.prompt && !traits.corrects {
                UITextSpellCheckingType::Yes
            } else {
                UITextSpellCheckingType::No
            }
        }

        #[unsafe(method(smartQuotesType))]
        fn smart_quotes_type(&self) -> UITextSmartQuotesType {
            UITextSmartQuotesType::No
        }

        #[unsafe(method(smartDashesType))]
        fn smart_dashes_type(&self) -> UITextSmartDashesType {
            UITextSmartDashesType::No
        }

        #[unsafe(method(smartInsertDeleteType))]
        fn smart_insert_delete_type(&self) -> UITextSmartInsertDeleteType {
            UITextSmartInsertDeleteType::No
        }

        #[unsafe(method(keyboardAppearance))]
        fn keyboard_appearance(&self) -> UIKeyboardAppearance {
            UIKeyboardAppearance::Dark
        }
    }

    unsafe impl UIKeyInput for MetalView {
        #[unsafe(method(hasText))]
        fn has_text(&self) -> bool {
            true
        }

        #[unsafe(method(insertText:))]
        fn insert_text(&self, text: &NSString) {
            let text = text.to_string();
            self.types(|field| field.insert(&text));
        }

        #[unsafe(method(deleteBackward))]
        fn delete_backward(&self) {
            self.types(Field::delete);
        }
    }

    unsafe impl UITextInput for MetalView {
        #[unsafe(method_id(textInRange:))]
        fn text_in_range(&self, range: &UITextRange) -> Option<Retained<NSString>> {
            let text = self.ivars().field.borrow().text_in(text::offsets(range));
            Some(NSString::from_str(&text))
        }

        #[unsafe(method(replaceRange:withText:))]
        fn replace_range(&self, range: &UITextRange, text: &NSString) {
            let text = text.to_string();
            self.types(|field| field.replace(text::offsets(range), &text));
        }

        #[unsafe(method_id(selectedTextRange))]
        fn selected_text_range(&self) -> Option<Retained<UITextRange>> {
            let selection = self.ivars().field.borrow().selection();
            Some(text::range(self.mtm(), selection))
        }

        #[unsafe(method(setSelectedTextRange:))]
        fn set_selected_text_range(&self, range: Option<&UITextRange>) {
            let typed = {
                let mut field = self.ivars().field.borrow_mut();
                let cursor = field.selection().end;
                field.select(range.map_or(cursor..cursor, text::offsets))
            };
            if let Some(typed) = typed {
                super::with_host(move |host| host.typed(typed));
            }
        }

        #[unsafe(method_id(markedTextRange))]
        fn marked_text_range(&self) -> Option<Retained<UITextRange>> {
            let marked = self.ivars().field.borrow().marked();
            marked.map(|marked| text::range(self.mtm(), marked))
        }

        #[unsafe(method_id(markedTextStyle))]
        fn marked_text_style(&self) -> Option<Retained<NSDictionary<NSString, AnyObject>>> {
            None
        }

        #[unsafe(method(setMarkedTextStyle:))]
        fn set_marked_text_style(&self, _style: Option<&NSDictionary<NSString, AnyObject>>) {}

        #[unsafe(method(setMarkedText:selectedRange:))]
        fn set_marked_text(&self, text: Option<&NSString>, _selected: NSRange) {
            let text = text.map(NSString::to_string).unwrap_or_default();
            self.ivars().field.borrow_mut().mark(&text);
            super::with_host(move |host| host.compose(text));
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            if self.ivars().field.borrow().marked().is_some() {
                self.types(Field::unmark);
            }
        }

        #[unsafe(method_id(beginningOfDocument))]
        fn beginning_of_document(&self) -> Retained<UITextPosition> {
            text::position(self.mtm(), 0)
        }

        #[unsafe(method_id(endOfDocument))]
        fn end_of_document(&self) -> Retained<UITextPosition> {
            text::position(self.mtm(), self.ivars().field.borrow().len())
        }

        #[unsafe(method_id(textRangeFromPosition:toPosition:))]
        fn text_range(
            &self,
            from: &UITextPosition,
            to: &UITextPosition,
        ) -> Option<Retained<UITextRange>> {
            let (from, to) = (text::offset(from), text::offset(to));
            Some(text::range(self.mtm(), from.min(to)..from.max(to)))
        }

        #[unsafe(method_id(positionFromPosition:offset:))]
        fn position_from(
            &self,
            from: &UITextPosition,
            by: isize,
        ) -> Option<Retained<UITextPosition>> {
            self.moved(from, by)
        }

        #[unsafe(method_id(positionFromPosition:inDirection:offset:))]
        fn position_towards(
            &self,
            from: &UITextPosition,
            direction: UITextLayoutDirection,
            by: isize,
        ) -> Option<Retained<UITextPosition>> {
            self.moved(from, if backwards(direction) { -by } else { by })
        }

        #[unsafe(method(comparePosition:toPosition:))]
        fn compare(&self, a: &UITextPosition, b: &UITextPosition) -> NSComparisonResult {
            text::offset(a).cmp(&text::offset(b)).into()
        }

        #[unsafe(method(offsetFromPosition:toPosition:))]
        fn offset_between(&self, from: &UITextPosition, to: &UITextPosition) -> isize {
            text::offset(to) as isize - text::offset(from) as isize
        }

        #[unsafe(method_id(inputDelegate))]
        fn input_delegate(&self) -> Option<Retained<ProtocolObject<dyn UITextInputDelegate>>> {
            self.delegate()
        }

        #[unsafe(method(setInputDelegate:))]
        fn set_input_delegate(&self, delegate: Option<&ProtocolObject<dyn UITextInputDelegate>>) {
            let delegate = delegate.map(|d| Weak::from_retained(&d.retain()));
            *self.ivars().delegate.borrow_mut() = delegate;
        }

        #[unsafe(method_id(tokenizer))]
        fn tokenizer(&self) -> Retained<ProtocolObject<dyn UITextInputTokenizer>> {
            let tokenizer = self.ivars().tokenizer.get_or_init(|| unsafe {
                msg_send![UITextInputStringTokenizer::alloc(self.mtm()), initWithTextInput: self]
            });
            ProtocolObject::from_retained(tokenizer.clone())
        }

        #[unsafe(method_id(positionWithinRange:farthestInDirection:))]
        fn farthest(
            &self,
            range: &UITextRange,
            direction: UITextLayoutDirection,
        ) -> Option<Retained<UITextPosition>> {
            let range = text::offsets(range);
            let at = if backwards(direction) { range.start } else { range.end };
            Some(text::position(self.mtm(), at))
        }

        #[unsafe(method_id(characterRangeByExtendingPosition:inDirection:))]
        fn extending(
            &self,
            from: &UITextPosition,
            direction: UITextLayoutDirection,
        ) -> Option<Retained<UITextRange>> {
            let from = text::offset(from);
            let end = self.ivars().field.borrow().len();
            let range = if backwards(direction) { 0..from } else { from..end.max(from) };
            Some(text::range(self.mtm(), range))
        }

        #[unsafe(method(baseWritingDirectionForPosition:inDirection:))]
        fn writing_direction(
            &self,
            _at: &UITextPosition,
            _direction: UITextStorageDirection,
        ) -> NSWritingDirection {
            NSWritingDirection::LeftToRight
        }

        #[unsafe(method(setBaseWritingDirection:forRange:))]
        fn set_writing_direction(&self, _direction: NSWritingDirection, _range: &UITextRange) {}

        #[unsafe(method(firstRectForRange:))]
        fn first_rect(&self, range: &UITextRange) -> CGRect {
            let range = text::offsets(range);
            let mut rect = self.caret(range.start);
            rect.size.width *= range.len().max(1) as f64;
            rect
        }

        #[unsafe(method(caretRectForPosition:))]
        fn caret_rect(&self, at: &UITextPosition) -> CGRect {
            let mut rect = self.caret(text::offset(at));
            rect.size.width = 2.0;
            rect
        }

        #[unsafe(method(beginFloatingCursorAtPoint:))]
        fn begin_floating_cursor(&self, at: CGPoint) {
            let at = (at.x as f32, at.y as f32);
            super::with_host(move |host| {
                let rows = prompt::rows(host.layer.runtime());
                let view = host.view.ivars();
                let [_, _, w, h] = view.caret.get();
                view.field.borrow_mut().grab(at, (w, h), rows);
            });
        }

        #[unsafe(method(updateFloatingCursorAtPoint:))]
        fn update_floating_cursor(&self, at: CGPoint) {
            let typed = self.ivars().field.borrow_mut().drag((at.x as f32, at.y as f32));
            let Some(typed) = typed else {
                return;
            };
            super::with_host(move |host| host.typed(typed));
            if let Some(delegate) = self.delegate() {
                let this = Some(ProtocolObject::from_ref(self));
                delegate.selectionWillChange(this);
                delegate.selectionDidChange(this);
            }
        }

        #[unsafe(method(endFloatingCursor))]
        fn end_floating_cursor(&self) {
            self.ivars().field.borrow_mut().let_go();
        }

        #[unsafe(method_id(selectionRectsForRange:))]
        fn selection_rects(&self, _range: &UITextRange) -> Retained<NSArray<UITextSelectionRect>> {
            NSArray::new()
        }

        #[unsafe(method_id(closestPositionToPoint:))]
        fn closest(&self, _point: CGPoint) -> Option<Retained<UITextPosition>> {
            let cursor = self.ivars().field.borrow().selection().end;
            Some(text::position(self.mtm(), cursor))
        }

        #[unsafe(method_id(closestPositionToPoint:withinRange:))]
        fn closest_within(
            &self,
            _point: CGPoint,
            range: &UITextRange,
        ) -> Option<Retained<UITextPosition>> {
            Some(text::position(self.mtm(), text::offsets(range).end))
        }

        #[unsafe(method_id(characterRangeAtPoint:))]
        fn character_at(&self, _point: CGPoint) -> Option<Retained<UITextRange>> {
            None
        }
    }
);

fn backwards(direction: UITextLayoutDirection) -> bool {
    matches!(
        direction,
        UITextLayoutDirection::Left | UITextLayoutDirection::Up
    )
}

impl MetalView {
    fn new(mtm: MainThreadMarker) -> Retained<MetalView> {
        let none = UIView::initWithFrame(
            UIView::alloc(mtm),
            CGRect::new(Default::default(), CGSize::new(0.0, 0.0)),
        );
        let this = MetalView::alloc(mtm).set_ivars(ViewIvars {
            started: Cell::new(false),
            soft: Cell::new(false),
            none: RefCell::new(Some(none)),
            corners: OnceCell::new(),
            field: RefCell::default(),
            caret: Cell::default(),
            delegate: RefCell::default(),
            tokenizer: OnceCell::new(),
        });
        let view: Retained<MetalView> = unsafe { msg_send![super(this), init] };
        view.setMultipleTouchEnabled(true);
        super::ui::no_shortcuts_bar(&view);
        view
    }

    fn types(&self, act: impl FnOnce(&mut Field) -> Typed) {
        let (composed, typed) = {
            let mut field = self.ivars().field.borrow_mut();
            (field.marked().is_some(), act(&mut field))
        };
        super::with_host(move |host| {
            if composed {
                host.compose(String::new());
            }
            host.typed(typed);
        });
    }

    /// The keyboard's in use.
    fn language(&self) -> String {
        self.textInputMode()
            .and_then(|mode| mode.primaryLanguage())
            .map_or_else(String::new, |language| language.to_string())
    }

    fn delegate(&self) -> Option<Retained<ProtocolObject<dyn UITextInputDelegate>>> {
        self.ivars().delegate.borrow().as_ref()?.load()
    }

    fn moved(&self, from: &UITextPosition, by: isize) -> Option<Retained<UITextPosition>> {
        let to = text::offset(from).checked_add_signed(by)?;
        let inside = to <= self.ivars().field.borrow().len();
        inside.then(|| text::position(self.mtm(), to))
    }

    fn text_changed(&self) {
        let Some(delegate) = self.delegate() else {
            return;
        };
        let this = Some(ProtocolObject::from_ref(self));
        delegate.selectionWillChange(this);
        delegate.textWillChange(this);
        delegate.textDidChange(this);
        delegate.selectionDidChange(this);
    }

    /// The cell at an offset on the cursor's row.
    fn caret(&self, at: usize) -> CGRect {
        let [x, y, w, h] = self.ivars().caret.get().map(f64::from);
        let cells = self.ivars().field.borrow().selection().end as f64 - at as f64;
        CGRect::new(CGPoint::new((x - cells * w).max(0.0), y), CGSize::new(w, h))
    }

    fn set_soft_keyboard(&self, on: bool) -> bool {
        let changed = self.ivars().soft.replace(on) != on;
        if !self.isFirstResponder() {
            self.becomeFirstResponder();
        } else if changed {
            self.reloadInputViews();
        }
        changed
    }

    fn start(&self) {
        let mtm = self.mtm();
        if self.ivars().started.get() || self.window().is_none() {
            return;
        }
        let bounds = self.bounds();
        if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
            return;
        }
        self.ivars().started.set(true);
        if let Some(corners) = super::strip::corners(self) {
            let _ = self.ivars().corners.set(corners);
        }
        super::strip::follow_keyboard(self);
        let layer = self.layer();
        let scale = self
            .window()
            .map(|w| w.screen().scale())
            .unwrap_or_else(|| self.contentScaleFactor());
        self.setContentScaleFactor(scale);
        layer.setContentsScale(scale);
        let viewport = (bounds.size.width as f32, bounds.size.height as f32);
        let style = unsafe { self.traitCollection().userInterfaceStyle() };
        let dark = style != UIUserInterfaceStyle::Light;
        let device = UIDevice::currentDevice(mtm);
        let kind = if device.userInterfaceIdiom() == UIUserInterfaceIdiom::Pad {
            Device::Pad
        } else {
            Device::Phone
        };
        let name = device.name().to_string();
        let system = format!("{} {}", device.systemName(), device.systemVersion());
        let boot = Boot::new(&support_folder(), kind, &name, &system);
        let (session, spec, state) = Session::start(boot);
        let layer_ptr = Retained::as_ptr(&layer) as *mut c_void;
        let host = unsafe {
            LayerHost::from_core_animation_layer(
                layer_ptr,
                &spec,
                state,
                viewport,
                scale as f32,
                dark,
                super::waker(),
            )
        };
        let mut layer_host = match host {
            Ok(host) => host,
            Err(e) => {
                eprintln!("herdr-frontend-ios: can't draw: {e}");
                return;
            }
        };
        herdr_frontend::embedded_runtime(layer_host.runtime_mut());
        let link =
            unsafe { CADisplayLink::displayLinkWithTarget_selector(self.as_ref(), sel!(step:)) };
        link.setPreferredFrameRateRange(CAFrameRateRange {
            minimum: 60.0,
            maximum: 120.0,
            preferred: 120.0,
        });
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSDefaultRunLoopMode) };
        let center = NSNotificationCenter::defaultCenter();
        unsafe {
            center.addObserver_selector_name_object(
                self.as_ref(),
                sel!(keyboardWillChange:),
                Some(UIKeyboardWillChangeFrameNotification),
                None,
            );
            center.addObserver_selector_name_object(
                self.as_ref(),
                sel!(keyboardDidChange:),
                Some(UIKeyboardDidChangeFrameNotification),
                None,
            );
            center.addObserver_selector_name_object(
                self.as_ref(),
                sel!(inputModeDidChange:),
                Some(UITextInputCurrentInputModeDidChangeNotification),
                None,
            );
        }
        unsafe {
            for name in [
                GCKeyboardDidConnectNotification,
                GCKeyboardDidDisconnectNotification,
            ] {
                center.addObserver_selector_name_object(
                    self.as_ref(),
                    sel!(hardwareKeyboard:),
                    Some(name),
                    None,
                );
            }
        }
        let pinch = unsafe {
            UIPinchGestureRecognizer::initWithTarget_action(
                UIPinchGestureRecognizer::alloc(mtm),
                Some(self.as_ref()),
                Some(sel!(pinch:)),
            )
        };
        self.addGestureRecognizer(&pinch);
        let scroll = unsafe {
            UIPanGestureRecognizer::initWithTarget_action(
                UIPanGestureRecognizer::alloc(mtm),
                Some(self.as_ref()),
                Some(sel!(scroll:)),
            )
        };
        scroll.setAllowedScrollTypesMask(UIScrollTypeMask::All);
        scroll.setAllowedTouchTypes(&NSArray::new());
        self.addGestureRecognizer(&scroll);
        let swipe = unsafe {
            UISwipeGestureRecognizer::initWithTarget_action(
                UISwipeGestureRecognizer::alloc(mtm),
                Some(self.as_ref()),
                Some(sel!(swipeLeft:)),
            )
        };
        swipe.setDirection(UISwipeGestureRecognizerDirection::Left);
        swipe.setCancelsTouchesInView(false);
        self.addGestureRecognizer(&swipe);
        super::install(Host {
            layer: layer_host,
            view: self.retain(),
            link,
            session,
            trace: Trace::default(),
            timer: None,
            pinch_touches: pinch.allowedTouchTypes(),
            pinch,
            pinch_from: None,
            pinched: 1.0,
            keyboard_height: 0.0,
            keyboard: Keyboard::default(),
            held: None,
            scrolled: (0.0, 0.0),
            seen: Default::default(),
            loupe: Loupe::default(),
            close: CloseButton::default(),
        });
        super::with_host(Host::layout);
        super::with_host(Host::hardware_keyboard_changed);
        let open = std::env::var("HORDE_IOS_OPEN").unwrap_or_default();
        if let Some(pages) = {
            match open.as_str() {
                "settings" => Some(vec![]),
                "font" => Some(vec![Page::Font]),
                "machines" => Some(vec![Page::Machines]),
                "add-machine" => Some(vec![Page::Machines, Page::Form(None)]),
                _ => None,
            }
        } {
            let pad = kind == Device::Pad;
            let when = dispatch2::DispatchTime::try_from(Duration::from_millis(800))
                .unwrap_or(dispatch2::DispatchTime::NOW);
            let _ = dispatch2::DispatchQueue::main().after(when, move || {
                let root =
                    super::ask_host(|host| host.view.window().and_then(|w| w.rootViewController()))
                        .flatten();
                if let Some(root) = root {
                    super::settings::open_at(&root, pad, &pages);
                }
            });
        }
    }

    fn layer(&self) -> Retained<CAMetalLayer> {
        let layer = UIView::layer(self);
        layer
            .downcast::<CAMetalLayer>()
            .expect("the view's layer is a CAMetalLayer (`layerClass`)")
    }

    fn keyboard_changed(&self, note: &NSNotification) {
        let height = self.bounds().size.height as f32;
        let end = self.keyboard_frame(note, unsafe { UIKeyboardFrameEndUserInfoKey });
        let inset = end.map_or(0.0, |(top, _)| top.min(height).max(0.0));
        let secs = note
            .userInfo()
            .and_then(|info| info.objectForKey(unsafe { UIKeyboardAnimationDurationUserInfoKey }))
            .and_then(|secs| secs.downcast::<NSNumber>().ok())
            .map_or(0.0, |secs| secs.doubleValue());
        let before = self
            .keyboard_frame(note, unsafe { UIKeyboardFrameBeginUserInfoKey })
            .map(|edges| (edges, secs));
        let by_horde = super::host_busy();
        super::with_host(move |host| host.keyboard_inset(inset, before, by_horde));
    }

    /// The top and bottom edges of a frame in `note`, from the view's bottom.
    fn keyboard_frame(&self, note: &NSNotification, key: &NSString) -> Option<(f32, f32)> {
        let value = note
            .userInfo()?
            .objectForKey(key)
            .and_then(|v| v.downcast::<NSValue>().ok())?;
        let frame: CGRect = unsafe { msg_send![&*value, CGRectValue] };
        let space = self.window()?.screen().coordinateSpace();
        let local = self.convertRect_fromCoordinateSpace(frame, &space);
        let height = self.bounds().size.height;
        let top = height - local.origin.y;
        Some((top as f32, (top - local.size.height) as f32))
    }

    fn touches(&self, touches: &NSSet<UITouch>, phase: TouchPhase) {
        for touch in touches.iter() {
            let at = touch.locationInView(Some(self));
            let (x, y) = (at.x as f32, at.y as f32);
            if touch.r#type() == UITouchType::IndirectPointer {
                super::with_host(move |host| host.pointer(phase, x, y));
                continue;
            }
            let id = Retained::as_ptr(&touch) as u64;
            let time = touch.timestamp();
            super::with_host(move |host| host.touch(id, phase, x, y, time));
        }
    }

    fn presses(&self, presses: &NSSet<UIPress>, down: bool) -> bool {
        let mtm = self.mtm();
        let mut all = true;
        for press in presses.iter() {
            let Some(key) = press.key(mtm) else {
                all = false;
                continue;
            };
            let raw = keys::Raw {
                usage: key.keyCode().0 as u32,
                characters: key.characters().to_string(),
                unmodified: key.charactersIgnoringModifiers().to_string(),
                flags: key.modifierFlags().0 as u32,
            };
            let Some(press) = keys::press(&raw) else {
                all = false;
                continue;
            };
            super::with_host(move |host| host.key(press, down));
        }
        all
    }
}
