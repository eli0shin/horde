use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::recovery::Proxy;
use crate::support::IsolatedCore;
use herdr_client::{AttachStream, ConnectOptions, Connection, EventItem, EventStream, Transport};
use herdr_frontend::config::settings::Settings;
use herdr_frontend::fixtures::{pane, split, tab};
use herdr_frontend::link::Live;
use herdr_frontend::mobile::{AppKey, Device, Machines, Mobile};
use herdr_frontend::state::{Answer, Attach};
use herdr_frontend::{State, app};
use herdr_proto::event::{EventData, Notification};
use herdr_proto::methods::{
    DocGet, DocSet, EventsSubscribe, TerminalAttach, TerminalGet, TerminalKill, TerminalRead,
    TerminalRun,
};
use model::Action;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::json;

const WAIT: Duration = Duration::from_secs(60);

pub const PHONE: (f32, f32) = (402.0, 700.0);

pub const OTHER: (u16, u16) = (77, 21);

/// A frame as long as the time that went by: the app times programs that answer in real time.
fn pass(rt: &mut Runtime<State>, last: &mut Instant) {
    let now = Instant::now();
    rt.invalidate();
    rt.frame((now - *last).as_secs_f64().max(1.0 / 60.0));
    *last = now;
}

pub fn until(
    rt: &mut Runtime<State>,
    what: &str,
    mut done: impl FnMut(&mut Runtime<State>) -> bool,
) {
    let deadline = Instant::now() + WAIT;
    let mut last = Instant::now();
    loop {
        pass(rt, &mut last);
        if done(rt) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn idle(rt: &mut Runtime<State>) {
    let until = Instant::now() + Duration::from_millis(700);
    let mut last = Instant::now();
    while Instant::now() < until {
        pass(rt, &mut last);
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn text_of(rt: &Runtime<State>, address: &str) -> String {
    rt.state
        .viewers
        .get(address)
        .and_then(|v| v.pane.as_ref())
        .map(|p| p.snapshot.text())
        .unwrap_or_default()
}

fn generation(rt: &Runtime<State>, address: &str) -> u64 {
    let pane = rt.state.viewers[address].pane.as_ref();
    pane.expect("a drawn terminal").snapshot.generation
}

fn received_while_hidden(rt: &Runtime<State>, address: &str) -> String {
    rt.state.viewers[address]
        .terminal
        .snapshot_now(WAIT)
        .expect("a snapshot")
        .text()
}

pub fn show(rt: &mut Runtime<State>, tab: &str) {
    rt.state.step(0.0, Action::ShowTab(tab.into()));
    rt.invalidate();
    rt.frame(1.0 / 60.0);
}

pub fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent {
            key: Key::Text(c.to_string()),
            mods: Mods::default(),
        });
    }
}

pub struct Rig {
    pub core: IsolatedCore,
    _there: Option<IsolatedCore>,
    conn: Connection,
    on: Option<String>,
}

impl Rig {
    pub fn new(relayed: bool) -> Option<Rig> {
        let core = IsolatedCore::new()?;
        let there = if relayed {
            let there = IsolatedCore::new()?;
            let via = there.via();
            let added = core.hc(&["machine", "add", "--via", &via, "--name", "devbox"]);
            assert!(
                added.status.success(),
                "hc machine add: {}",
                String::from_utf8_lossy(&added.stderr)
            );
            Some(there)
        } else {
            None
        };
        let conn =
            Connection::open(&core.transport(), &ConnectOptions::default()).expect("connect");
        Some(Rig {
            core,
            on: there.as_ref().map(|_| "devbox".to_owned()),
            _there: there,
            conn,
        })
    }

    pub fn run(&self, script: &str) -> String {
        self.conn
            .call(TerminalRun {
                argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
                on: self.on.clone(),
                keep: true,
                ..Default::default()
            })
            .wait()
            .expect("terminal.run")
            .terminal
            .address
    }

    pub fn id(&self, id: &str) -> String {
        match &self.on {
            Some(machine) => format!("{machine}/{id}"),
            None => id.to_owned(),
        }
    }

    pub fn tabs(&self, terminals: &[&str]) {
        let tabs: Vec<_> = terminals
            .iter()
            .enumerate()
            .map(|(i, address)| {
                let local = address.rsplit('/').next().expect("an address");
                let id = format!("tb-{i}");
                let root = split(&id, "row", vec![pane(&format!("pn-{i}"), local)]);
                tab(&id, &format!("tab {i}"), root)
            })
            .collect();
        let read = self
            .conn
            .call(DocGet {
                name: "herdr-app".into(),
                on: self.on.clone(),
                ..Default::default()
            })
            .wait()
            .expect("doc.get");
        self.conn
            .call(DocSet {
                name: "herdr-app".into(),
                value: json!({"spaces": [{
                    "id": "sp-1", "name": "isolated", "folder": "/tmp", "tabs": tabs,
                }]}),
                version: read.version,
                on: self.on.clone(),
                ..Default::default()
            })
            .wait()
            .expect("doc.set");
    }

    pub fn phone(&self) -> Runtime<State> {
        self.phone_through(self.core.transport())
    }

    pub fn desktop(&self, window: (f32, f32)) -> Runtime<State> {
        let mut rt = app().headless_runtime(window, Env::new(true, 2.0));
        rt.state.with_settings(Settings::fixture());
        self.open(&mut rt, self.core.transport());
        rt
    }

    pub fn phone_through(&self, transport: Transport) -> Runtime<State> {
        let mut rt = app().headless_runtime(PHONE, Env::new(true, 2.0));
        rt.state.with_settings(Settings::fixture());
        rt.state.set_mobile(Mobile::new(
            Device::Phone,
            Machines::default(),
            AppKey::default(),
        ));
        rt.state.window_sized(PHONE.0, PHONE.1);
        self.open(&mut rt, transport);
        rt
    }

    fn open(&self, rt: &mut Runtime<State>, transport: Transport) {
        rt.state.connect(Box::new(Live::new(transport)));
        let space = self.id("sp-1");
        until(rt, "the layout", |rt| {
            rt.state.model.world().space(&space).is_some()
        });
        rt.state.step(0.0, Action::ShowSpace(space));
    }

    pub fn size(&self, terminal: &str) -> (u16, u16) {
        let t = self
            .conn
            .call(TerminalGet {
                terminal: terminal.into(),
                ..Default::default()
            })
            .wait()
            .expect("terminal.get");
        (t.cols, t.rows)
    }

    fn screen(&self, terminal: &str) -> String {
        self.conn
            .call(TerminalRead {
                terminal: terminal.into(),
                ..Default::default()
            })
            .wait()
            .expect("terminal.read")
            .text
    }

    pub fn events(&self) -> EventStream {
        self.conn
            .subscribe(EventsSubscribe::default())
            .wait()
            .expect("events.subscribe")
            .1
    }

    pub fn other_device(&self, terminal: &str) -> AttachStream {
        self.conn
            .attach(TerminalAttach {
                terminal: terminal.into(),
                cols: OTHER.0,
                rows: OTHER.1,
                resumed: true,
                ..Default::default()
            })
            .wait()
            .expect("terminal.attach")
    }

    fn go(&self, flood: u8) {
        std::fs::write(self.core.folder().join(format!("go-{flood}")), "").expect("say go");
    }

    fn flood(&self) -> String {
        format!(
            "printf 'ready\\n'; for n in 1 2; do \
             while [ ! -e {}/go-$n ]; do sleep 0.05; done; \
             yes flood | head -c 3000000; printf \"caught-up-$n\\n\"; done; exec cat",
            self.core.folder().display()
        )
    }
}

pub fn resizes(events: &mut EventStream, address: &str) -> Vec<(u16, u16)> {
    let mut sizes = Vec::new();
    while let Some(item) = events.next_timeout(Duration::from_millis(200)) {
        if let EventItem::Notification(Notification::Event(e)) = item
            && let EventData::Size(size) = e.data
            && e.terminal.as_deref() == Some(address)
        {
            sizes.push((size.cols, size.rows));
        }
    }
    sizes
}

fn a_busy_hidden_tab(relayed: bool, shared: bool) {
    let Some(rig) = Rig::new(relayed) else {
        return;
    };
    let busy = rig.run(&rig.flood());
    let quiet = rig.run("printf 'quiet\\n'; exec cat");
    rig.tabs(&[&busy, &quiet]);
    let _other = shared.then(|| rig.other_device(&busy));

    let mut rt = rig.phone();
    show(&mut rt, &rig.id("tb-0"));
    until(&mut rt, "the busy tab to draw at the phone's size", |rt| {
        let pane = rt.state.viewers.get(&busy).and_then(|v| v.pane.as_ref());
        let drawn = pane.map(|p| (p.snapshot.cols, p.snapshot.rows));
        text_of(rt, &busy).contains("ready")
            && rt.state.in_use() == Some(busy.as_str())
            && drawn == Some(rig.size(&busy))
            && drawn != Some(OTHER)
    });
    type_text(&mut rt, "x");
    idle(&mut rt);
    let phone = rig.size(&busy);
    let mut events = rig.events();

    show(&mut rt, &rig.id("tb-1"));
    until(&mut rt, "the quiet tab to draw", |rt| {
        text_of(rt, &quiet).contains("quiet")
    });
    rig.go(1);
    until(&mut rt, "the hidden program to finish printing", |_| {
        rig.screen(&busy).contains("caught-up-1")
    });
    idle(&mut rt);
    let received = received_while_hidden(&rt, &busy);
    assert!(
        received.contains("flood") && !received.contains("caught-up-1"),
        "all 3 MB of the hidden tab's output came: {received}"
    );
    assert_eq!(
        resizes(&mut events, &busy),
        [],
        "hiding it changed its size"
    );

    show(&mut rt, &rig.id("tb-0"));
    assert!(
        !text_of(&rt, &busy).trim().is_empty(),
        "its old screen shows at once"
    );
    type_text(&mut rt, "typed-at-once");
    until(&mut rt, "it to catch up", |rt| {
        let text = text_of(rt, &busy);
        assert!(!text.trim().is_empty(), "it went blank on the way");
        text.contains("caught-up-1") && text.contains("typed-at-once")
    });
    type_text(&mut rt, "-and-later");
    until(&mut rt, "it to be live", |rt| {
        text_of(rt, &busy).contains("typed-at-once-and-later")
    });

    idle(&mut rt);
    let painted = generation(&rt, &busy);
    for _ in 0..3 {
        show(&mut rt, &rig.id("tb-1"));
        idle(&mut rt);
        show(&mut rt, &rig.id("tb-0"));
        idle(&mut rt);
    }
    assert_eq!(
        generation(&rt, &busy),
        painted,
        "it was painted again without having printed"
    );
    type_text(&mut rt, "-again");
    until(&mut rt, "it to be live a second time", |rt| {
        text_of(rt, &busy).contains("typed-at-once-and-later-again")
    });

    show(&mut rt, &rig.id("tb-1"));
    rig.go(2);
    until(&mut rt, "it to finish printing again", |_| {
        rig.screen(&busy).contains("caught-up-2")
    });
    idle(&mut rt);
    assert!(!received_while_hidden(&rt, &busy).contains("caught-up-2"));
    show(&mut rt, &rig.id("tb-0"));
    type_text(&mut rt, "once-more");
    until(&mut rt, "it to catch up again", |rt| {
        let text = text_of(rt, &busy);
        text.contains("caught-up-2") && text.contains("once-more")
    });
    show(&mut rt, &rig.id("tb-1"));
    idle(&mut rt);
    assert_eq!(resizes(&mut events, &busy), []);
    assert_eq!(rig.size(&busy), phone);
    drop(rt);
}

#[test]
fn a_busy_hidden_tab_stops_streaming_keeps_its_size_and_catches_up() {
    a_busy_hidden_tab(false, false);
}

#[test]
fn a_busy_hidden_tab_keeps_the_phones_size_while_another_device_shows_it() {
    a_busy_hidden_tab(false, true);
}

#[test]
fn a_busy_hidden_tab_on_another_machine_stops_streaming_and_catches_up() {
    a_busy_hidden_tab(true, false);
}

#[test]
fn a_quiet_tab_comes_back_without_being_painted_again() {
    let Some(rig) = Rig::new(false) else {
        return;
    };
    let a = rig.run("printf 'first\\n'; exec cat");
    let b = rig.run("printf 'second\\n'; exec cat");
    rig.tabs(&[&a, &b]);
    let mut rt = rig.phone();
    show(&mut rt, "tb-0");
    until(&mut rt, "the first tab", |rt| {
        text_of(rt, &a).contains("first") && rt.state.in_use() == Some(a.as_str())
    });
    idle(&mut rt);
    show(&mut rt, "tb-1");
    until(&mut rt, "the second tab", |rt| {
        text_of(rt, &b).contains("second")
    });
    idle(&mut rt);
    let before = generation(&rt, &a);
    show(&mut rt, "tb-0");
    idle(&mut rt);
    assert_eq!(generation(&rt, &a), before, "it was painted again");
    type_text(&mut rt, "typed");
    until(&mut rt, "it to be live", |rt| {
        text_of(rt, &a).contains("typed")
    });
    drop(rt);
}

#[test]
fn a_busy_hidden_tab_goes_when_its_program_is_killed() {
    let Some(rig) = Rig::new(false) else {
        return;
    };
    let busy = rig.run(&rig.flood());
    let quiet = rig.run("printf 'quiet\\n'; exec cat");
    rig.tabs(&[&busy, &quiet]);
    let mut rt = rig.phone();
    show(&mut rt, "tb-0");
    until(&mut rt, "the busy tab", |rt| {
        text_of(rt, &busy).contains("ready")
    });
    show(&mut rt, "tb-1");
    until(&mut rt, "the quiet tab", |rt| {
        text_of(rt, &quiet).contains("quiet")
    });
    rig.go(1);
    until(&mut rt, "the hidden program to finish printing", |_| {
        rig.screen(&busy).contains("caught-up-1")
    });
    rig.conn
        .call(TerminalKill {
            terminal: busy.clone(),
            ..Default::default()
        })
        .wait()
        .expect("terminal.kill");
    until(&mut rt, "the killed tab to go", |rt| {
        !rt.state.viewers.contains_key(&busy) && rt.state.model.world().pane_of(&busy).is_none()
    });
    drop(rt);
}

#[derive(Clone, Copy, Debug)]
enum Interrupted {
    Hidden,
    Stalled,
    Cut,
}

#[test]
fn a_repaint_cut_short_never_shows_old_scrollback_in_the_programs_place() {
    let Some(rig) = Rig::new(false) else {
        return;
    };
    let busy = rig.run(
        "line=$(for n in $(seq 100 170); do printf '\\033[38;5;%smx' $n; done); \
         for i in $(seq 2500); do echo \"shell $i $line\"; done; \
         printf '\\033[0m\\033[?1049h\\033[Hprogram\\r\\n'; exec cat",
    );
    let quiet = rig.run("printf 'quiet\\n'; exec cat");
    rig.tabs(&[&busy, &quiet]);
    let proxy = Proxy::new(&rig.core);
    let mut rt = rig.phone_through(proxy.transport());
    show(&mut rt, "tb-1");
    until(&mut rt, "the quiet tab", |rt| {
        text_of(rt, &quiet).contains("quiet")
    });
    show(&mut rt, "tb-0");
    until(&mut rt, "the program's screen", |rt| {
        text_of(rt, &busy).contains("program")
    });

    let on_program = |text: String, how| {
        assert!(
            text.contains("program") && !text.contains("shell"),
            "{how:?}: {text}"
        );
    };
    let watch = |rt: &mut Runtime<State>, secs: f64, how| {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            rt.invalidate();
            rt.frame(1.0 / 60.0);
            on_program(text_of(rt, &busy), how);
            std::thread::sleep(Duration::from_millis(16));
        }
    };
    for how in [Interrupted::Hidden, Interrupted::Stalled, Interrupted::Cut] {
        rt.state.pause();
        until(&mut rt, "the core to take its size back", |_| {
            rig.size(&busy) == (200, 120)
        });
        let wire = &proxy.wire;
        wire.bytes_per_second.store(400_000, Ordering::SeqCst);
        rt.state.resume();
        until(&mut rt, "the attach's answer", |rt| {
            rt.state.viewers[&busy].attach == Attach::Attached
        });
        watch(&mut rt, 0.3, how);
        match how {
            Interrupted::Hidden => {
                show(&mut rt, "tb-1");
                watch(&mut rt, 4.0, how);
                on_program(received_while_hidden(&rt, &busy), how);
                show(&mut rt, "tb-0");
            }
            Interrupted::Stalled => {
                wire.stalled.store(true, Ordering::SeqCst);
                watch(&mut rt, 1.8, how);
                wire.stalled.store(false, Ordering::SeqCst);
            }
            Interrupted::Cut => {
                proxy.cut();
                until(&mut rt, "the loss to be noticed", |rt| {
                    on_program(text_of(rt, &busy), how);
                    rt.state.viewers[&busy].attach != Attach::Attached
                });
            }
        }
        let typed = format!("typed-{how:?}");
        type_text(&mut rt, &typed);
        until(&mut rt, &format!("{typed} in the program"), |rt| {
            on_program(text_of(rt, &busy), how);
            text_of(rt, &busy).contains(&typed)
        });
        wire.bytes_per_second.store(0, Ordering::SeqCst);
    }
    drop(rt);
}

/// Pi's side of `OSC 7173`: it says its prompt's text on focus, on a key and when asked.
const PROMPT: &str = r#"
use MIME::Base64; use Time::HiRes; $| = 1;
my ($dir, $menu) = @ARGV; my ($text, $ack, $focus, $flooded, $in) = ("first", 0, 1, 0, "");
sub say_so {
    my $rest = $focus ? ":raw=0:before=" . encode_base64($text, "") . ":after=" : "";
    print "\e]7173;pid=$$:focus=$focus:ack=$ack$rest\e\\";
}
print "\e[?1004hprompt\r\n"; say_so();
while (1) {
    if ($menu && $focus && !$flooded && -e "$dir/menu") { $focus = 0; say_so(); print "menu\r\n"; }
    if (!$flooded && -e "$dir/go-1") {
        print "flood\r\n" x 400000; $flooded = 1; $focus = 1; $text = "second";
        say_so(); print "caught-up\r\n";
    }
    my $ready = ""; vec($ready, 0, 1) = 1;
    next unless select($ready, undef, undef, 0.02) > 0;
    sysread(STDIN, $in, 4096, length $in) or exit;
    while (length $in) {
        if ($in =~ s/^\e\[I//) { say_so(); open(my $f, '>>', "$dir/focused"); print $f "I"; close $f; }
        elsif ($in =~ s/^\e\[O//) { }
        elsif ($in =~ s/^\e\]7173;\?(\d+)\e\\//) { $ack = $1; say_so(); }
        elsif ($in =~ /^\e/) { last; }
        else { $text .= substr($in, 0, 1, ""); say_so(); }
    }
}
"#;

fn a_hidden_prompt(relayed: bool, menu: bool, floods: bool) {
    let Some(rig) = Rig::new(relayed) else {
        return;
    };
    let script = rig.core.folder().join("prompt.pl");
    std::fs::write(&script, PROMPT).expect("the prompt's script");
    let pi = rig.run(&format!(
        "stty raw -echo; exec perl {} {} {}",
        script.display(),
        rig.core.folder().display(),
        u8::from(menu)
    ));
    let quiet = rig.run("printf 'quiet\\n'; exec cat");
    rig.tabs(&[&pi, &quiet]);
    let mut rt = rig.phone();
    let before = |rt: &Runtime<State>| {
        let seen = rt.state.prompt(None)?;
        assert_eq!(rt.state.model.keyboard_terminal(), Some(&*pi));
        Some(seen.prompt.before.clone())
    };
    show(&mut rt, &rig.id("tb-0"));
    until(&mut rt, "the prompt's text", |rt| {
        before(rt).as_deref() == Some("first")
    });
    if menu {
        std::fs::write(rig.core.folder().join("menu"), "").expect("open the menu");
        until(&mut rt, "the menu", |rt| {
            text_of(rt, &pi).contains("menu") && before(rt).is_none()
        });
    }
    show(&mut rt, &rig.id("tb-1"));
    until(&mut rt, "the quiet tab", |rt| {
        text_of(rt, &quiet).contains("quiet")
    });
    let mut text = "first";
    if floods {
        text = "second";
        rig.go(1);
        until(&mut rt, "the hidden prompt to change", |_| {
            rig.screen(&pi).contains("caught-up")
        });
    }
    idle(&mut rt);
    let focused = || std::fs::read(rig.core.folder().join("focused")).map_or(0, |all| all.len());
    let before_it_shows = focused();

    show(&mut rt, &rig.id("tb-0"));
    let mut old = floods.then_some("first");
    until(&mut rt, "its text now", |rt| {
        let now = before(rt);
        if now.is_none() {
            old = None;
        }
        assert!(
            now.is_none() || now.as_deref() == Some(text) || now.as_deref() == old,
            "{now:?}"
        );
        now.as_deref() == Some(text)
    });
    until(&mut rt, "the question's answer", |rt| {
        rt.state
            .prompt(None)
            .is_some_and(|seen| seen.answer == Answer::Current)
    });
    type_text(&mut rt, "+typed");
    let typed = format!("{text}+typed");
    until(&mut rt, "the letters in its text", |rt| {
        before(rt).as_deref() == Some(typed.as_str())
    });
    assert_eq!(focused(), before_it_shows + 1, "it gets focus once");
    drop(rt);
}

#[test]
fn a_prompts_text_and_its_answers_come_back_with_its_tab() {
    a_hidden_prompt(false, false, false);
    a_hidden_prompt(false, false, true);
}

#[test]
fn a_prompt_that_got_focus_while_hidden_is_known_once_its_tab_shows() {
    a_hidden_prompt(false, true, true);
}

#[test]
fn a_prompt_on_another_machine_comes_back_with_its_tab() {
    a_hidden_prompt(true, true, true);
}

/// A Pi that takes a moment over each key, says its prompt's text and then draws it. While there's
/// a `hold` file it reads nothing.
const DRAWN_PROMPT: &str = r#"
use MIME::Base64; use Time::HiRes; $| = 1;
my ($dir) = @ARGV; my ($text, $ack, $flooded, $in) = ("first", 0, 0, "");
sub say_so {
    print "\e]7173;pid=$$:focus=1:ack=$ack:raw=0:before=" . encode_base64($text, "") . ":after=\e\\";
    my $col = 1 + length $text;
    print "\e[?2026h\e[H\e[2J----\e[2;1H$text\e[7m \e[27m\e[2;${col}H\e[?25l\e[?2026l";
}
print "\e[?1004h"; say_so();
while (1) {
    if (!$flooded && -e "$dir/go-1") {
        say_so() for 1..25000; $flooded = 1; $text = "second"; say_so();
    }
    if (-e "$dir/hold") { select(undef, undef, undef, 0.02); next; }
    my $ready = ""; vec($ready, 0, 1) = 1;
    next unless select($ready, undef, undef, 0.02) > 0;
    sysread(STDIN, $in, 4096, length $in) or exit;
    select(undef, undef, undef, 0.15);
    while (length $in) {
        if ($in =~ s/^\e\[I//) { say_so(); }
        elsif ($in =~ s/^\e\[O//) { }
        elsif ($in =~ s/^\e\]7173;\?(\d+)\e\\//) { $ack = $1; say_so(); }
        elsif ($in =~ /^\e/) { last; }
        else { $text .= substr($in, 0, 1, ""); say_so(); }
    }
}
"#;

/// `stall` is how long the machine stops the app while Pi answers.
fn letters_drawn_through_a_hidden_tab(floods: bool, unconfirmed: bool, stall: Duration) {
    let case = format!("floods {floods}, unconfirmed {unconfirmed}, stall {stall:?}");
    let Some(rig) = Rig::new(false) else {
        return;
    };
    let script = rig.core.folder().join("prompt.pl");
    std::fs::write(&script, DRAWN_PROMPT).expect("the prompt's script");
    let pi = rig.run(&format!(
        "stty raw -echo; exec perl {} {}",
        script.display(),
        rig.core.folder().display(),
    ));
    let quiet = rig.run("printf 'quiet\\n'; exec cat");
    rig.tabs(&[&pi, &quiet]);
    let mut rt = rig.phone();
    // Pi answers in real time, and the time between two calls of `until` counts too.
    rt.wall_start = Some(Instant::now() - Duration::from_secs_f64(rt.clock));
    let drawn = |rt: &Runtime<State>| {
        let pane = rt.state.viewers.get(&pi).and_then(|v| v.pane.as_ref());
        pane.map(|p| p.drawn().line(1)).unwrap_or_default()
    };
    let hold = rig.core.folder().join("hold");
    let known = |rt: &mut Runtime<State>, text: &str| {
        until(rt, "Pi's text to be known", |rt| {
            let seen = rt.state.prompt(None);
            text_of(rt, &pi).contains(text)
                && seen.is_some_and(|s| s.prompt.before == text && s.answer != Answer::Awaited)
        });
    };
    show(&mut rt, "tb-0");
    known(&mut rt, "first");
    let mut text = "first".to_owned();
    let types = |rt: &mut Runtime<State>, text: &mut String, letters: &str| {
        type_text(rt, letters);
        text.push_str(letters);
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    };
    types(&mut rt, &mut text, "+a");
    until(&mut rt, "Pi to have the letters", |rt| {
        text_of(rt, &pi).contains("first+a") && drawn(rt) == "first+a"
    });
    if unconfirmed {
        std::fs::write(&hold, "").expect("hold Pi");
        types(&mut rt, &mut text, "+b");
        assert_eq!(drawn(&rt), "first+a+b", "{case}: drawn at once");
    }
    show(&mut rt, "tb-1");
    until(&mut rt, "the quiet tab", |rt| {
        text_of(rt, &quiet).contains("quiet")
    });
    if unconfirmed {
        std::fs::remove_file(&hold).expect("let Pi go on");
    }
    if floods {
        until(&mut rt, "Pi to have what was typed", |_| {
            rig.screen(&pi).contains(&text)
        });
        rig.go(1);
        until(&mut rt, "the hidden prompt to change", |_| {
            rig.screen(&pi).contains("second")
        });
        text = "second".into();
        idle(&mut rt);
    }

    show(&mut rt, "tb-0");
    let mut seen = vec![drawn(&rt)];
    types(&mut rt, &mut text, "+c");
    std::thread::sleep(stall);
    until(&mut rt, "the letters typed as it came back", |rt| {
        seen.push(drawn(rt));
        text_of(rt, &pi).contains(&text)
    });
    seen.dedup();
    let caught_up = seen.iter().position(|now| now.starts_with("second"));
    let (old, new) = seen.split_at(caught_up.unwrap_or(seen.len()));
    let typed = format!("{}+c", if unconfirmed { "first+a+b" } else { "first+a" });
    for (stage, whole) in [(old, &typed), (new, &text)] {
        let right = stage.iter().all(|now| whole.starts_with(now.as_str()));
        let kept = stage.is_sorted_by_key(|now| now.len());
        assert!(right && kept, "{case}: {seen:?}");
    }
    assert!(
        old.iter().all(|now| now.starts_with("first+a")),
        "{case}: {seen:?}"
    );
    if !floods && unconfirmed {
        assert_eq!(seen[0], "first+a+b", "{case}: a drawn letter went away");
    }

    std::thread::sleep(stall);
    known(&mut rt, &text);
    std::fs::write(&hold, "").expect("hold Pi");
    types(&mut rt, &mut text, "+d");
    assert_eq!(drawn(&rt), text, "{case}");
    assert!(!text_of(&rt, &pi).contains(&text), "{case}: Pi has them");
    std::fs::remove_file(&hold).expect("let Pi go on");
    until(&mut rt, "Pi to have them", |rt| {
        text_of(rt, &pi).contains(&text)
    });
    assert_eq!(drawn(&rt), text, "{case}");
    drop(rt);
}

#[test]
fn letters_drawn_in_a_prompt_stay_right_when_its_tab_was_hidden() {
    for floods in [false, true] {
        for unconfirmed in [false, true] {
            letters_drawn_through_a_hidden_tab(floods, unconfirmed, Duration::ZERO);
        }
    }
}

#[test]
fn a_letter_typed_after_the_machine_stalled_is_drawn_at_once() {
    letters_drawn_through_a_hidden_tab(true, false, Duration::from_millis(400));
}
