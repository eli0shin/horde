use herdr_proto::RpcError;
use herdr_proto::methods::ExecResult;
use herdr_shared::{fresh_id, machine_of};
use serde::{Deserialize, Serialize};

use super::conversation::{Conversation, Status};
use super::feed::{self, Again, Call, Failure, Feed};
use super::{Key, Told};
use crate::effect::{Effect, Effects, Level, Request, Toast, Token};
use crate::model::{Model, Pending};
use crate::world::{Place, World};

/// The most a message's text takes, in bytes of UTF-8.
pub const MOST: usize = 262_144;

/// A file in a message. This device keeps it until the message is in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attached {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed: Option<Landed>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landed {
    pub path: String,
    /// The terminal it's beside. It goes when that terminal does.
    pub beside: Place,
}

impl Attached {
    pub fn new(name: impl Into<String>) -> Attached {
        Attached {
            id: fresh_id("f"),
            name: name.into(),
            landed: None,
        }
    }

    /// Whether it's on a terminal's machine, for as long as the terminal it's beside is there.
    fn near(&self, place: &Place, world: &World) -> bool {
        self.landed.as_ref().is_some_and(|l| {
            let beside = world.address_at(&l.beside);
            l.beside.core == place.core && beside.is_some_and(|a| world.is_live(&a))
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Attached>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }

    /// What goes in, with the files that landed before the text.
    fn whole(&self) -> String {
        let landed = self.files.iter().filter_map(|f| f.landed.as_ref());
        let paths: Vec<String> = landed.map(|l| l.path.clone()).collect();
        let paths = quote_paths(&paths);
        match self.text.trim().is_empty() {
            true => paths.trim_end().to_owned(),
            false => format!("{paths}{}", self.text),
        }
    }

    fn put_before(&mut self, other: Draft) {
        let texts = [other.text, std::mem::take(&mut self.text)];
        let texts: Vec<String> = texts.into_iter().filter(|t| !t.trim().is_empty()).collect();
        self.text = texts.join("\n\n");
        self.files.splice(0..0, other.files);
    }
}

pub fn quote_paths(paths: &[String]) -> String {
    let plain = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "/._-+=,:@%~".contains(c))
    };
    let mut out = String::new();
    for p in paths {
        if plain(p) {
            out.push_str(p);
        } else {
            out.push('\'');
            out.push_str(&p.replace('\'', "'\\''"));
            out.push('\'');
        }
        out.push(' ');
    }
    out
}

/// A message he sent that isn't in the conversation yet, as far as this device knows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    #[serde(rename = "n")]
    pub id: String,
    #[serde(flatten)]
    pub draft: Draft,
    /// The terminal the session was in. The message goes to it while it has the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Place>,
    /// The feed may have it: it can't change any more, nor go in as another message.
    #[serde(default)]
    tried: bool,
    /// The feed has it on disk.
    #[serde(default)]
    held: bool,
    /// When the feed said so, if that was since the launch.
    #[serde(skip)]
    held_at: Option<Token>,
    #[serde(default)]
    told: bool,
    #[serde(skip)]
    repeated: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Doing {
    Upload(Token, String),
    Send {
        token: Token,
        since: f64,
        /// No request with it may have come before.
        first: bool,
        /// It was tried before, since the launch.
        again: bool,
    },
}

/// What he has written to one session.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outbox {
    pub draft: Draft,
    pub messages: Vec<Message>,
    #[serde(skip)]
    doing: Option<Doing>,
    #[serde(skip)]
    again: Again<()>,
    #[serde(skip)]
    feed: Option<Feed>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Written {
    #[serde(flatten)]
    pub key: Key,
    #[serde(flatten)]
    pub outbox: Outbox,
}

/// How far a message has got.
#[derive(Clone, Debug, PartialEq)]
pub enum How {
    Waiting,
    /// On its way for the first time, since then.
    Sending(f64),
    Uploading(String),
    /// Pi gets it at the end of a turn.
    Queued,
    Held,
    /// Written for a session that was in this terminal before, or whose own closed.
    Elsewhere {
        from: Key,
        closed: bool,
        /// Its session may have it.
        tried: bool,
    },
}

/// A message after the last one in the conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub id: String,
    pub text: String,
    pub files: Vec<Attached>,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlanded {
    /// The connection went.
    Lost,
    Refused(String),
}

impl Outbox {
    pub(super) fn is_empty(&self) -> bool {
        self.draft == Draft::default() && self.messages.is_empty()
    }

    fn at(&self, id: &str) -> Option<usize> {
        self.messages.iter().position(|m| m.id == id)
    }

    /// The one to send, as they go in order.
    fn next(&self) -> Option<&Message> {
        self.messages.iter().find(|m| !m.held)
    }

    pub(super) fn lost(&mut self) {
        self.doing = None;
        self.again.now();
        for message in &mut self.messages {
            message.held_at = None;
        }
    }

    fn files(&self) -> impl Iterator<Item = &Attached> {
        let messages = self.messages.iter().flat_map(|m| &m.draft.files);
        self.draft.files.iter().chain(messages)
    }

    /// Takes out what the conversation has. The files of those that went, or `None` when none did.
    pub(super) fn settle(&mut self, conversation: &Conversation) -> Option<Vec<String>> {
        self.drop_where(|m| conversation.has_sent(&m.id))
    }

    /// Takes out what the feed had, and no longer has with Pi idle: it went in on another branch.
    /// `asked` is the request the status is from.
    pub(super) fn confirm(&mut self, status: &Status, asked: Token) -> Option<Vec<String>> {
        if status.working.is_some() {
            return None;
        }
        let waits = |id: &str| status.waiting.iter().any(|q| q.id == id);
        self.drop_where(|m| m.held && m.held_at.is_none_or(|at| at < asked) && !waits(&m.id))
    }

    fn drop_where(&mut self, gone: impl Fn(&Message) -> bool) -> Option<Vec<String>> {
        let (went, left): (Vec<Message>, Vec<Message>) = std::mem::take(&mut self.messages)
            .into_iter()
            .partition(gone);
        self.messages = left;
        let files = went.iter().flat_map(|m| &m.draft.files);
        (!went.is_empty()).then(|| files.map(|f| f.id.clone()).collect())
    }

    pub(super) fn outgoing(&self, status: Option<&Status>) -> Vec<Outgoing> {
        let queue = status.map_or(&[][..], |s| &s.waiting);
        let working = status.is_some_and(|s| s.working.is_some());
        let mut out: Vec<Outgoing> = Vec::new();
        for queued in queue.iter().filter(|q| self.at(&q.id).is_none()) {
            out.push(Outgoing {
                id: queued.id.clone(),
                text: queued.text.clone(),
                files: Vec::new(),
                how: How::Queued,
            });
        }
        let next = self.next().map(|m| m.id.as_str());
        out.extend(self.messages.iter().map(|m| {
            let waits = queue.iter().any(|q| q.id == m.id);
            let how = match &self.doing {
                _ if m.held && waits && working => How::Queued,
                _ if m.held => How::Held,
                Some(Doing::Upload(_, file)) if next == Some(&*m.id) => {
                    How::Uploading(file.clone())
                }
                Some(Doing::Send {
                    since,
                    again: false,
                    ..
                }) if next == Some(&*m.id) => How::Sending(*since),
                _ => How::Waiting,
            };
            m.outgoing(how)
        }));
        out
    }
}

impl Message {
    fn outgoing(&self, how: How) -> Outgoing {
        Outgoing {
            id: self.id.clone(),
            text: self.draft.text.clone(),
            files: self.draft.files.clone(),
            how,
        }
    }
}

fn saved(fx: &mut Effects) {
    fx.push(Effect::Chat(Told::Written { now: true }));
}

fn forgotten(files: Vec<String>, fx: &mut Effects) {
    saved(fx);
    if !files.is_empty() {
        fx.push(Effect::Chat(Told::Forget(files)));
    }
}

fn unsent(title: &str, why: impl Into<String>) -> Effect {
    Effect::Toast(Toast::new(Level::Error, title, why))
}

fn too_long(text: &str) -> bool {
    text.len() > MOST
}

/// Whether the terminal at `place` is known to be gone.
fn closed(world: &World, place: &Place) -> bool {
    world.address_at(place).is_some_and(|address| {
        let machine = world.machine(machine_of(&address));
        machine.is_some_and(|m| m.reachable()) && !world.is_live(&address)
    })
}

const TOO_LONG: &str = "It's too long. Put it in a file and attach that.";
const NOT_SENT: &str = "Your message wasn't sent";

impl Model {
    /// What he has written and isn't in, for every session.
    pub fn written(&self) -> Vec<Written> {
        let all = self.chats.outboxes.iter();
        all.filter(|(_, outbox)| !outbox.is_empty())
            .map(|(key, outbox)| Written {
                key: key.clone(),
                outbox: outbox.clone(),
            })
            .collect()
    }

    /// The files that go with what he has written.
    pub fn written_files(&self) -> Vec<String> {
        let all = self.chats.outboxes.values().flat_map(Outbox::files);
        all.map(|f| f.id.clone()).collect()
    }

    pub fn draft(&self, key: &Key) -> Draft {
        let outbox = self.chats.outboxes.get(key);
        outbox.map(|o| o.draft.clone()).unwrap_or_default()
    }

    pub(super) fn chats_written(&mut self, written: Vec<Written>) {
        let mine = &mut self.chats.outboxes;
        mine.extend(written.into_iter().map(|w| (w.key, w.outbox)));
    }

    pub(super) fn wrote(&mut self, key: Key, text: String, fx: &mut Effects) {
        let outbox = self.chats.outboxes.entry(key).or_default();
        if outbox.draft.text != text {
            outbox.draft.text = text;
            fx.push(Effect::Chat(Told::Written { now: false }));
        }
    }

    pub(super) fn attached(&mut self, key: Key, files: Vec<Attached>, fx: &mut Effects) {
        let outbox = self.chats.outboxes.entry(key).or_default();
        outbox.draft.files.extend(files);
        saved(fx);
    }

    pub(super) fn detached(&mut self, key: &Key, id: &str, fx: &mut Effects) {
        if let Some(outbox) = self.chats.outboxes.get_mut(key) {
            outbox.draft.files.retain(|f| f.id != id);
            forgotten(vec![id.to_owned()], fx);
        }
    }

    pub(super) fn send_draft(&mut self, key: Key, fx: &mut Effects) {
        let from = self.place_showing(&key);
        let outbox = self.chats.outboxes.entry(key.clone()).or_default();
        if outbox.draft.is_empty() {
            return;
        }
        if too_long(&outbox.draft.text) {
            fx.push(unsent(NOT_SENT, TOO_LONG));
            return;
        }
        let mut draft = std::mem::take(&mut outbox.draft);
        draft.text.retain(|c| c != '\0');
        outbox.messages.push(Message {
            id: fresh_id("m"),
            draft,
            from,
            tried: false,
            held: false,
            held_at: None,
            told: false,
            repeated: false,
        });
        saved(fx);
        fx.push(Effect::Chat(Told::Box(key)));
    }

    fn place_showing(&self, key: &Key) -> Option<Place> {
        let shown = self.chats_on_screen();
        let address = shown.iter().find(|(_, k, _)| k == key).map(|(a, ..)| a);
        match address {
            Some(address) => self.world.place_of(address),
            None => self.view.place.clone(),
        }
    }

    /// Puts a message back in the box, ahead of what's there.
    pub(super) fn take_back(&mut self, key: &Key, id: &str, to: &Key, fx: &mut Effects) {
        let Some(message) = self.unsent_out(key, id) else {
            return;
        };
        let outbox = self.chats.outboxes.entry(to.clone()).or_default();
        outbox.draft.put_before(message.draft);
        saved(fx);
        fx.push(Effect::Chat(Told::Box(to.clone())));
    }

    /// Takes out a message the feed can't have.
    fn unsent_out(&mut self, key: &Key, id: &str) -> Option<Message> {
        let outbox = self.chats.outboxes.get(key)?;
        (!outbox.messages[outbox.at(id)?].tried).then(|| self.taken_out(key, id))?
    }

    fn taken_out(&mut self, key: &Key, id: &str) -> Option<Message> {
        let outbox = self.chats.outboxes.get_mut(key)?;
        let at = outbox.at(id)?;
        if outbox.next().is_some_and(|m| m.id == id) {
            outbox.doing = None;
            outbox.again.now();
        }
        Some(outbox.messages.remove(at))
    }

    /// Sends a message that was for another session to this one, as a new message.
    pub(super) fn send_here(&mut self, key: &Key, id: &str, to: Key, fx: &mut Effects) {
        let from = self.place_showing(&to);
        if let Some(message) = self.unsent_out(key, id) {
            let outbox = self.chats.outboxes.entry(to).or_default();
            outbox.messages.push(Message {
                id: fresh_id("m"),
                draft: message.draft,
                from,
                tried: false,
                held: false,
                held_at: None,
                told: false,
                repeated: false,
            });
            saved(fx);
        }
    }

    pub(super) fn forget_message(&mut self, key: &Key, id: &str, fx: &mut Effects) {
        if let Some(message) = self.taken_out(key, id) {
            let files = message.draft.files.into_iter().map(|f| f.id);
            forgotten(files.collect(), fx);
        }
    }

    /// The terminals whose Pi has a session open, with their feeds. The ones on screen come first.
    fn terminals_with(&self, key: &Key) -> impl Iterator<Item = (String, Feed)> {
        let world = &self.world;
        let reachable = |address: &str| {
            let machine = world.machine(machine_of(address));
            machine.is_some_and(|m| m.reachable())
        };
        let shown = self.chats_on_screen().into_iter().map(|(a, ..)| a);
        let all = shown.chain(world.live().map(|t| t.address.clone()));
        all.filter_map(move |address| {
            let (own, feed) = self.feed_of(&address)?;
            (own == *key && reachable(&address)).then_some((address, feed))
        })
    }

    /// The terminal the next message goes to, with its feed.
    fn terminal_with(&self, key: &Key) -> Option<(String, Feed)> {
        let next = self.chats.outboxes.get(key).and_then(Outbox::next);
        let from = next.and_then(|m| self.world.address_at(m.from.as_ref()?));
        let own = self
            .terminals_with(key)
            .find(|(a, _)| Some(a) == from.as_ref());
        own.or_else(|| self.terminals_with(key).next())
    }

    /// Where else the next message could go. Only for when nobody is there to take it: another Pi
    /// can't tell that the first one has it.
    fn another_with(&self, key: &Key) -> Option<(Place, Feed)> {
        let (used, _) = self.terminal_with(key)?;
        let mut others = self.terminals_with(key).filter(|(a, _)| *a != used);
        let (address, feed) = others.next()?;
        Some((self.world.place_of(&address)?, feed))
    }

    /// Sends what waits, whichever sessions are on screen.
    pub(super) fn settle_outboxes(&mut self, fx: &mut Effects) -> Option<f64> {
        for (key, chat) in &self.chats.reads {
            let outbox = self.chats.outboxes.get_mut(key);
            let went = outbox.and_then(|o| o.settle(chat.conversation()));
            if let Some(files) = went {
                forgotten(files, fx);
            }
        }
        if !(self.connected && self.listed) {
            return None;
        }
        let waiting = self.chats.outboxes.iter();
        let waiting: Vec<Key> = waiting
            .filter(|(_, o)| o.next().is_some())
            .map(|(key, _)| key.clone())
            .collect();
        let mut wake: Option<f64> = None;
        for key in waiting {
            let Some((address, feed)) = self.terminal_with(&key) else {
                self.say_its_gone(&key, fx);
                continue;
            };
            let Some(place) = self.world.place_of(&address) else {
                continue;
            };
            let now = self.now;
            let token = self.token();
            let Some(outbox) = self.chats.outboxes.get_mut(&key) else {
                continue;
            };
            if outbox.feed.as_ref() != Some(&feed) {
                outbox.feed = Some(feed.clone());
                outbox.again.now();
            }
            if outbox.doing.is_some() {
                continue;
            }
            if !outbox.again.due(&(), now) {
                wake = wake
                    .into_iter()
                    .chain(outbox.again.next(now))
                    .reduce(f64::min);
                continue;
            }
            let Some(message) = outbox.messages.iter_mut().find(|m| !m.held) else {
                continue;
            };
            let mut files = message.draft.files.iter().filter(|_| !message.tried);
            if let Some(file) = files.find(|f| !f.near(&place, &self.world)) {
                outbox.doing = Some(Doing::Upload(token, file.id.clone()));
                fx.push(Effect::Chat(Told::Upload {
                    token,
                    key,
                    file: file.clone(),
                    address,
                }));
                continue;
            }
            let text = message.draft.whole();
            let id = message.id.clone();
            if too_long(&text) {
                self.take_back(&key, &id, &key, fx);
                fx.push(unsent(NOT_SENT, TOO_LONG));
                continue;
            }
            let first = !std::mem::replace(&mut message.tried, true);
            if first {
                saved(fx);
            }
            outbox.doing = Some(Doing::Send {
                token,
                since: now,
                first,
                again: std::mem::replace(&mut message.repeated, true),
            });
            let call = Call::Send {
                session: key.session.clone(),
                id: id.clone(),
                text,
            };
            let exec = call.exec(&feed, machine_of(&address));
            self.pending.insert(token, Pending::Message(key, id));
            fx.push(Effect::Call {
                token,
                request: Request::Exec(exec),
            });
        }
        wake
    }

    /// Whether another session has the terminal at `place`, and shows as its terminal.
    fn taken_over(&self, place: &Place) -> bool {
        let address = self.world.address_at(place);
        address.is_some_and(|a| self.chat_offered(&a).is_some() && self.chat_shown(&a).is_none())
    }

    /// Says once that a message's session isn't open in any terminal, when the one it was in closed
    /// or has another that doesn't show the message.
    fn say_its_gone(&mut self, key: &Key, fx: &mut Effects) {
        let Some(outbox) = self.chats.outboxes.get(key) else {
            return;
        };
        let from = outbox.messages.iter().filter_map(|m| m.from.as_ref());
        let gone = |p: &&Place| closed(&self.world, p) || self.taken_over(p);
        let gone: Vec<Place> = from.filter(gone).cloned().collect();
        let Some(outbox) = self.chats.outboxes.get_mut(key) else {
            return;
        };
        for message in outbox.messages.iter_mut().filter(|m| !m.held && !m.told) {
            if message.from.as_ref().is_some_and(|p| gone.contains(p)) {
                message.told = true;
                saved(fx);
                let text = message.draft.text.chars().take(200).collect::<String>();
                fx.push(unsent("A message waits for a closed session", text));
            }
        }
    }

    pub(super) fn uploaded(
        &mut self,
        key: &Key,
        token: Token,
        landed: Result<String, Unlanded>,
        fx: &mut Effects,
    ) {
        let now = self.now;
        let beside = self
            .terminal_with(key)
            .and_then(|(address, _)| self.world.place_of(&address));
        let Some(outbox) = self.chats.outboxes.get_mut(key) else {
            return;
        };
        let file = match &outbox.doing {
            Some(Doing::Upload(doing, file)) if *doing == token => file.clone(),
            _ => return,
        };
        outbox.doing = None;
        let Some(message) = outbox.messages.iter_mut().find(|m| !m.held) else {
            return;
        };
        let Some(file) = message.draft.files.iter_mut().find(|f| f.id == file) else {
            return;
        };
        match (landed, beside) {
            (Ok(path), Some(beside)) => {
                file.landed = Some(Landed { path, beside });
                saved(fx);
            }
            (Ok(_), None) | (Err(Unlanded::Lost), _) => outbox.again.failed((), now),
            (Err(Unlanded::Refused(why)), _) => {
                let (id, title) = (message.id.clone(), format!("Couldn't send {}", file.name));
                self.take_back(key, &id, key, fx);
                fx.push(unsent(&title, why));
            }
        }
    }

    pub(crate) fn message_answered(
        &mut self,
        token: Token,
        key: &Key,
        id: &str,
        ran: &Result<ExecResult, RpcError>,
        fx: &mut Effects,
    ) {
        let now = self.now;
        let answered = self.token();
        let nobody = matches!(ran, Ok(ran) if ran.code == Some(7));
        let other = nobody.then(|| self.another_with(key)).flatten();
        let Some(outbox) = self.chats.outboxes.get_mut(key) else {
            return;
        };
        let first = match &outbox.doing {
            Some(Doing::Send {
                token: doing,
                first,
                ..
            }) if *doing == token => *first,
            _ => return,
        };
        outbox.doing = None;
        let Some(at) = outbox.at(id) else {
            return;
        };
        let failure = match feed::answer::<feed::Sent>(ran) {
            Ok(sent) if sent.state == "in" => {
                outbox.again.answered(&());
                let went = outbox.messages.remove(at);
                let files = went.draft.files.into_iter().map(|f| f.id);
                forgotten(files.collect(), fx);
                return;
            }
            Ok(_) => {
                outbox.again.answered(&());
                outbox.messages[at].held = true;
                outbox.messages[at].held_at = Some(answered);
                saved(fx);
                return;
            }
            Err(failure) => failure,
        };
        if let Some((place, feed)) = other {
            outbox.messages[at].from = Some(place);
            // It waits like any other try, as that one may be gone too.
            outbox.feed = Some(feed);
            saved(fx);
        }
        if first && feed::never_came(ran) {
            outbox.messages[at].tried = false;
            saved(fx);
        }
        if let Failure::Refused(refusal) = &failure {
            let log = format!("the chat's send: {}: {}", refusal.name, refusal.why);
            fx.push(Effect::Chat(Told::Log(log)));
            let why = match refusal.name.as_str() {
                "big" => Some(TOO_LONG),
                "bad" | "call" => Some("This Pi can't take it"),
                _ => None,
            };
            if let Some(why) = why {
                outbox.messages[at].tried = false;
                self.take_back(key, id, key, fx);
                fx.push(unsent(NOT_SENT, why));
                return;
            }
        }
        outbox.again.failed((), now);
    }

    /// The messages written for sessions that were in the same terminal as `key` before, or whose
    /// terminal closed.
    pub(super) fn left_behind(&self, key: &Key, address: &str) -> Vec<Outgoing> {
        let Some(place) = self.world.place_of(address) else {
            return Vec::new();
        };
        let others = self.chats.outboxes.iter().filter(|(k, _)| *k != key);
        others
            .filter(|(k, _)| k.core == key.core && self.terminal_with(k).is_none())
            .flat_map(|(k, outbox)| {
                outbox.messages.iter().filter_map(|m| {
                    let from = m.from.as_ref().filter(|_| !m.held)?;
                    let closed = closed(&self.world, from);
                    (closed || *from == place).then(|| {
                        m.outgoing(How::Elsewhere {
                            from: k.clone(),
                            closed,
                            tried: m.tried,
                        })
                    })
                })
            })
            .collect()
    }
}
