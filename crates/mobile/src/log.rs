use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use herdr_client::{Observer, Step};
use herdr_frontend::mobile::Machine;

const FILE: &str = "horde.log";
const OLDER: &str = "horde.1.log";
const SHARED: &str = "share";
const MAX_BYTES: u64 = 1 << 20;
const DETAIL: usize = 300;

const CONNECTING: &str = "Connecting to ";

#[derive(Clone)]
pub struct Log(Arc<Inner>);

struct Inner {
    folder: PathBuf,
    about: String,
    system: String,
    max: u64,
    writing: Mutex<Writing>,
}

#[derive(Default)]
struct Writing {
    file: Option<(File, u64)>,
    written: u64,
    network: Option<String>,
    unusable: bool,
    tags: Vec<Weak<Mutex<String>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub at: String,
    pub machine: Option<String>,
    pub what: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub day: String,
    pub first: String,
    pub last: String,
    pub times: usize,
    pub what: String,
    pub detail: String,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Log {
    pub fn open(folder: PathBuf, device_name: &str, system: &str) -> Log {
        Log::holding(folder, device_name, system, MAX_BYTES)
    }

    fn holding(folder: PathBuf, device_name: &str, system: &str, max: u64) -> Log {
        Log(Arc::new(Inner {
            folder,
            about: format!("{} on {device_name}", env!("CARGO_PKG_VERSION")),
            system: system.to_owned(),
            max,
            writing: Mutex::default(),
        }))
    }

    pub fn opened(&self) {
        self.app("Horde opened", &self.0.about);
        self.network(None);
    }

    pub fn app(&self, what: &str, detail: &str) {
        self.write(None, what, detail);
    }

    pub fn machine(&self, name: &str, what: &str, detail: &str) {
        self.write(Some(name), what, detail);
    }

    pub fn let_go(&self, name: &str, why: &str) {
        self.machine(name, &format!("Let go of {name}"), why);
    }

    pub fn written(&self) -> u64 {
        lock(&self.0.writing).written
    }

    /// Notes the networks this device is on, if they changed. `usable` is what the system says.
    pub fn network(&self, usable: Option<bool>) {
        self.on_networks(&herdr_client::networks().unwrap_or_default(), usable);
    }

    fn on_networks(&self, networks: &[(String, IpAddr)], usable: Option<bool>) {
        let (before, now) = {
            let mut writing = lock(&self.0.writing);
            writing.unusable = usable.map_or(writing.unusable, |usable| !usable);
            let mut now = describe(networks);
            if writing.unusable {
                now.push_str(", but the system says it can't be used");
            }
            if writing.network.as_ref() == Some(&now) {
                return;
            }
            (writing.network.replace(now.clone()), now)
        };
        match before {
            Some(before) => self.app("Network changed", &format!("{now}. Before: {before}")),
            None => self.app("Network", &now),
        }
    }

    pub fn observer(&self, machine: &Machine) -> Observer {
        let (log, destination) = (self.clone(), machine.destination());
        let tag = Arc::new(Mutex::new(machine.name.clone()));
        {
            let mut writing = lock(&self.0.writing);
            writing.tags.retain(|tag| tag.strong_count() > 0);
            writing.tags.push(Arc::downgrade(&tag));
        }
        Observer::new(move |step| {
            let name = lock(&tag).clone();
            if step == Step::Connecting {
                log.network(None);
            }
            let (what, detail) = match step {
                Step::Connecting => (format!("{CONNECTING}{name}"), destination.clone()),
                Step::Connected { peer, took } => {
                    let at = peer.map_or(String::new(), |peer| format!(" at {}", peer.ip()));
                    let took = took.as_secs_f64();
                    (
                        format!("Connected to {name}"),
                        format!("{destination}{at}, in {took:.1} s"),
                    )
                }
                Step::Failed { why } => (format!("Couldn't connect to {name}"), why),
                Step::Stopped { after } => (
                    format!("Stopped connecting to {name}"),
                    format!("After {}", span(after)),
                ),
                Step::Quiet => (format!("{name} isn't answering"), String::new()),
                Step::Answering => (format!("{name} is answering again"), String::new()),
                Step::Lost { why } => (format!("Lost the connection to {name}"), why),
            };
            log.machine(&name, &what, &detail);
        })
    }

    pub fn renamed(&self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let mut writing = lock(&self.0.writing);
        for tag in writing.tags.iter().filter_map(Weak::upgrade) {
            let mut tag = lock(&tag);
            if *tag == old {
                new.clone_into(&mut tag);
            }
        }
        writing.file = None;
        for file in [OLDER, FILE] {
            let path = self.0.folder.join(file);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let lines = text.lines().filter_map(Entry::read).map(|mut entry| {
                if entry.machine.as_deref() == Some(old) {
                    entry.machine = Some(new.to_owned());
                }
                entry.line()
            });
            let text: String = lines.collect();
            let whole = path.with_extension("tmp");
            let saved = std::fs::write(&whole, text).and_then(|()| std::fs::rename(&whole, &path));
            if let Err(e) = saved {
                eprintln!("horde: can't rename a machine in the log: {e}");
            }
        }
    }

    fn write(&self, machine: Option<&str>, what: &str, detail: &str) {
        let line = Entry {
            at: stamp(SystemTime::now()),
            machine: machine.map(str::to_owned),
            what: what.to_owned(),
            detail: detail.to_owned(),
        }
        .line();
        let mut writing = lock(&self.0.writing);
        if let Err(e) = self.append(&mut writing, &line) {
            writing.file = None;
            eprintln!("horde: can't write the log: {e}");
        }
        writing.written += 1;
    }

    fn append(&self, writing: &mut Writing, line: &str) -> std::io::Result<()> {
        let path = self.0.folder.join(FILE);
        let long = line.len() as u64;
        if let Some((_, held)) = &writing.file
            && held + long > self.0.max
        {
            writing.file = None;
            std::fs::rename(&path, self.0.folder.join(OLDER))?;
        }
        if writing.file.is_none() {
            std::fs::create_dir_all(&self.0.folder)?;
            let file = OpenOptions::new().create(true).append(true).open(&path)?;
            let held = file.metadata()?.len();
            writing.file = Some((file, held));
        }
        if let Some((file, held)) = &mut writing.file {
            file.write_all(line.as_bytes())?;
            *held += long;
        }
        Ok(())
    }

    pub fn entries(&self, machine: Option<&str>) -> Vec<Entry> {
        let _writing = lock(&self.0.writing);
        let read = |file| std::fs::read_to_string(self.0.folder.join(file)).unwrap_or_default();
        let text = read(OLDER) + &read(FILE);
        text.lines()
            .filter_map(Entry::read)
            .filter(|e| machine.is_none() || e.machine.is_none() || e.machine.as_deref() == machine)
            .collect()
    }

    pub fn shown(&self, machine: Option<&str>, most: usize) -> Vec<Shown> {
        let mut shown = runs(self.entries(machine));
        shown.reverse();
        shown.truncate(most);
        shown
    }

    pub fn share(&self, machine: Option<&str>) -> std::io::Result<PathBuf> {
        let folder = self.0.folder.join(SHARED);
        match std::fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => std::fs::create_dir_all(&folder)?,
        }
        let now = stamp(SystemTime::now());
        let mut text = format!(
            "Horde {}, {}. Shared {now}\n\n",
            self.0.about, self.0.system
        );
        let entries = self.entries(machine);
        let of = |entry: &Entry| entry.machine.clone().unwrap_or_else(|| "app".into());
        let widest = entries.iter().map(|e| of(e).chars().count()).max();
        let width = widest.unwrap_or_default();
        for entry in entries {
            let of = of(&entry);
            text.push_str(&format!("{}  {of:width$}  {}", entry.at, entry.what));
            if !entry.detail.is_empty() {
                text.push_str(&format!(": {}", entry.detail));
            }
            text.push('\n');
        }
        let path = folder.join(shared_name(machine, &now));
        std::fs::write(&path, text)?;
        Ok(path)
    }
}

fn shared_name(machine: Option<&str>, now: &str) -> String {
    let (day, time) = now.split_once(' ').unwrap_or((now, ""));
    let time: String = time.chars().filter(char::is_ascii_digit).take(4).collect();
    let of: String = machine
        .unwrap_or_default()
        .chars()
        .map(|c| if c == '/' || c.is_control() { '_' } else { c })
        .take(60)
        .collect();
    let of = if of.is_empty() { of } else { format!("{of} ") };
    format!("Horde {of}{day} {time}.log")
}

impl Entry {
    fn line(&self) -> String {
        let clean = |s: &str| -> String {
            let plain = s.chars().map(|c| if c.is_control() { ' ' } else { c });
            plain.take(DETAIL).collect()
        };
        format!(
            "{}\t{}\t{}\t{}\n",
            self.at,
            clean(self.machine.as_deref().unwrap_or_default()),
            clean(&self.what),
            clean(&self.detail)
        )
    }

    fn read(line: &str) -> Option<Entry> {
        let mut parts = line.split('\t').map(str::to_owned);
        Some(Entry {
            at: parts.next().filter(|at| at.len() > DAY)?,
            machine: Some(parts.next()?).filter(|name| !name.is_empty()),
            what: parts.next()?,
            detail: parts.next()?,
        })
    }

    fn day(&self) -> String {
        self.at.chars().take(DAY).collect()
    }

    fn time(&self) -> String {
        self.at.chars().skip(DAY + 1).take(8).collect()
    }
}

const DAY: usize = 10;

fn runs(entries: Vec<Entry>) -> Vec<Shown> {
    let mut runs: Vec<(Entry, Shown)> = Vec::new();
    for entry in entries {
        let mut retries = Vec::new();
        let mut same = None;
        let earlier = runs.iter().enumerate().rev();
        for (i, (before, _)) in earlier.take_while(|_| entry.machine.is_some()) {
            if before.machine != entry.machine && before.machine.is_some() {
                continue;
            }
            let alike = before.machine == entry.machine
                && (&before.what, &before.detail) == (&entry.what, &entry.detail)
                && before.day() == entry.day();
            if alike {
                same = Some(i);
            } else if before.machine.is_some() && before.what.starts_with(CONNECTING) {
                retries.push(i);
                continue;
            }
            break;
        }
        match same {
            Some(i) => {
                let run = &mut runs[i].1;
                run.last = entry.time();
                run.times += 1;
                for retry in retries {
                    runs.remove(retry);
                }
            }
            None => {
                let shown = Shown {
                    day: entry.day(),
                    first: entry.time(),
                    last: entry.time(),
                    times: 1,
                    what: entry.what.clone(),
                    detail: entry.detail.clone(),
                };
                runs.push((entry, shown));
            }
        }
    }
    runs.into_iter().map(|(_, shown)| shown).collect()
}

pub fn heading(day: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    if stamp(SystemTime::now()).starts_with(day) {
        return "Today".into();
    }
    let mut parts = day.split('-').skip(1).map(|n| n.parse::<usize>().ok());
    let month = parts
        .next()
        .flatten()
        .and_then(|m| MONTHS.get(m.checked_sub(1)?));
    match (month, parts.next().flatten()) {
        (Some(month), Some(date)) => format!("{month} {date}"),
        _ => day.to_owned(),
    }
}

pub fn span(time: Duration) -> String {
    match time.as_secs() {
        s @ 0..60 => format!("{s} s"),
        s @ 60..3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

fn describe(networks: &[(String, IpAddr)]) -> String {
    let mut found: Vec<(&str, String)> = Vec::new();
    for (interface, ip) in networks {
        let near = match ip {
            IpAddr::V4(ip) => ip.is_loopback() || ip.is_link_local(),
            IpAddr::V6(ip) => ip.is_loopback() || ip.is_unicast_link_local(),
        };
        // An IPv6 address changes by itself, so it's only noted where there's no other.
        let other = |(name, other): &(String, IpAddr)| name == interface && other.is_ipv4();
        if near || ip.is_ipv6() && networks.iter().any(other) {
            continue;
        }
        let kind = kind(interface);
        if ip.is_ipv4() || !found.iter().any(|(k, _)| *k == kind) {
            found.push((kind, ip.to_string()));
        }
    }
    found.sort();
    let each: Vec<String> = found.iter().map(|(k, ip)| format!("{k} {ip}")).collect();
    match each.is_empty() {
        true => "No network".into(),
        false => each.join(", "),
    }
}

fn kind(interface: &str) -> &str {
    let is = |names: &[&str]| names.iter().any(|name| interface.starts_with(name));
    if interface == "en0" || is(&["wlan"]) {
        "Wi-Fi"
    } else if is(&["pdp_ip", "rmnet", "ccmni"]) {
        "Cellular"
    } else if is(&["utun", "tun", "wg"]) {
        "VPN"
    } else {
        interface
    }
}

fn stamp(at: SystemTime) -> String {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&secs, &mut tm) };
    let (sign, off) = (if tm.tm_gmtoff < 0 { '-' } else { '+' }, tm.tm_gmtoff.abs());
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {sign}{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        since.subsec_millis(),
        off / 3600,
        off % 3600 / 60
    )
}

pub fn folder(state: &Path) -> PathBuf {
    state.join("logs")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path =
                std::env::temp_dir().join(format!("horde-log-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn whats(log: &Log, machine: Option<&str>) -> Vec<String> {
        log.entries(machine).into_iter().map(|e| e.what).collect()
    }

    #[test]
    fn entries_are_there_after_a_restart_and_a_machine_has_its_own_and_the_apps() {
        let folder = Folder::new("restart");
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        log.app("Horde went to the background", "");
        log.let_go("omarchy", "You picked\tdevbox\n");
        log.machine("devbox", "Connected to devbox", "");
        drop(log);
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        assert_eq!(log.entries(None).len(), 3);
        let omarchy = log.entries(Some("omarchy"));
        assert_eq!(omarchy.len(), 2);
        assert_eq!(omarchy[1].machine.as_deref(), Some("omarchy"));
        assert_eq!(omarchy[1].detail, "You picked devbox ");
    }

    #[test]
    fn the_oldest_entries_make_room_for_new_ones() {
        let folder = Folder::new("room");
        let log = Log::holding(folder.0.clone(), "a phone", "iOS 27.2", 2_000);
        for i in 0..200 {
            log.app(&format!("entry {i}"), "");
        }
        let kept = whats(&log, None);
        assert!((40..200).contains(&kept.len()), "{}", kept.len());
        assert_eq!(kept.last().unwrap(), "entry 199");
        let held = [FILE, OLDER].map(|f| std::fs::metadata(folder.0.join(f)).unwrap().len());
        assert!(held.iter().all(|&held| held <= 2_000), "{held:?}");
    }

    #[test]
    fn a_renamed_machine_keeps_its_entries_and_an_open_connection_uses_the_new_name() {
        let folder = Folder::new("renamed");
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        let mut machines = herdr_frontend::mobile::Machines::default();
        let machine = machines.add("omarchy", "eli@omarchy").unwrap().clone();
        let _observer = log.observer(&machine);
        log.let_go("omarchy", "");
        log.renamed("omarchy", "arch");
        log.app("Horde came back", "");
        assert_eq!(
            whats(&log, Some("arch")),
            ["Let go of omarchy", "Horde came back"]
        );
        let tags: Vec<String> = lock(&log.0.writing)
            .tags
            .iter()
            .filter_map(|tag| Some(lock(&*tag.upgrade()?).clone()))
            .collect();
        assert_eq!(tags, ["arch"]);
    }

    #[test]
    fn a_connections_log_says_where_it_went_what_came_back_and_how_it_ended() {
        let folder = Folder::new("steps");
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        let mut machines = herdr_frontend::mobile::Machines::default();
        let machine = machines.add("omarchy", "eli@omarchy:2222").unwrap().clone();
        let observer = log.observer(&machine);
        let why = String::from;
        for step in [
            Step::Connecting,
            Step::Failed {
                why: why("no answer in 15 s"),
            },
            Step::Connected {
                peer: Some("100.101.7.52:2222".parse().unwrap()),
                took: Duration::from_millis(940),
            },
            Step::Quiet,
            Step::Answering,
            Step::Lost {
                why: why("it stopped answering"),
            },
            Step::Stopped {
                after: Duration::from_secs(3),
            },
        ] {
            observer.see(step);
        }
        let entries = log.entries(Some("omarchy")).into_iter();
        let seen: Vec<_> = entries
            .filter(|e| e.machine.is_some())
            .map(|e| (e.what, e.detail))
            .collect();
        let expected = [
            ("Connecting to omarchy", "eli@omarchy:2222"),
            ("Couldn't connect to omarchy", "no answer in 15 s"),
            (
                "Connected to omarchy",
                "eli@omarchy:2222 at 100.101.7.52, in 0.9 s",
            ),
            ("omarchy isn't answering", ""),
            ("omarchy is answering again", ""),
            ("Lost the connection to omarchy", "it stopped answering"),
            ("Stopped connecting to omarchy", "After 3 s"),
        ];
        assert_eq!(seen, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
    }

    fn entry(second: u32, machine: Option<&str>, what: &str, detail: &str) -> Entry {
        Entry {
            at: format!("2026-12-27 15:31:{second:02}.000 -05:00"),
            machine: machine.map(str::to_owned),
            what: what.to_owned(),
            detail: detail.to_owned(),
        }
    }

    #[test]
    fn the_same_failure_time_after_time_is_one_entry_even_while_another_machine_is_tried() {
        let mut entries = Vec::new();
        for i in 0..5 {
            let at = i * 3;
            entries.push(entry(at, Some("omarchy"), "Connecting to omarchy", ""));
            entries.push(entry(at + 1, Some("devbox"), "Connecting to devbox", ""));
            entries.push(entry(
                at + 1,
                Some("omarchy"),
                "Couldn't connect",
                "no answer",
            ));
            entries.push(entry(at + 2, Some("devbox"), "Couldn't connect", "refused"));
        }
        entries.push(entry(20, None, "Horde went to the background", ""));
        entries.push(entry(21, Some("omarchy"), "Couldn't connect", "no answer"));
        let shown = runs(entries);
        let seen: Vec<_> = shown
            .iter()
            .map(|s| (s.what.as_str(), s.detail.as_str(), s.times))
            .collect();
        assert_eq!(
            seen,
            [
                ("Connecting to omarchy", "", 1),
                ("Connecting to devbox", "", 1),
                ("Couldn't connect", "no answer", 5),
                ("Couldn't connect", "refused", 5),
                ("Horde went to the background", "", 1),
                ("Couldn't connect", "no answer", 1),
            ]
        );
        assert_eq!(
            (&*shown[2].first, &*shown[2].last),
            ("15:31:01", "15:31:13")
        );
    }

    #[test]
    fn a_vpn_that_drops_is_a_network_change_and_the_same_networks_again_arent() {
        let folder = Folder::new("network");
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        let net = |list: &[(&str, &str)]| -> Vec<(String, IpAddr)> {
            let each = list.iter();
            each.map(|(name, ip)| ((*name).to_owned(), ip.parse().unwrap()))
                .collect()
        };
        let wifi = [
            ("lo0", "127.0.0.1"),
            ("en0", "192.168.1.23"),
            ("en0", "2001:db8::1"),
            ("utun0", "fe80::1"),
        ];
        let vpn = [&wifi[..], &[("utun4", "100.88.4.17")]].concat();
        log.on_networks(&net(&vpn), None);
        log.on_networks(&net(&vpn), Some(true));
        log.on_networks(&net(&wifi), None);
        log.on_networks(&net(&wifi), Some(false));
        log.on_networks(&[], None);
        let seen: Vec<_> = log
            .entries(None)
            .into_iter()
            .map(|e| (e.what, e.detail))
            .collect();
        let off = "but the system says it can't be used";
        let expected = [
            ("Network", "VPN 100.88.4.17, Wi-Fi 192.168.1.23".to_owned()),
            (
                "Network changed",
                "Wi-Fi 192.168.1.23. Before: VPN 100.88.4.17, Wi-Fi 192.168.1.23".to_owned(),
            ),
            (
                "Network changed",
                format!("Wi-Fi 192.168.1.23, {off}. Before: Wi-Fi 192.168.1.23"),
            ),
            (
                "Network changed",
                format!("No network, {off}. Before: Wi-Fi 192.168.1.23, {off}"),
            ),
        ];
        assert_eq!(
            seen,
            expected.map(|(what, detail)| (what.to_owned(), detail))
        );
    }

    #[test]
    fn the_shared_file_is_text_named_for_its_machine_and_day() {
        let folder = Folder::new("share");
        let log = Log::open(folder.0.clone(), "a phone", "iOS 27.2");
        log.app("Horde came back", "");
        log.let_go("a/b", "You picked devbox");
        log.machine("devbox", "Connected to devbox", "");
        let all = log.share(None).unwrap();
        assert!(all.exists());
        let text = std::fs::read_to_string(&all).unwrap();
        assert!(text.contains("  app     Horde came back\n"), "{text}");
        assert!(text.contains("  a/b     Let go of a/b: "), "{text}");
        assert!(text.contains("  devbox  Connected to devbox\n"), "{text}");
        let one = log.share(Some("a/b")).unwrap();
        assert!(!all.exists(), "only the last one is kept");
        let name = one.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("Horde a_b 20") && name.ends_with(".log"),
            "{name}"
        );
        let text = std::fs::read_to_string(one).unwrap();
        assert!(text.contains(" on a phone, iOS 27.2. Shared 20"), "{text}");
        assert!(
            text.contains("  a/b  Let go of a/b: You picked devbox\n"),
            "{text}"
        );
        assert!(
            !text.contains("devbox\n\n") && !text.contains("Connected"),
            "{text}"
        );
    }

    #[test]
    fn days_and_spans_read_as_words() {
        assert_eq!(heading(&stamp(SystemTime::now())[..DAY]), "Today");
        assert_eq!(heading("2001-02-03"), "February 3");
        assert_eq!(span(Duration::from_secs(9)), "9 s");
        assert_eq!(span(Duration::from_secs(13 * 60 + 9)), "13 min");
        assert_eq!(span(Duration::from_secs(8 * 3600 + 60)), "8 h 1 min");
    }
}
