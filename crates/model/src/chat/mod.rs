pub mod conversation;
pub mod feed;
pub mod outbox;
mod quiet;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use herdr_proto::methods::ExecResult;
use herdr_proto::{RpcError, StatusState, Terminal};
use herdr_shared::machine_of;
use serde::{Deserialize, Serialize};

pub use conversation::{
    Applied, Conversation, Entry, Group, Item, Kind, Known, Live, Picture, Queued, Status,
};
pub use feed::{Call, Failure, Feed, Full, LABEL, Row};
pub use outbox::{Attached, Draft, How, Outbox, Outgoing, Unlanded, Written};

use crate::effect::{Effect, Effects, Level, Request, Toast, Token};
use crate::model::{Model, Pending};
use crate::world::{MachineKey, Place};
use feed::Again;

const FIRST: u32 = 5;
const KEPT: usize = 8;
const PICTURES_AT_ONCE: usize = 2;
/// An empty answer to a request that waits comes no sooner, unless something is wrong.
const SOON: f64 = 1.0;
/// Between looks at a chat beside the focused one while its Pi works.
const LOOK: f64 = 2.0;

/// How a terminal's Pi stood: its state, since when, and its turn.
type Stood = (Option<StatusState>, Option<u64>, u64);

fn stood(terminal: &Terminal) -> Stood {
    let state = terminal.status.as_ref().map(|s| s.state.clone());
    (state, terminal.status_ms, terminal.turn)
}

/// A session by the core it runs on, the same whichever core shows it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key {
    pub core: String,
    pub session: String,
}

/// A small copy of a picture, by the box it fits in.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Copy {
    pub id: String,
    pub size: (u32, u32),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Ask {
    New,
    Old,
    Open(String),
    Full(String),
    Picture(Copy),
    File(String),
    Stop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Whether sessions can show as chats at all.
    On {
        on: bool,
        /// Whether they go on while the window isn't in front, as on a desktop, where it can still
        /// be seen.
        unfocused: bool,
    },
    /// What was saved of the session, after [`Told::Open`].
    Saved(Key, Option<Conversation>),
    /// The same after [`Told::Recall`].
    Recalled(Key, Option<Conversation>),
    Group(Key, String),
    /// A group's rows after the ones it has.
    More(Key, String),
    Full(Key, String),
    /// The pictures on screen with no copy saved.
    Pictures(Key, Vec<Copy>),
    File(Key, String),
    /// Opened with nothing connected, with the terminal to be on once its machine has.
    Away(Key, Place),
    /// How a terminal shows: as its chat or as itself.
    Show {
        terminal: String,
        chat: bool,
    },
    /// What was saved of what he wrote, once after the launch.
    Written(Vec<Written>),
    Draft(Key, String),
    Attach(Key, Vec<Attached>),
    Detach(Key, String),
    /// Sends what's in the box.
    Send(Key),
    /// Puts a message of a session back in the box, of the same one or another.
    TakeBack {
        key: Key,
        id: String,
        to: Key,
    },
    /// Sends a message of one session to another.
    SendHere {
        key: Key,
        id: String,
        to: Key,
    },
    Forget(Key, String),
    /// Where a file landed, after [`Told::Upload`].
    Uploaded(Key, Token, Result<String, Unlanded>),
    Stop(Key),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Open(Key),
    /// As [`Told::Open`], for a session that isn't on screen.
    Recall(Key),
    Save(Key, Conversation),
    Picture(Key, Copy, Arc<[u8]>),
    Log(String),
    /// What he wrote changed. Before anything else goes out if it's `now`.
    Written {
        now: bool,
    },
    /// The box of a session has something else in it than he typed.
    Box(Key),
    Upload {
        token: Token,
        key: Key,
        file: Attached,
        address: String,
    },
    /// Files that no message has any more.
    Forget(Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub open: bool,
    pub rows: Vec<Row>,
    /// Rows after the last one that haven't been asked for.
    pub more: bool,
    pub gone: bool,
    /// What to ask for: from a row's ID, or all of it.
    want: Option<Option<String>>,
}

impl Opened {
    pub fn loading(&self) -> bool {
        self.rows.is_empty() && !self.gone
    }

    /// Asks again from the last row it has.
    fn resume(&mut self) {
        self.want = Some(self.rows.last().map(|r| r.id.clone()));
    }

    fn grew(&mut self) {
        if self.rows.is_empty() {
            return;
        }
        let running = self.rows.iter().find(|r| r.running > 0);
        let from = running.or(self.rows.last().filter(|_| !self.more));
        if let Some(from) = from {
            self.want = Some(Some(from.id.clone()));
        }
    }

    fn heard(&mut self, from: Option<&str>, open: feed::Open) {
        let at = from.and_then(|from| self.rows.iter().position(|r| r.id == from));
        self.rows.truncate(at.unwrap_or(0));
        self.rows.extend(open.rows);
        self.more = open.more > 0;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Whole {
    pub open: bool,
    pub full: Option<Full>,
    pub gone: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    conversation: Conversation,
    loaded: bool,
    feed: Option<Feed>,
    status_ms: u64,
    flying: BTreeMap<Ask, (Token, f64)>,
    again: Again<Ask>,
    /// When its news was asked for last, and how its Pi stood then.
    looked: Option<(Stood, f64)>,
    /// What the feed said makes no sense.
    stopped: BTreeSet<Ask>,
    /// Older messages were asked for by one that's no longer there.
    astray: bool,
    groups: BTreeMap<String, Opened>,
    wholes: BTreeMap<String, Whole>,
    pictures: Vec<Copy>,
    missing: BTreeSet<String>,
    outgoing: Vec<Outgoing>,
}

impl Chat {
    pub fn conversation(&self) -> &Conversation {
        &self.conversation
    }

    /// Whether what was saved of it is in.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn group(&self, id: &str) -> Option<&Opened> {
        self.groups.get(id).filter(|g| g.open)
    }

    pub fn whole(&self, id: &str) -> Option<&Whole> {
        self.wholes.get(id).filter(|w| w.open)
    }

    pub fn status(&self) -> Option<&Status> {
        self.conversation.status()
    }

    /// The messages after the last one, as far as they've got.
    pub fn outgoing(&self) -> &[Outgoing] {
        &self.outgoing
    }

    /// Whether Pi was told to stop and hasn't said it will.
    pub fn stopping(&self) -> bool {
        self.flying.contains_key(&Ask::Stop)
    }

    /// For how many seconds Pi has worked, by its machine's clock.
    pub fn worked(&self, now_ms: u64) -> Option<u64> {
        let status = self.status()?;
        let before = (status.now - status.working?).max(0.0) as u64;
        Some((before + now_ms.saturating_sub(self.status_ms)) / 1000)
    }

    /// Whether something he waits for is on its way.
    fn awaited(&self) -> bool {
        self.flying.keys().any(|ask| match ask {
            Ask::New => !self.conversation.started(),
            Ask::Old | Ask::Stop => false,
            Ask::Open(_) | Ask::Full(_) | Ask::Picture(_) | Ask::File(_) => true,
        })
    }

    fn lost(&mut self) {
        for ask in std::mem::take(&mut self.flying).into_keys() {
            if let Ask::Open(id) = ask
                && let Some(group) = self.groups.get_mut(&id)
                && group.want.is_none()
            {
                group.resume();
            }
        }
        self.again.now();
        self.looked = None;
        self.astray = false;
    }

    fn follow(&mut self, feed: &Feed) {
        if self.feed.as_ref() != Some(feed) {
            self.lost();
            self.stopped.clear();
            self.missing.clear();
            self.feed = Some(feed.clone());
        }
    }

    fn free(&self, ask: &Ask, now: f64) -> bool {
        !self.flying.contains_key(ask) && !self.stopped.contains(ask) && self.again.due(ask, now)
    }

    /// When to look for news without a request that waits for it.
    fn look_at(&self, stood: &Stood) -> Option<f64> {
        let Some((then, at)) = &self.looked else {
            return Some(0.0);
        };
        if then != stood {
            return Some(0.0);
        }
        let works = stood.0 == Some(StatusState::Working)
            || self.status().is_some_and(|s| s.working.is_some());
        works.then_some(at + LOOK)
    }

    fn wants(&self, now: f64, waits: bool, stood: &Stood) -> Vec<(Ask, Call)> {
        let mut wants = Vec::new();
        if !self.loaded {
            return wants;
        }
        let (have, live, status) = self.conversation.says();
        let started = have.is_some();
        let new = Call::New {
            have,
            live,
            status,
            most: (!started).then_some(FIRST),
            wait: if started && waits { feed::WAIT } else { 0 },
        };
        if !started || waits || self.look_at(stood).is_some_and(|at| at <= now) {
            wants.push((Ask::New, new));
        }
        if started
            && !self.astray
            && let Some((before, after)) = self.conversation.hole()
        {
            let old = Call::Old {
                before: before.to_owned(),
                after: after.map(str::to_owned),
            };
            wants.push((Ask::Old, old));
        }
        for (id, group) in self.groups.iter().filter(|(_, g)| g.open && !g.gone) {
            if let Some(from) = &group.want {
                let open = Call::Open {
                    group: id.clone(),
                    from: from.clone(),
                };
                wants.push((Ask::Open(id.clone()), open));
            }
        }
        for (id, whole) in &self.wholes {
            if whole.open && whole.full.is_none() && !whole.gone {
                wants.push((Ask::Full(id.clone()), Call::Full(id.clone())));
            }
        }
        wants.retain(|(ask, _)| self.free(ask, now));
        let loading = |ask: &&Ask| matches!(ask, Ask::Picture(_));
        let room = PICTURES_AT_ONCE.saturating_sub(self.flying.keys().filter(loading).count());
        let pictures = self.pictures.iter().filter(|copy| {
            !self.missing.contains(&copy.id) && self.free(&Ask::Picture((*copy).clone()), now)
        });
        wants.extend(pictures.take(room).map(|copy| {
            let call = Call::Picture {
                id: copy.id.clone(),
                size: copy.size,
            };
            (Ask::Picture(copy.clone()), call)
        }));
        wants
    }
}

/// The sessions read as messages on this device.
#[derive(Clone, Debug, Default)]
pub(crate) struct Chats {
    pub(crate) on: bool,
    unfocused: bool,
    quiet: quiet::Quiet,
    reads: BTreeMap<Key, Chat>,
    /// The last one shown comes last.
    recent: Vec<Key>,
    pub(crate) outboxes: BTreeMap<Key, Outbox>,
    no_curl: BTreeSet<MachineKey>,
    /// The picture to open when it comes, while its session stays on screen.
    picture: Option<(Key, Token)>,
    wake: Option<f64>,
}

impl Chats {
    fn read_last(&mut self, key: &Key) {
        self.recent.retain(|k| k != key);
        self.recent.push(key.clone());
    }

    /// Lets go of the sessions that were only caught up.
    fn drop_unread(&mut self) {
        let (recent, quiet) = (&self.recent, &self.quiet);
        self.reads
            .retain(|key, _| recent.contains(key) || quiet.has(key));
    }
}

fn not_stopped(why: &str) -> Effect {
    Effect::Toast(Toast::new(Level::Error, "Couldn't stop Pi", why))
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Model {
    pub fn chats(&self) -> bool {
        self.chats.on
    }

    fn feed_of(&self, address: &str) -> Option<(Key, Feed)> {
        if !self.chats.on {
            return None;
        }
        let terminal = self.world.terminal(address).filter(|t| t.is_live())?;
        let feed = Feed::of(terminal)?;
        let machine = machine_of(address);
        if self.chats.no_curl.contains(&machine.map(str::to_owned)) {
            return None;
        }
        let key = Key {
            core: self.world.core_of(machine)?.to_owned(),
            session: feed.session.clone(),
        };
        Some((key, feed))
    }

    /// The session a terminal can show as its chat.
    pub fn chat_offered(&self, address: &str) -> Option<Key> {
        self.feed_of(address).map(|(key, _)| key)
    }

    /// The session a terminal shows as its chat.
    pub fn chat_shown(&self, address: &str) -> Option<Key> {
        let key = self.chat_offered(address)?;
        let place = self.world.place_of(address)?;
        (!self.view.as_terminal.contains(&place)).then_some(key)
    }

    pub fn chat(&self, key: &Key) -> Option<&Chat> {
        self.chats.reads.get(key)
    }

    /// Whether a session on screen has its machine connected.
    pub fn chat_reached(&self, key: &Key) -> bool {
        let reachable = |address: &str| {
            let machine = self.world.machine(machine_of(address));
            machine.is_some_and(|m| m.reachable())
        };
        let shown = self.chats_on_screen();
        self.connected && shown.iter().any(|(a, k, _)| k == key && reachable(a))
    }

    /// What Pi asks in its terminal and nowhere else.
    pub fn chat_blocked(&self, address: &str) -> Option<&str> {
        let status = self.world.terminal(address)?.status.as_ref()?;
        (status.state == StatusState::Blocked).then_some(status.msg.as_str())
    }

    /// The terminals drawn as terminals.
    pub fn terminals_on_screen(&self) -> Vec<String> {
        let mut shown = self.visible_terminals();
        shown.retain(|a| self.peek.as_ref() == Some(a) || self.chat_shown(a).is_none());
        shown
    }

    /// Goes on with what another core's model has read, as both know the sessions by their cores.
    pub fn take_chats(&mut self, from: &mut Model) {
        self.view.as_terminal = std::mem::take(&mut from.view.as_terminal);
        let mut taken = std::mem::take(&mut from.chats);
        for chat in taken.reads.values_mut() {
            chat.lost();
            chat.feed = None;
        }
        self.chats.reads = taken.reads;
        self.chats.recent = taken.recent;
        for outbox in taken.outboxes.values_mut() {
            outbox.lost();
        }
        self.chats.outboxes = taken.outboxes;
        self.chats.quiet = taken.quiet;
        self.chats.quiet.stop();
        self.chats.drop_unread();
        self.chats.wake = None;
    }

    pub(crate) fn chats_connected(&mut self, fx: &mut Effects) {
        self.chats.no_curl.clear();
        self.chats_lost(fx);
    }

    pub(crate) fn chats_lost(&mut self, fx: &mut Effects) {
        self.chats.wake = None;
        for chat in self.chats.reads.values_mut() {
            if chat.stopping() {
                fx.push(not_stopped("The connection dropped"));
            }
            chat.lost();
        }
        for outbox in self.chats.outboxes.values_mut() {
            outbox.lost();
        }
        self.chats.quiet.stop();
        self.chats.drop_unread();
    }

    pub(crate) fn chat_event(&mut self, event: Event, fx: &mut Effects) {
        match event {
            Event::On { on, unfocused } => (self.chats.on, self.chats.unfocused) = (on, unfocused),
            Event::Saved(key, saved) => {
                self.chats.read_last(&key);
                let chat = self.chats.reads.entry(key).or_default();
                if !chat.loaded {
                    chat.conversation = saved.unwrap_or_default();
                    chat.loaded = true;
                }
            }
            Event::Recalled(key, saved) => {
                if let Some(chat) = self.chats.reads.get_mut(&key).filter(|c| !c.loaded) {
                    chat.conversation = saved.unwrap_or_default();
                    chat.loaded = true;
                }
            }
            Event::Group(key, id) => {
                let Some(chat) = self.chats.reads.get_mut(&key) else {
                    return;
                };
                let group = chat.groups.entry(id).or_default();
                group.open = !group.open;
                if group.open && (group.gone || group.rows.is_empty()) {
                    group.gone = false;
                    group.want = Some(None);
                }
            }
            Event::More(key, id) => {
                let chat = self.chats.reads.get_mut(&key);
                if let Some(group) = chat.and_then(|c| c.groups.get_mut(&id)) {
                    group.resume();
                }
            }
            Event::Full(key, id) => {
                let Some(chat) = self.chats.reads.get_mut(&key) else {
                    return;
                };
                let whole = chat.wholes.entry(id).or_default();
                whole.open = !whole.open;
                whole.gone = false;
            }
            Event::Pictures(key, wanted) => {
                if let Some(chat) = self.chats.reads.get_mut(&key) {
                    chat.pictures = wanted;
                }
            }
            Event::File(key, id) => self.open_chat_picture(&key, id, fx),
            Event::Away(key, place) => {
                self.chats.read_last(&key);
                self.view.place = Some(place);
            }
            Event::Show { terminal, chat } => {
                let Some(place) = self.world.place_of(&terminal) else {
                    return;
                };
                if chat {
                    self.view.as_terminal.remove(&place);
                } else {
                    self.view.as_terminal.insert(place);
                }
            }
            Event::Written(written) => self.chats_written(written),
            Event::Draft(key, text) => self.wrote(key, text, fx),
            Event::Attach(key, files) => self.attached(key, files, fx),
            Event::Detach(key, id) => self.detached(&key, &id, fx),
            Event::Send(key) => self.send_draft(key, fx),
            Event::TakeBack { key, id, to } => self.take_back(&key, &id, &to, fx),
            Event::SendHere { key, id, to } => self.send_here(&key, &id, to, fx),
            Event::Forget(key, id) => self.forget_message(&key, &id, fx),
            Event::Uploaded(key, token, landed) => self.uploaded(&key, token, landed, fx),
            Event::Stop(key) => self.stop_pi(&key, fx),
        }
    }

    fn stop_pi(&mut self, key: &Key, fx: &mut Effects) {
        let Some(chat) = self.chats.reads.get(key).filter(|c| !c.stopping()) else {
            return;
        };
        let Some(since) = chat.status().and_then(|s| s.working) else {
            return;
        };
        let shown = self.chats_on_screen();
        let found = shown.into_iter().find(|(_, k, _)| k == key);
        match found.filter(|_| self.chat_reached(key)) {
            Some((address, _, feed)) => {
                self.ask_chat(key, &address, &feed, Ask::Stop, &Call::Stop(since), fx);
            }
            None => fx.push(not_stopped("Its machine isn't connected")),
        }
    }

    fn open_chat_picture(&mut self, key: &Key, id: String, fx: &mut Effects) {
        let shown = self.chats_on_screen();
        let found = shown.into_iter().find(|(_, k, _)| k == key);
        let Some((address, _, feed)) = found.filter(|_| self.connected) else {
            fx.push(Effect::Toast(Toast::new(
                Level::Error,
                "Can't open the picture",
                "Its machine isn't connected",
            )));
            return;
        };
        let ask = Ask::File(id.clone());
        let flying = |chats: &Chats| Some(chats.reads.get(key)?.flying.get(&ask)?.0);
        if self.chats.reads.contains_key(key) && flying(&self.chats).is_none() {
            self.ask_chat(key, &address, &feed, ask.clone(), &Call::File(id), fx);
        }
        self.chats.picture = flying(&self.chats).map(|token| (key.clone(), token));
    }

    fn chats_on_screen(&self) -> Vec<(String, Key, Feed)> {
        let tab = self.shown_tab().map(|tab| self.view.shown_root(tab));
        let addresses = tab.map(|root| root.addresses()).unwrap_or_default();
        addresses
            .into_iter()
            .filter(|a| self.chat_shown(a).is_some())
            .filter_map(|a| {
                let (key, feed) = self.feed_of(&a)?;
                Some((a, key, feed))
            })
            .collect()
    }

    pub(crate) fn settle_chats(&mut self, fx: &mut Effects) {
        if !self.chats.on {
            return;
        }
        let machines = self.world.machines();
        let away: Vec<MachineKey> = machines
            .filter(|(_, m)| !m.reachable())
            .map(|(key, _)| key.clone())
            .collect();
        self.chats.no_curl.retain(|m| !away.contains(m));
        let shown = self.chats_on_screen();
        let left = |(key, _): &mut (Key, Token)| !shown.iter().any(|(_, k, _)| k == key);
        self.chats.picture.take_if(left);
        for (_, key, _) in &shown {
            if self.chats.recent.last() != Some(key) {
                self.chats.read_last(key);
            }
            if !self.chats.reads.contains_key(key) {
                self.chats.reads.insert(key.clone(), Chat::default());
                fx.push(Effect::Chat(Told::Open(key.clone())));
            }
        }
        while self.chats.recent.len() > KEPT.max(shown.len()) {
            self.chats.recent.remove(0);
        }
        self.chats.drop_unread();
        let mut wake = self.settle_outboxes(fx);
        self.show_outgoing(&shown);
        let looking = self.window_active || self.chats.unfocused;
        if !(self.connected && self.listed && looking) {
            self.wake_chats(wake, fx);
            return;
        }
        let waiting = self.waiting_chat(&shown, &away);
        for (address, key, feed) in &shown {
            if away.contains(&machine_of(address).map(str::to_owned)) {
                continue;
            }
            let now = self.now;
            let stood = self.world.terminal(address).map(stood).unwrap_or_default();
            let Some(chat) = self.chats.reads.get_mut(key) else {
                continue;
            };
            chat.follow(feed);
            let waits = waiting.as_ref() == Some(key);
            let wants = chat.wants(now, waits, &stood);
            if wants.iter().any(|(ask, _)| *ask == Ask::New) {
                chat.looked = Some((stood.clone(), now));
            }
            let look = chat.look_at(&stood).filter(|at| !waits && *at > now);
            let next = chat.again.next(now);
            wake = wake.into_iter().chain(next).chain(look).reduce(f64::min);
            for (ask, call) in wants {
                self.ask_chat(key, address, feed, ask, &call, fx);
            }
        }
        let quiet = self.settle_quiet(&shown, fx);
        wake = wake.into_iter().chain(quiet).reduce(f64::min);
        self.wake_chats(wake, fx);
    }

    /// The one chat whose request may wait, as herdr-core runs few commands at once for everyone.
    fn waiting_chat(&self, shown: &[(String, Key, Feed)], away: &[MachineKey]) -> Option<Key> {
        let focused = self.focused_terminal();
        let near = |a: &str| !away.contains(&machine_of(a).map(str::to_owned));
        let mut chats = shown.iter().filter(|(a, ..)| near(a));
        let chat = chats
            .clone()
            .find(|(a, ..)| Some(a.as_str()) == focused)
            .or_else(|| chats.next());
        chat.map(|(_, key, _)| key.clone())
    }

    fn wake_chats(&mut self, wake: Option<f64>, fx: &mut Effects) {
        if wake.is_some() && wake != self.chats.wake {
            fx.push(Effect::WakeAt(wake.unwrap_or(self.now)));
        }
        self.chats.wake = wake;
    }

    fn show_outgoing(&mut self, shown: &[(String, Key, Feed)]) {
        let keys: Vec<Key> = self.chats.reads.keys().cloned().collect();
        for key in keys {
            let left = shown.iter().find(|(_, k, _)| *k == key);
            let left = left.map(|(address, ..)| self.left_behind(&key, address));
            let outbox = self.chats.outboxes.get(&key);
            let Some(chat) = self.chats.reads.get_mut(&key) else {
                continue;
            };
            let none = Outbox::default();
            let mut outgoing = outbox.unwrap_or(&none).outgoing(chat.conversation.status());
            outgoing.extend(left.unwrap_or_default());
            chat.outgoing = outgoing;
        }
    }

    fn ask_chat(
        &mut self,
        key: &Key,
        address: &str,
        feed: &Feed,
        ask: Ask,
        call: &Call,
        fx: &mut Effects,
    ) {
        let exec = call.exec(feed, machine_of(address));
        let token = self.token();
        let from = match call {
            Call::Open { from, .. } => from.clone(),
            Call::Old { before, .. } => Some(before.clone()),
            _ => None,
        };
        let after = match call {
            Call::Old { after, .. } => after.clone(),
            _ => None,
        };
        let waits = matches!(call, Call::New { wait, .. } if *wait > 0);
        let pending = Pending::Chat(Box::new(Sent {
            key: key.clone(),
            machine: machine_of(address).map(str::to_owned),
            ask: ask.clone(),
            from,
            after,
            waits,
        }));
        self.pending.insert(token, pending);
        if let Some(chat) = self.chats.reads.get_mut(key) {
            if let Ask::Open(id) = &ask
                && let Some(group) = chat.groups.get_mut(id)
            {
                group.want = None;
            }
            chat.flying.insert(ask, (token, self.now));
        }
        fx.push(Effect::Call {
            token,
            request: Request::Exec(exec),
        });
    }

    pub(crate) fn chat_answered(
        &mut self,
        token: Token,
        sent: Sent,
        ran: &Result<ExecResult, RpcError>,
        fx: &mut Effects,
    ) {
        let key = sent.key.clone();
        let flying = self.chats.reads.get(&key).and_then(|c| {
            let (flying, _) = c.flying.get(&sent.ask)?;
            Some(*flying)
        });
        let caught_up = sent.ask == Ask::New && self.chats.quiet.has(&key);
        self.chat_heard(token, sent, ran, fx);
        if caught_up && flying == Some(token) {
            self.quiet_heard(&key, ran);
        }
    }

    fn chat_heard(
        &mut self,
        token: Token,
        sent: Sent,
        ran: &Result<ExecResult, RpcError>,
        fx: &mut Effects,
    ) {
        let now = self.now;
        let Sent {
            key,
            machine,
            ask,
            from,
            after,
            waits,
        } = sent;
        let Some(chat) = self.chats.reads.get_mut(&key) else {
            return;
        };
        let asked = match chat.flying.get(&ask) {
            Some((flying, at)) if *flying == token => *at,
            _ => return,
        };
        chat.flying.remove(&ask);
        let failed = match &ask {
            Ask::New => feed::answer::<feed::New>(ran).map(|new| {
                let empty = new == feed::New::default();
                if new.status.is_some() {
                    chat.status_ms = wall_ms();
                }
                let fresh: Vec<(String, bool)> = new
                    .items
                    .iter()
                    .flatten()
                    .filter_map(|i| {
                        let Some(Known::Group(now)) = i.known() else {
                            return None;
                        };
                        let had = chat.conversation.item(&i.id);
                        let less = had.is_some_and(|had| match had.known() {
                            Some(Known::Group(had)) => now.lost_some_of(had),
                            _ => false,
                        });
                        Some((i.id.clone(), less))
                    })
                    .collect();
                if chat.conversation.apply(new) == Applied::Saved {
                    let saved = Told::Save(key.clone(), chat.conversation.clone());
                    fx.push(Effect::Chat(saved));
                }
                for (id, less) in fresh {
                    match chat.groups.get_mut(&id) {
                        Some(group) if less => group.want = Some(None),
                        Some(group) => group.grew(),
                        None => {}
                    }
                }
                chat.astray = false;
                let outbox = self.chats.outboxes.get_mut(&key);
                let went = outbox
                    .zip(chat.conversation.status())
                    .and_then(|(outbox, status)| outbox.confirm(status, token));
                if let Some(files) = went {
                    fx.push(Effect::Chat(Told::Written { now: true }));
                    fx.push(Effect::Chat(Told::Forget(files)));
                }
                !(empty && waits && now - asked < SOON)
            }),
            Ask::Old => feed::answer::<feed::Old>(ran).map(|old| {
                let before = from.as_deref().unwrap_or_default();
                if chat.conversation.fill(before, after.as_deref(), old) {
                    let saved = Told::Save(key.clone(), chat.conversation.clone());
                    fx.push(Effect::Chat(saved));
                }
                true
            }),
            Ask::Open(id) => feed::answer::<feed::Open>(ran).map(|open| {
                if let Some(group) = chat.groups.get_mut(id) {
                    let ran = |id: &str| group.rows.iter().any(|r| r.id == id && r.running > 0);
                    // All of it was all there was while it ran.
                    for row in open.rows.iter().filter(|r| r.running == 0 && ran(&r.id)) {
                        if let Some(whole) = chat.wholes.get_mut(&row.id) {
                            whole.full = None;
                        }
                        chat.flying.remove(&Ask::Full(row.id.clone()));
                    }
                    group.heard(from.as_deref(), open);
                }
                true
            }),
            Ask::Full(id) => feed::answer::<Full>(ran).map(|full| {
                chat.wholes.entry(id.clone()).or_default().full = Some(full);
                true
            }),
            Ask::Picture(copy) => feed::sent(ran).map(|bytes| {
                chat.pictures.retain(|c| c != copy);
                let told = Told::Picture(key.clone(), copy.clone(), bytes.into());
                fx.push(Effect::Chat(told));
                true
            }),
            Ask::Stop => {
                let why = match feed::answer::<feed::Sent>(ran) {
                    Ok(_) => return,
                    Err(Failure::NoFeed) => "Pi isn't running",
                    Err(Failure::Refused(_)) => "This Pi can't be stopped from here",
                    Err(_) => "No answer from its machine",
                };
                fx.push(not_stopped(why));
                return;
            }
            Ask::File(_) => match feed::answer::<feed::File>(ran) {
                _ if self.chats.picture.take_if(|(_, t)| *t == token).is_none() => return,
                Ok(file) => {
                    self.open_pictures(machine, &file.list, fx);
                    return;
                }
                Err(failure) => {
                    let why = match &failure {
                        Failure::Refused(r) if r.name == "gone" => "It can't be opened any more",
                        Failure::NoFeed => "Pi isn't running",
                        _ => "No answer from its machine",
                    };
                    fx.push(Effect::Toast(Toast::new(
                        Level::Error,
                        "Can't open the picture",
                        why,
                    )));
                    return;
                }
            },
        };
        let failure = match failed {
            Ok(true) => {
                chat.again.answered(&ask);
                return;
            }
            Ok(false) => {
                chat.again.failed(ask, now);
                return;
            }
            Err(failure) => failure,
        };
        match failure {
            Failure::NoChat => {
                self.chats.no_curl.insert(machine);
                return;
            }
            Failure::NoFeed => {
                chat.conversation.no_feed();
            }
            Failure::Lost => {}
            Failure::Refused(refusal) => {
                let log = format!("the chat's {ask:?}: {}: {}", refusal.name, refusal.why);
                fx.push(Effect::Chat(Told::Log(log)));
                match (refusal.name.as_str(), &ask) {
                    ("bad" | "call", _) => {
                        chat.stopped.insert(ask);
                        return;
                    }
                    ("nopic", Ask::Picture(copy)) => {
                        chat.missing.insert(copy.id.clone());
                        return;
                    }
                    ("gone", Ask::Old) => {
                        chat.astray = true;
                        return;
                    }
                    ("gone", Ask::Open(id)) => {
                        let group = chat.groups.entry(id.clone()).or_default();
                        // The row it asked from may have left the group, and the group not.
                        group.gone = from.is_none();
                        group.want = from.map(|_| None);
                        return;
                    }
                    ("gone", Ask::Full(id)) => {
                        chat.wholes.entry(id.clone()).or_default().gone = true;
                        return;
                    }
                    ("gone", Ask::Picture(copy)) => {
                        chat.missing.insert(copy.id.clone());
                        return;
                    }
                    _ => {}
                }
            }
        }
        if let Ask::Open(id) = &ask
            && let Some(group) = chat.groups.get_mut(id)
        {
            group.want.get_or_insert(from);
        }
        if ask == Ask::New {
            chat.looked = None;
        }
        chat.again.failed(ask, now);
    }
}

/// What an answer is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sent {
    key: Key,
    machine: MachineKey,
    ask: Ask,
    from: Option<String>,
    after: Option<String>,
    waits: bool,
}

impl Model {
    /// Forgets how closed terminals showed.
    pub(crate) fn prune_chats(&mut self) {
        let world = &self.world;
        let closed = |place: &Place| {
            let address = world.address_at(place)?;
            let machine = world.machine(machine_of(&address))?;
            Some(machine.reachable() && world.terminal(&address).is_none())
        };
        self.view
            .as_terminal
            .retain(|place| closed(place) != Some(true));
        self.chats.quiet.prune(|address| world.is_live(address));
    }
}
