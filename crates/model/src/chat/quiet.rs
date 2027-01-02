//! Catching up the sessions that aren't on screen.

use std::collections::BTreeMap;

use herdr_proto::methods::ExecResult;
use herdr_proto::{RpcError, StatusState, Terminal};
use herdr_shared::machine_of;

use super::feed::{self, Again, Call, Failure, Feed};
use super::{Ask, Chat, Key, Told};
use crate::effect::{Effect, Effects};
use crate::model::Model;

/// The turn a terminal's Pi finished last, and when.
type Turn = (u64, Option<u64>);

fn finished(terminal: &Terminal) -> Option<Turn> {
    let status = terminal.status.as_ref()?;
    let rests = matches!(
        status.state,
        StatusState::Idle | StatusState::Done | StatusState::Blocked | StatusState::Error
    );
    rests.then_some((terminal.turn, terminal.status_ms))
}

#[derive(Clone, Debug, PartialEq)]
struct Catching {
    address: String,
    key: Key,
    socket: String,
    turn: Turn,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Quiet {
    /// One at a time, as herdr-core runs few commands at once for everyone.
    doing: Option<Catching>,
    /// What each terminal's session was caught up to.
    caught: BTreeMap<String, Catching>,
    again: Again<String>,
}

impl Quiet {
    pub(super) fn has(&self, key: &Key) -> bool {
        self.doing.as_ref().is_some_and(|d| d.key == *key)
    }

    pub(super) fn stop(&mut self) {
        self.doing = None;
        self.again.now();
    }

    pub(super) fn prune(&mut self, live: impl Fn(&str) -> bool) {
        self.caught.retain(|address, _| live(address));
    }

    fn done(&mut self) {
        if let Some(done) = self.doing.take() {
            self.again.answered(&done.address);
            self.caught.insert(done.address.clone(), done);
        }
    }
}

impl Model {
    /// Asks for what another session said in a turn it finished, when it has been read here before.
    /// When to look again.
    pub(super) fn settle_quiet(
        &mut self,
        shown: &[(String, Key, Feed)],
        fx: &mut Effects,
    ) -> Option<f64> {
        loop {
            let Some(doing) = self.chats.quiet.doing.clone() else {
                let mut chats = shown.iter().filter_map(|(_, key, _)| self.chat(key));
                // The terminals come before the layout, which says what's on screen.
                if self.shown_tab().is_none() || chats.any(Chat::awaited) {
                    return None;
                }
                let Some(next) = self.next_quiet(shown) else {
                    return self.chats.quiet.again.next(self.now);
                };
                if !self.chats.reads.contains_key(&next.key) {
                    self.chats.reads.insert(next.key.clone(), Chat::default());
                    fx.push(Effect::Chat(Told::Recall(next.key.clone())));
                }
                self.chats.quiet.doing = Some(next);
                continue;
            };
            if shown.iter().any(|(_, key, _)| *key == doing.key) {
                // It asks for itself now.
                self.chats.quiet.doing = None;
                continue;
            }
            let feed = self.feed_of(&doing.address);
            let feed =
                feed.filter(|(key, feed)| (key, &feed.socket) == (&doing.key, &doing.socket));
            let Some((chat, (_, feed))) = self.chats.reads.get_mut(&doing.key).zip(feed) else {
                self.chats.quiet.doing = None;
                self.chats.drop_unread();
                continue;
            };
            chat.follow(&feed);
            if !chat.loaded || chat.flying.contains_key(&Ask::New) {
                return None;
            }
            let (have, live, status) = chat.conversation.says();
            if have.is_none() {
                self.chats.quiet.done();
                self.chats.drop_unread();
                continue;
            }
            let call = Call::New {
                have,
                live,
                status,
                most: None,
                wait: 0,
            };
            self.ask_chat(&doing.key, &doing.address, &feed, Ask::New, &call, fx);
            return None;
        }
    }

    /// The one that finished last of those that have something new.
    fn next_quiet(&self, shown: &[(String, Key, Feed)]) -> Option<Catching> {
        let quiet = &self.chats.quiet;
        let waits = self.world.live().filter_map(|t| {
            let turn = finished(t)?;
            let machine = self.world.machine(machine_of(&t.address))?;
            if !machine.reachable() || !quiet.again.due(&t.address, self.now) {
                return None;
            }
            let key = self.chat_shown(&t.address)?;
            let (_, feed) = self.feed_of(&t.address)?;
            let on_screen = shown.iter().any(|(_, k, _)| *k == key);
            let asked = self
                .chat(&key)
                .is_some_and(|c| c.flying.contains_key(&Ask::New));
            let next = Catching {
                address: t.address.clone(),
                key,
                socket: feed.socket,
                turn,
            };
            let caught = quiet.caught.get(&next.address) == Some(&next);
            (!caught && !on_screen && !asked).then_some(next)
        });
        waits.max_by_key(|c| c.turn.1)
    }

    pub(super) fn quiet_heard(&mut self, key: &Key, ran: &Result<ExecResult, RpcError>) {
        let now = self.now;
        let quiet = &mut self.chats.quiet;
        match feed::answer::<feed::New>(ran) {
            // A Pi that's gone says so until its label changes.
            Ok(_) | Err(Failure::NoFeed) => quiet.done(),
            Err(Failure::Refused(no)) if matches!(no.name.as_str(), "bad" | "call") => quiet.done(),
            Err(Failure::NoChat) => quiet.doing = None,
            Err(Failure::Lost | Failure::Refused(_)) => {
                if let Some(doing) = quiet.doing.take() {
                    quiet.again.failed(doing.address, now);
                }
            }
        }
        if let Some(chat) = self.chats.reads.get_mut(key) {
            // Opened, it asks at once.
            chat.again.answered(&Ask::New);
        }
        self.chats.drop_unread();
    }
}
