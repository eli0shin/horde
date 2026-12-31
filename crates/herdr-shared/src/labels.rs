use std::collections::{BTreeMap, BTreeSet};

use herdr_proto::{Labels, StatusState, Terminal};

pub use herdr_proto::terminal_set::SEEN_LABEL as SEEN;

pub const SPACE: &str = "herdr.space";
pub const TAB: &str = "herdr.tab";
pub const FOCUS_FROM: &str = "herdr.focus_from";
pub const CLOSE_TO: &str = "herdr.close_to";
pub const TAB_NAME: &str = "herdr.tab_name";
pub const OWNER: &str = "herdr.owner";
pub const OPEN_URL: &str = "herdr.open_url";
pub const OPEN_PICTURE: &str = "herdr.open_picture";
pub const OPENED: &str = "herdr.opened";
pub const PINNED: &str = "herdr.pinned";
pub const RIGHT_CLICK: &str = "herdr.right-click";
pub const WHERE: &str = "where";
pub const SINCE: &str = "herdr.since";

fn labels<const N: usize>(pairs: [(&str, String); N]) -> Labels {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

pub fn seen(labels: &Labels) -> Option<u64> {
    labels.get(SEEN).and_then(|v| v.parse().ok())
}

pub fn phase(terminal: &Terminal) -> Option<&'static str> {
    Some(match &terminal.status.as_ref()?.state {
        StatusState::Working => "working",
        StatusState::Blocked | StatusState::Error => "blocked",
        StatusState::Idle | StatusState::Done => "idle",
        StatusState::Other(_) => return None,
    })
}

fn since_label(terminal: &Terminal) -> Option<u64> {
    let phase = phase(terminal)?;
    let mut parts = terminal.labels.get(SINCE)?.split(' ');
    let (labelled, turn, ms) = (parts.next()?, parts.next()?, parts.next()?);
    let current = labelled == phase && turn.parse() == Ok(terminal.turn) && parts.next().is_none();
    current.then(|| ms.parse().ok()).flatten()
}

pub fn since(terminal: &Terminal) -> Option<u64> {
    phase(terminal)?;
    since_label(terminal).or(terminal.status_ms)
}

fn since_due(terminal: &Terminal) -> Option<String> {
    let phase = phase(terminal)?;
    if since_label(terminal).is_some() {
        return None;
    }
    Some(format!("{phase} {} {}", terminal.turn, terminal.status_ms?))
}

pub fn pinned(labels: &Labels) -> bool {
    labels.get(PINNED).is_some_and(|v| !v.is_empty())
}

pub fn right_click_to_program(labels: &Labels) -> bool {
    labels.get(RIGHT_CLICK).map(String::as_str) == Some("program")
}

pub fn space(labels: &Labels) -> Option<&str> {
    labels
        .get(SPACE)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
}

pub fn tab(labels: &Labels) -> Option<&str> {
    labels
        .get(TAB)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
}

pub fn focus_from(labels: &Labels) -> Option<&str> {
    labels
        .get(FOCUS_FROM)
        .and_then(|s| s.split('#').next())
        .filter(|s| !s.is_empty())
}

pub fn close_to(labels: &Labels) -> Option<&str> {
    labels
        .get(CLOSE_TO)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
}

pub fn owner(labels: &Labels) -> Option<&str> {
    labels
        .get(OWNER)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
}

pub fn open_url(labels: &Labels) -> Option<(&str, &str)> {
    request(labels, OPEN_URL)
}

/// The nonce, and the file on the terminal's machine that lists the pictures.
pub fn open_picture(labels: &Labels) -> Option<(&str, &str)> {
    request(labels, OPEN_PICTURE)
}

fn request<'l>(labels: &'l Labels, key: &str) -> Option<(&'l str, &'l str)> {
    let (nonce, what) = labels.get(key)?.split_once(' ')?;
    let what = what.trim();
    (!nonce.is_empty() && !what.is_empty()).then_some((nonce, what))
}

pub fn tab_name(labels: &Labels) -> Option<&str> {
    labels
        .get(TAB_NAME)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
}

pub fn for_new_pane(space: &str, tab: &str) -> Labels {
    labels([
        (SPACE, space.to_owned()),
        (TAB, tab.to_owned()),
        (SEEN, "0".to_owned()),
    ])
}

pub fn for_keep(space: &str, tab: &str) -> Labels {
    labels([(SPACE, space.to_owned()), (TAB, tab.to_owned())])
}

pub fn for_park() -> Labels {
    labels([(SPACE, String::new()), (TAB, String::new())])
}

pub fn for_pin(pinned: bool) -> Labels {
    labels([(PINNED, if pinned { "1" } else { "" }.to_owned())])
}

pub fn for_seen(turn: u64) -> Labels {
    labels([(SEEN, turn.to_string())])
}

pub fn for_unread(turn: u64) -> Option<Labels> {
    (turn > 0).then(|| for_seen(turn - 1))
}

pub fn for_since(value: &str) -> Labels {
    labels([(SINCE, value.to_owned())])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SinceWrite {
    pub terminal: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SinceTracker {
    written: BTreeMap<String, String>,
}

impl SinceTracker {
    pub fn writes<'a>(&mut self, live: impl IntoIterator<Item = &'a Terminal>) -> Vec<SinceWrite> {
        let mut writes = Vec::new();
        let mut present = BTreeSet::new();
        for terminal in live {
            if !terminal.is_live() {
                continue;
            }
            present.insert(terminal.address.as_str());
            let Some(value) = since_due(terminal) else {
                self.written.remove(&terminal.address);
                continue;
            };
            if self.written.get(&terminal.address) == Some(&value) {
                continue;
            }
            self.written.insert(terminal.address.clone(), value.clone());
            writes.push(SinceWrite {
                terminal: terminal.address.clone(),
                value,
            });
        }
        self.written
            .retain(|address, _| present.contains(address.as_str()));
        writes
    }

    pub fn failed(&mut self, write: &SinceWrite) {
        if self.written.get(&write.terminal) == Some(&write.value) {
            self.written.remove(&write.terminal);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenWrite {
    pub terminal: String,
    pub turn: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeenTracker {
    looked: BTreeMap<String, u64>,
    written: BTreeMap<String, u64>,
}

impl SeenTracker {
    pub fn seen_turn(&self, terminal: &Terminal) -> Option<u64> {
        seen(&terminal.labels).max(self.written.get(&terminal.address).copied())
    }

    pub fn echoed(&mut self, highs: &BTreeMap<String, u64>, resynced: bool) {
        if resynced {
            self.written.clear();
        } else {
            self.written
                .retain(|address, turn| highs.get(address).is_none_or(|high| high < turn));
        }
    }

    pub fn look<'a>(&mut self, looking: impl IntoIterator<Item = &'a Terminal>) -> Vec<SeenWrite> {
        let looking: Vec<&Terminal> = looking.into_iter().collect();
        self.looked
            .retain(|address, _| looking.iter().any(|t| &t.address == address));
        let mut writes = Vec::new();
        for terminal in looking {
            if terminal.status.is_none() || !terminal.is_live() {
                continue;
            }
            let turn = terminal.turn;
            if self.looked.get(&terminal.address) == Some(&turn) {
                continue;
            }
            self.looked.insert(terminal.address.clone(), turn);
            if self.seen_turn(terminal).is_some_and(|seen| seen >= turn) {
                continue;
            }
            self.written.insert(terminal.address.clone(), turn);
            writes.push(SeenWrite {
                terminal: terminal.address.clone(),
                turn,
            });
        }
        writes
    }

    pub fn failed(&mut self, write: &SeenWrite) {
        if self.written.get(&write.terminal) == Some(&write.turn) {
            self.written.remove(&write.terminal);
            self.looked.remove(&write.terminal);
        }
    }

    pub fn retain(&mut self, live: impl Fn(&str) -> bool) {
        self.written.retain(|address, _| live(address));
        self.looked.retain(|address, _| live(address));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use herdr_proto::{Status, StatusState};

    fn agent(address: &str, turn: u64, seen: Option<u64>) -> Terminal {
        let mut t = Terminal {
            address: address.into(),
            turn,
            status: Some(Status {
                state: StatusState::Idle,
                ..Default::default()
            }),
            ..Default::default()
        };
        if let Some(seen) = seen {
            t.labels.insert(SEEN.into(), seen.to_string());
        }
        t
    }

    fn write(terminal: &str, turn: u64) -> SeenWrite {
        SeenWrite {
            terminal: terminal.into(),
            turn,
        }
    }

    #[test]
    fn label_values_read_as_herdr_app_reads_them() {
        let mut l = Labels::new();
        assert_eq!(seen(&l), None, "missing is not 0");
        l.insert(SEEN.into(), "x".into());
        assert_eq!(seen(&l), None);
        l.insert(SEEN.into(), "4".into());
        assert_eq!(seen(&l), Some(4));
        assert!(!pinned(&l));
        l.insert(PINNED.into(), "".into());
        assert!(!pinned(&l));
        l.insert(PINNED.into(), "1".into());
        assert!(pinned(&l));
        assert!(!right_click_to_program(&l));
        l.insert(RIGHT_CLICK.into(), "program".into());
        assert!(right_click_to_program(&l));
        l.insert(SPACE.into(), "".into());
        assert_eq!(space(&l), None);
        l.insert(SPACE.into(), "sp1".into());
        l.insert(TAB.into(), "tb1".into());
        assert_eq!((space(&l), tab(&l)), (Some("sp1"), Some("tb1")));
        assert_eq!((focus_from(&l), tab_name(&l)), (None, None));
        l.insert(FOCUS_FROM.into(), "".into());
        l.insert(TAB_NAME.into(), "  ".into());
        assert_eq!((focus_from(&l), tab_name(&l)), (None, None));
        l.insert(FOCUS_FROM.into(), "t7".into());
        l.insert(TAB_NAME.into(), " Diff ".into());
        assert_eq!((focus_from(&l), tab_name(&l)), (Some("t7"), Some("Diff")));
        l.insert(FOCUS_FROM.into(), "t7#a1b2".into());
        assert_eq!(focus_from(&l), Some("t7"));
        l.insert(FOCUS_FROM.into(), "#a1b2".into());
        assert_eq!(focus_from(&l), None);
        assert_eq!(close_to(&l), None);
        l.insert(CLOSE_TO.into(), "".into());
        assert_eq!(close_to(&l), None);
        l.insert(CLOSE_TO.into(), "t8".into());
        assert_eq!(close_to(&l), Some("t8"));
        assert_eq!((owner(&l), open_url(&l)), (None, None));
        l.insert(OWNER.into(), "".into());
        assert_eq!(owner(&l), None);
        l.insert(OWNER.into(), "mac-1a2b".into());
        assert_eq!(owner(&l), Some("mac-1a2b"));
        for bad in ["", "n1", "n1 ", " https://x.dev", "n1  "] {
            l.insert(OPEN_URL.into(), bad.into());
            assert_eq!(open_url(&l), None, "{bad:?}");
        }
        l.insert(OPEN_URL.into(), "n1 https://x.dev/a#b?c=d".into());
        assert_eq!(open_url(&l), Some(("n1", "https://x.dev/a#b?c=d")));
    }

    #[test]
    fn label_writes_match_herdr_app() {
        let pairs = |l: Labels| l.into_iter().collect::<Vec<_>>();
        let s = |v: &str| v.to_owned();
        assert_eq!(
            pairs(for_new_pane("sp1", "tb1")),
            [(s(SEEN), s("0")), (s(SPACE), s("sp1")), (s(TAB), s("tb1"))]
        );
        assert_eq!(
            pairs(for_keep("sp1", "tb1")),
            [(s(SPACE), s("sp1")), (s(TAB), s("tb1"))]
        );
        assert_eq!(pairs(for_park()), [(s(SPACE), s("")), (s(TAB), s(""))]);
        assert_eq!(pairs(for_pin(true)), [(s(PINNED), s("1"))]);
        assert_eq!(pairs(for_pin(false)), [(s(PINNED), s(""))]);
        assert_eq!(for_unread(0), None);
        assert_eq!(for_unread(3), Some(for_seen(2)));
        assert_eq!(pairs(for_since("idle 2 4")), [(s(SINCE), s("idle 2 4"))]);
    }

    #[test]
    fn a_look_writes_once_per_turn_and_only_raises() {
        let mut s = SeenTracker::default();
        let t = agent("t1", 3, Some(2));
        assert_eq!(s.look([&t]), [write("t1", 3)]);
        assert_eq!(s.seen_turn(&t), Some(3), "counted before the echo");
        assert_eq!(s.look([&t]), [], "once per turn");
        let mut s = SeenTracker::default();
        assert_eq!(s.look([&agent("t1", 3, Some(3))]), []);
        assert_eq!(s.look([&agent("t1", 3, Some(5))]), []);
        assert_eq!(s.look([&agent("t2", 0, None)]), [write("t2", 0)]);
    }

    #[test]
    fn a_mark_unread_elsewhere_holds_while_the_screen_stays_on_it() {
        let mut s = SeenTracker::default();
        let t = agent("t1", 4, Some(3));
        assert_eq!(s.look([&t]), [write("t1", 4)]);
        let mut highs = BTreeMap::new();
        highs.insert("t1".to_owned(), 4);
        s.echoed(&highs, false);
        let unread = agent("t1", 4, Some(3));
        assert_eq!(s.seen_turn(&unread), Some(3));
        assert_eq!(s.look([&unread]), []);
        assert_eq!(s.look([]), []);
        assert_eq!(s.look([&unread]), [write("t1", 4)]);
    }

    #[test]
    fn a_write_stays_known_under_a_later_lower_one_in_the_same_batch() {
        let mut s = SeenTracker::default();
        let t = agent("t1", 5, Some(4));
        assert_eq!(s.look([&t]), [write("t1", 5)]);
        let mut highs = BTreeMap::new();
        highs.insert("t1".to_owned(), 3);
        s.echoed(&highs, false);
        assert_eq!(s.seen_turn(&agent("t1", 5, Some(3))), Some(5));
        highs.insert("t1".to_owned(), 5);
        s.echoed(&highs, false);
        assert_eq!(s.seen_turn(&agent("t1", 5, Some(3))), Some(3));
    }

    #[test]
    fn a_resync_forgets_every_unechoed_write() {
        let mut s = SeenTracker::default();
        s.look([&agent("t1", 2, None)]);
        s.echoed(&BTreeMap::new(), false);
        assert_eq!(s.seen_turn(&agent("t1", 2, None)), Some(2));
        s.echoed(&BTreeMap::new(), true);
        assert_eq!(s.seen_turn(&agent("t1", 2, None)), None);
    }

    fn since_agent(address: &str, state: StatusState, ms: Option<u64>, label: &str) -> Terminal {
        let mut t = agent(address, 1, None);
        t.status.as_mut().unwrap().state = state;
        t.status_ms = ms;
        if !label.is_empty() {
            t.labels.insert(SINCE.into(), label.into());
        }
        t
    }

    fn since_write(terminal: &str, value: &str) -> SinceWrite {
        SinceWrite {
            terminal: terminal.into(),
            value: value.into(),
        }
    }

    #[test]
    fn the_time_is_the_labelled_change_while_phase_and_turn_hold_else_the_cores() {
        let since_of = |state, ms, label| since(&since_agent("t1", state, ms, label));
        assert_eq!(since_of(StatusState::Done, Some(9), "idle 1 4"), Some(4));
        assert_eq!(
            since_of(StatusState::Error, Some(9), "blocked 1 4"),
            Some(4)
        );
        assert_eq!(since_of(StatusState::Working, Some(9), "idle 1 4"), Some(9));
        assert_eq!(
            since_of(StatusState::Idle, Some(9), "idle 0 4"),
            Some(9),
            "a whole turn went by unseen"
        );
        assert_eq!(
            since_of(StatusState::Working, Some(9), "working 1 x"),
            Some(9)
        );
        assert_eq!(
            since_of(StatusState::Working, Some(9), "working 4"),
            Some(9)
        );
        assert_eq!(since_of(StatusState::Working, None, ""), None);
        let mut shell = since_agent("t1", StatusState::Idle, Some(9), "idle 1 4");
        shell.status = None;
        assert_eq!(since(&shell), None);
    }

    #[test]
    fn a_change_is_labelled_once_with_the_cores_time_and_tried_again_after_a_failure() {
        let mut s = SinceTracker::default();
        let working = since_agent("t1", StatusState::Working, Some(5), "idle 1 2");
        assert_eq!(s.writes([&working]), [since_write("t1", "working 1 5")]);
        assert_eq!(s.writes([&working]), [], "in flight");
        let echoed = since_agent("t1", StatusState::Working, Some(5), "working 1 5");
        assert_eq!(s.writes([&echoed]), []);
        let restarted = since_agent("t1", StatusState::Idle, Some(8), "idle 1 3");
        assert_eq!(s.writes([&restarted]), [], "still idle in the same turn");
        let unknown = since_agent("t2", StatusState::Working, None, "");
        let mut done = since_agent("t3", StatusState::Working, Some(5), "");
        done.state = herdr_proto::TerminalState::Finished;
        assert_eq!(s.writes([&unknown, &done]), []);

        let w = s.writes([&working]);
        assert_eq!(w, [since_write("t1", "working 1 5")]);
        s.failed(&w[0]);
        assert_eq!(s.writes([&working]), w, "tried again");
        assert_eq!(s.writes([]), []);
        assert_eq!(s, SinceTracker::default(), "forgets what's gone");
    }

    #[test]
    fn non_agents_finished_terminals_and_failed_writes() {
        let mut s = SeenTracker::default();
        let mut shell = agent("t1", 1, None);
        shell.status = None;
        let mut done = agent("t2", 1, None);
        done.state = herdr_proto::TerminalState::Finished;
        assert_eq!(s.look([&shell, &done]), []);
        let t = agent("t3", 1, None);
        let w = s.look([&t]);
        s.failed(&w[0]);
        assert_eq!(s.seen_turn(&t), None);
        assert_eq!(s.look([&t]), w, "tried again");
        s.retain(|_| false);
        assert_eq!(s, SeenTracker::default());
    }
}
