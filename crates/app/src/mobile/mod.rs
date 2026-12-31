pub mod keybar;
pub mod machines;
pub mod strip;
pub mod view;

use rune::{Key, KeyEvent, Mods};

pub use keybar::{Hold, KeyBar, Modifier, Press};
pub use machines::{Machine, Machines};
pub use strip::{Round, Side, Strip};

pub fn fix_default_keys(config: &std::path::Path) {
    let path = config.join(model::KEY_FILE);
    if std::fs::read_to_string(&path).is_ok_and(|text| text == model::keys::ELI_LINUX_KEYS) {
        let _ = std::fs::write(&path, model::ELI_KEYS);
    }
}

pub fn drawer(device: Device, (w, h): (f32, f32)) -> bool {
    device == Device::Phone || h > w
}

pub const FONT_MIN: f32 = 8.0;
pub const FONT_MAX: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Pad,
    Phone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Start,
    End,
}

/// How far two thumbs on the keyboard have taken the ends of the selection since they began, in the
/// points of the zoomed view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumbs {
    /// The same for as long as either is down.
    pub drag: u16,
    pub down: bool,
    pub start: (f32, f32),
    pub end: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Copy,
    Paste,
    SelectAll,
    More,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends {
    pub start: (f32, f32),
    pub end: (f32, f32),
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Momentum {
    Ios,
    Android,
}

impl Momentum {
    pub const HERE: Momentum = if cfg!(target_os = "android") {
        Momentum::Android
    } else {
        Momentum::Ios
    };

    pub fn max_flick(self) -> f32 {
        match self {
            Momentum::Ios => Coast::MAX_SPEED,
            Momentum::Android => Fling::MAX_FLICK,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Coast {
    pub pane: String,
    pub velocity: f32,
    pub at: f64,
    pub fling: Option<Fling>,
}

impl Coast {
    pub const DECELERATION: f32 = 0.998;
    pub const MIN_FLICK: f32 = 60.0;
    pub const STOP: f32 = 15.0;
    pub const MAX_SPEED: f32 = 30_000.0;

    pub fn new(pane: &str, velocity: f32, now: f64, momentum: Momentum) -> Coast {
        Coast {
            pane: pane.to_owned(),
            velocity,
            at: now,
            fling: (momentum == Momentum::Android).then(|| Fling::new(velocity, now)),
        }
    }

    pub fn step(&mut self, now: f64) -> Option<(String, f32)> {
        if let Some(fling) = &mut self.fling {
            self.at = now;
            let dy = fling.step(now)?;
            self.velocity = fling.speed(now);
            return Some((self.pane.clone(), dy));
        }
        let dt = ((now - self.at) as f32).clamp(0.0, 0.1);
        self.at = now;
        let decay = Self::DECELERATION.powf(dt * 1000.0);
        let ln = Self::DECELERATION.ln() * 1000.0;
        let dy = self.velocity * (decay - 1.0) / ln;
        self.velocity *= decay;
        (self.velocity.abs() >= Self::STOP).then(|| (self.pane.clone(), dy))
    }
}

/// `android.widget.OverScroller`'s fling, in dp.
#[derive(Clone, Debug, PartialEq)]
pub struct Fling {
    from: f64,
    pub distance: f32,
    pub seconds: f32,
    travelled: f32,
}

impl Fling {
    pub const MAX_FLICK: f32 = 8000.0;
    const INFLEXION: f32 = 0.35;
    const FRICTION: f32 = 0.015;
    // Gravity in inches per second squared, at 160 dp an inch, times Android's "look and feel" 0.84.
    const PHYSICAL: f32 = 9.80665 * 39.37 * 160.0 * 0.84;

    pub fn new(velocity: f32, now: f64) -> Fling {
        let rate = 0.78_f32.ln() / 0.9_f32.ln();
        let drag = Self::FRICTION * Self::PHYSICAL;
        let l = (Self::INFLEXION * velocity.abs().max(1.0) / drag).ln();
        Fling {
            from: now,
            distance: velocity.signum() * drag * (rate / (rate - 1.0) * l).exp(),
            seconds: (l / (rate - 1.0)).exp(),
            travelled: 0.0,
        }
    }

    fn step(&mut self, now: f64) -> Option<f32> {
        if self.travelled == self.distance {
            return None;
        }
        let at = self.distance * Self::share(self.elapsed(now));
        let dy = at - self.travelled;
        self.travelled = at;
        Some(dy)
    }

    fn speed(&self, now: f64) -> f32 {
        const D: f32 = 0.005;
        let t = self.elapsed(now);
        let (a, b) = ((t - D).max(0.0), (t + D).min(1.0));
        self.distance * (Self::share(b) - Self::share(a)) / ((b - a) * self.seconds)
    }

    fn elapsed(&self, now: f64) -> f32 {
        (((now - self.from) as f32) / self.seconds).clamp(0.0, 1.0)
    }

    fn share(time: f32) -> f32 {
        if time >= 1.0 {
            return 1.0;
        }
        const START: f32 = 0.5;
        let (p1, p2) = (START * Fling::INFLEXION, Fling::INFLEXION);
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..24 {
            let x = (low + high) / 2.0;
            let t = 3.0 * x * (1.0 - x) * ((1.0 - x) * p1 + x * p2) + x * x * x;
            if t < time {
                low = x;
            } else {
                high = x;
            }
        }
        let x = (low + high) / 2.0;
        3.0 * x * (1.0 - x) * ((1.0 - x) * START + x) + x * x * x
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub font: String,
    pub size: f32,
    pub fonts: Vec<String>,
    pub finished_notifications: bool,
    pub machines: Vec<MachineRow>,
    pub connected: Option<String>,
    pub relayed: Vec<(String, bool)>,
    pub key: AppKey,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MachineRow {
    pub name: String,
    pub destination: String,
    pub connected: bool,
    pub status: String,
    pub line: Line,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Line {
    Up,
    Connecting,
    #[default]
    Down,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Connect(Machine),
    Copy(String),
    Paste(String),
    PasteField,
    PasteImage(String),
    Share(String),
    Open(Link),
    ImportFont,
    Keys(Vec<Press>),
    OpenSettings,
    OpenMachines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub asked: Option<Asked>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub terminal: String,
    pub nonce: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppKey {
    pub public: String,
    pub authorize: String,
}

#[derive(Clone, Debug)]
pub struct Mobile {
    pub device: Device,
    pub machines: Machines,
    pub key: AppKey,
    pub connected: Option<String>,
    /// The others being connected to, in case one answers first.
    pub trying: Vec<String>,
    pub keybar: KeyBar,
    pub keyboard: bool,
    pub hardware_keyboard: bool,
    pub strip: Option<Strip>,
    /// How far from the window's bottom the key bar stands, when that isn't where the terminal ends:
    /// on the keyboard of a half-folded iPhone Duo, whose terminal ends at the hinge.
    pub bar_at: Option<f32>,
    pub dismissed: Option<String>,
    pub finger: bool,
    pub dragged: f32,
    pub moved: bool,
    pub velocity: f32,
    pub moved_at: f64,
    pub caught: Option<f32>,
    pub coast: Option<Coast>,
    pub momentum: Momentum,
    pub flung: Option<f32>,
    pub tapped_link: Option<String>,
    pub selection: Option<String>,
    /// Whether the terminal has shown it.
    pub selected: bool,
    /// The long press or the touch on a handle, which the terminal hasn't shown until its snapshot
    /// has this.
    pub select_seq: u64,
    pub handle: Option<(Handle, (f32, f32))>,
    pub thumbs: Option<Thumbs>,
    /// The last drag to end. A message of it can still come.
    pub thumbs_ended: Option<u16>,
    pub swipe: Swipe,
    pub tab_touch: Option<TabTouch>,
    pub strip_coast: Option<StripCoast>,
    pub host_opens_links: bool,
    pub requests: Vec<Request>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swipe {
    Pending,
    Opened,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabTouch {
    pub tab: String,
    pub at: f64,
    pub from: f32,
    pub gesture: TabGesture,
    pub last: f32,
    pub moved_at: f64,
    pub velocity: f32,
    pub prev: f32,
    pub prev_at: f64,
}

impl TabTouch {
    pub const HOLD: f64 = 0.5;
    pub const SLOP: f32 = 8.0;

    pub fn new(tab: &str, now: f64, from: f32) -> TabTouch {
        TabTouch {
            tab: tab.to_owned(),
            at: now,
            from,
            gesture: TabGesture::Pending,
            last: 0.0,
            moved_at: now,
            velocity: 0.0,
            prev: 0.0,
            prev_at: now,
        }
    }

    pub fn moved(&mut self, dx: f32, dy: f32, now: f64) -> TabGesture {
        if dx != self.last {
            if now > self.moved_at {
                (self.prev, self.prev_at) = (self.last, self.moved_at);
            }
            let dt = (now - self.prev_at) as f32;
            if dt > 0.0 {
                self.velocity = (dx - self.prev) / dt;
            }
            (self.last, self.moved_at) = (dx, now);
        }
        if self.gesture == TabGesture::Pending && dx.hypot(dy) > Self::SLOP {
            self.gesture = if now - self.at >= Self::HOLD {
                TabGesture::Drag
            } else {
                TabGesture::Scroll
            };
        }
        self.gesture
    }

    pub fn held(&self, now: f64) -> bool {
        now - self.at >= Self::HOLD
    }

    pub fn fling(&self, now: f64) -> Option<StripCoast> {
        let moving = self.gesture == TabGesture::Scroll && now - self.moved_at < StripCoast::HOLD;
        let velocity = (-self.velocity).clamp(-StripCoast::MAX_SPEED, StripCoast::MAX_SPEED);
        (moving && velocity.abs() > StripCoast::STOP).then_some(StripCoast { velocity, at: now })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StripCoast {
    pub velocity: f32,
    pub at: f64,
}

impl StripCoast {
    pub const DECAY: f32 = 2.002;
    pub const MAX_SPEED: f32 = 8000.0;
    pub const STOP: f32 = 1.0;
    pub const HOLD: f64 = 0.1;

    pub fn step(&mut self, now: f64) -> Option<f32> {
        let dt = ((now - self.at) as f32).clamp(0.0, 0.1);
        self.at = now;
        let decay = (-Self::DECAY * dt).exp();
        let d = self.velocity * (1.0 - decay) / Self::DECAY;
        self.velocity *= decay;
        (self.velocity.abs() > Self::STOP).then_some(d)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabGesture {
    Pending,
    Scroll,
    Drag,
}

impl Mobile {
    pub fn new(device: Device, machines: Machines, key: AppKey) -> Mobile {
        Mobile {
            device,
            connected: machines.last.clone(),
            trying: Vec::new(),
            machines,
            key,
            keybar: KeyBar::default(),
            keyboard: false,
            hardware_keyboard: false,
            strip: None,
            bar_at: None,
            dismissed: None,
            finger: true,
            dragged: 0.0,
            moved: false,
            velocity: 0.0,
            moved_at: 0.0,
            caught: None,
            coast: None,
            momentum: Momentum::HERE,
            flung: None,
            tapped_link: None,
            selection: None,
            selected: false,
            select_seq: 0,
            handle: None,
            thumbs: None,
            thumbs_ended: None,
            swipe: Swipe::Pending,
            tab_touch: None,
            strip_coast: None,
            host_opens_links: false,
            requests: Vec::new(),
        }
    }

    pub fn local_name(&self) -> Option<&str> {
        self.connected.as_deref()
    }

    pub fn connect(&mut self, name: &str) {
        let Some(machine) = self.machines.get(name).cloned() else {
            return;
        };
        self.moved_to(Some(name));
        self.requests.push(Request::Connect(machine));
    }

    pub fn moved_to(&mut self, name: Option<&str>) {
        self.machines.last = name.map(str::to_owned);
        self.connected.clone_from(&self.machines.last);
        self.trying.clear();
    }

    pub fn track(&mut self, dy: f32, now: f64) {
        let dt = (now - self.moved_at) as f32;
        if dt > 0.0 {
            let speed = dy / dt;
            self.velocity = if dt > 0.1 {
                speed
            } else {
                0.6 * speed + 0.4 * self.velocity
            };
        }
        self.moved_at = now;
    }

    pub fn flick(&mut self, pane: &str, now: f64) -> Option<Coast> {
        let caught = self.caught.take();
        let measured = match self.momentum {
            Momentum::Ios => (now - self.moved_at <= 0.05).then_some(self.velocity),
            Momentum::Android => self.flung.take(),
        };
        let most = self.momentum.max_flick();
        let mut velocity = measured
            .filter(|v| v.abs() >= Coast::MIN_FLICK)?
            .clamp(-most, most);
        if let Some(c) = caught.filter(|c| c.signum() == velocity.signum()) {
            velocity += c;
        }
        let velocity = velocity.clamp(-Coast::MAX_SPEED, Coast::MAX_SPEED);
        Some(Coast::new(pane, velocity, now, self.momentum))
    }

    pub fn typed(&mut self, event: KeyEvent) -> Vec<Press> {
        self.keybar.apply(event)
    }

    pub fn key_bar_key(&mut self, key: Key) {
        let presses = self.keybar.apply(KeyEvent {
            key,
            mods: Mods::default(),
        });
        self.requests.push(Request::Keys(presses));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_on_a_tab_scrolls_before_the_hold_and_drags_after_it() {
        let touch = |at| TabTouch::new("tb-1", at, 0.0);
        let mut quick = touch(1.0);
        assert_eq!(
            quick.moved(3.0, 4.0, 1.1),
            TabGesture::Pending,
            "within the slop"
        );
        assert_eq!(quick.moved(-20.0, 0.0, 1.2), TabGesture::Scroll);
        assert_eq!(quick.moved(-20.0, 0.0, 2.0), TabGesture::Scroll, "it stays");
        let mut held = touch(1.0);
        assert_eq!(held.moved(2.0, 0.0, 1.4), TabGesture::Pending);
        assert!(!held.held(1.4));
        assert!(held.held(1.5));
        assert_eq!(held.moved(0.0, 30.0, 1.6), TabGesture::Drag);
        assert_eq!(held.moved(0.0, 0.0, 1.7), TabGesture::Drag, "it stays");
    }

    #[test]
    fn a_swipe_on_a_tab_flings_the_strip_with_runes_momentum() {
        let mut touch = TabTouch::new("tb-1", 0.0, 0.0);
        touch.moved(-10.0, 0.0, 0.1);
        touch.moved(-30.0, 0.0, 0.11);
        touch.moved(-30.0, 0.0, 0.12);
        assert_eq!(
            touch.velocity, -2000.0,
            "the repeat at the lift isn't a stop"
        );
        let mut batched = TabTouch::new("tb-1", 0.0, 0.0);
        batched.moved(-10.0, 0.0, 0.1);
        batched.moved(-20.0, 0.0, 0.11);
        batched.moved(-30.0, 0.0, 0.11);
        assert_eq!(
            batched.velocity, -2000.0,
            "20 points over the 10 ms since the frame before"
        );
        let mut coast = touch.fling(0.13).expect("a fling");
        assert_eq!(coast.velocity, 2000.0, "towards the strip's end");
        assert!(
            touch.fling(0.25).is_none(),
            "held still past Rune's FLING_HOLD"
        );
        let mut held = TabTouch::new("tb-1", 0.0, 0.0);
        held.moved(0.0, 20.0, 0.6);
        assert!(held.fling(0.61).is_none(), "a drag throws nothing");
        let d = coast.step(0.13 + 0.1).unwrap();
        let decay = (-StripCoast::DECAY * 0.1).exp();
        assert!((coast.velocity - 2000.0 * decay).abs() < 0.01);
        assert!((d - 2000.0 * (1.0 - decay) / StripCoast::DECAY).abs() < 0.01);
        let mut t = 0.23;
        while coast.step(t).is_some() {
            t += 0.1;
            assert!(t < 10.0, "it stops");
        }
    }

    fn mobile() -> Mobile {
        let mut machines = Machines::default();
        machines.add("MacBook", "eli@macbook.local").unwrap();
        Mobile::new(Device::Phone, machines, AppKey::default())
    }

    #[test]
    fn connecting_asks_the_host_and_remembers_the_machine() {
        let mut mobile = mobile();
        mobile.connect("MacBook");
        assert_eq!(mobile.connected.as_deref(), Some("MacBook"));
        assert_eq!(mobile.machines.last.as_deref(), Some("MacBook"));
        assert!(matches!(&mobile.requests[..], [Request::Connect(m)] if m.name == "MacBook"));
        mobile.connect("nobody");
        assert_eq!(mobile.requests.len(), 1);
    }

    #[test]
    fn a_flick_coasts_and_slows_and_a_second_flick_goes_faster() {
        let mut mobile = mobile();
        mobile.moved_at = 0.0;
        mobile.track(20.0, 0.01);
        mobile.track(20.0, 0.02);
        let mut coast = mobile.flick("p", 0.03).expect("a flick");
        assert!(coast.velocity > 1500.0, "{}", coast.velocity);
        let first = coast.step(0.03 + 1.0 / 60.0).unwrap().1;
        assert!(first > 0.0);
        let mut total = first;
        let mut t = 0.03 + 1.0 / 60.0;
        while let Some((_, dy)) = coast.step(t + 1.0 / 60.0) {
            t += 1.0 / 60.0;
            assert!(dy <= first + 0.01, "it only slows");
            total += dy;
        }
        assert!(total > coast_distance(2000.0) * 0.5, "{total}");

        mobile.caught = Some(2000.0);
        mobile.moved_at = 1.0;
        mobile.track(20.0, 1.01);
        mobile.track(20.0, 1.02);
        assert!(mobile.flick("p", 1.03).unwrap().velocity > 3500.0);
        mobile.track(20.0, 2.0);
        assert_eq!(mobile.flick("p", 2.5), None);
    }

    #[test]
    fn an_android_flick_travels_and_stops_as_overscroller_does() {
        let fling = Fling::new(4000.0, 0.0);
        assert!((fling.distance - 2157.0).abs() < 1.0, "{}", fling.distance);
        assert!((fling.seconds - 1.541).abs() < 0.001, "{}", fling.seconds);
        for (time, share) in [(0.0, 0.0), (0.1, 0.274), (0.5, 0.858), (1.0, 1.0)] {
            let at = Fling::share(time);
            assert!((at - share).abs() < 0.001, "{time}: {at}");
        }

        let mut mobile = mobile();
        mobile.momentum = Momentum::Android;
        mobile.flung = Some(-4000.0);
        let mut coast = mobile.flick("p", 0.0).expect("a flick");
        let (mut now, mut travelled, mut last) = (0.0, 0.0, f32::MAX);
        while let Some((_, dy)) = {
            now += 1.0 / 60.0;
            coast.step(now)
        } {
            assert!(dy <= 0.0 && dy.abs() <= last + 0.1, "it only slows");
            last = dy.abs();
            travelled += dy;
            assert!(now < 2.0, "it stops");
        }
        assert!((travelled + fling.distance).abs() < 0.5, "{travelled}");
    }

    #[test]
    fn an_android_flick_that_catches_a_coasting_one_adds_its_speed() {
        let mut mobile = mobile();
        mobile.momentum = Momentum::Android;
        mobile.flung = Some(20_000.0);
        let mut coast = mobile.flick("p", 0.0).unwrap();
        assert_eq!(coast.velocity, Fling::MAX_FLICK);
        coast.step(0.2);
        let left = coast.velocity;
        assert!(left > 1000.0 && left < Fling::MAX_FLICK, "{left}");
        mobile.flung = Some(4000.0);
        mobile.caught = Some(left);
        assert_eq!(mobile.flick("p", 0.0).unwrap().velocity, 4000.0 + left);
    }

    fn coast_distance(v: f32) -> f32 {
        v / (1000.0 * (1.0 / Coast::DECELERATION).ln())
    }

    #[test]
    fn the_linux_default_keys_become_the_macs_and_edited_keys_stay() {
        let dir = std::env::temp_dir().join(format!("hf-ios-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(model::KEY_FILE);
        std::fs::write(&file, model::keys::ELI_LINUX_KEYS).unwrap();
        fix_default_keys(&dir);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), model::ELI_KEYS);
        std::fs::write(&file, "{\"mine\": true}").unwrap();
        fix_default_keys(&dir);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"mine\": true}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_sidebar_is_a_drawer_on_iphone_and_in_ipad_portrait() {
        assert!(drawer(Device::Phone, (402.0, 874.0)));
        assert!(drawer(Device::Phone, (874.0, 402.0)));
        assert!(drawer(Device::Pad, (744.0, 1133.0)));
        assert!(!drawer(Device::Pad, (1133.0, 744.0)));
    }

    #[test]
    fn the_key_bar_keys_carry_its_modifiers() {
        let mut mobile = mobile();
        mobile.keybar.tap(Modifier::Ctrl, 0.0);
        mobile.key_bar_key(Key::Escape);
        let [Request::Keys(presses)] = &mobile.requests[..] else {
            panic!("{:?}", mobile.requests)
        };
        assert_eq!(presses[0].event.key, Key::Escape);
        assert!(presses[0].event.mods.ctrl);
        assert!(!mobile.keybar.active());
    }
}
