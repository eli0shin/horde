use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use model::Event;
use model::chat::{
    self, Attached, Chat, Conversation, Copy, Entry, Item, Key, Known as Kind, Outgoing, Picture,
    Told, Unlanded, conversation::Piece, outbox::Landed,
};
use model::{Mode, Token};
use rune::{ClipboardContent, Image, KeyEvent, TextEdit, Tx};
use rune_kit::markdown::Rendered;
use unicode_segmentation::UnicodeSegmentation;

use super::State;
use crate::chats::{Known, Store};
use crate::link::{PutFailed, Upload};
use crate::mobile::{Edit, Handle, Request};
use crate::view::chat::field_key;

/// The room a picture's small copy gets, in points, on a phone and on a desktop.
const TILE: (f32, f32) = (166.0, 140.0);
const DESK_TILE: (f32, f32) = (248.0, 155.0);
/// Pictures that scrolled away and stay decoded.
const IMAGES: usize = 60;

#[derive(Default)]
pub struct Chats {
    store: Store,
    /// Read while nothing is connected yet, the last one read first.
    known: Option<Vec<Known>>,
    /// The saved one he opened.
    chosen: Option<Key>,
    reading: Vec<Key>,
    rows: BTreeMap<Key, Range<usize>>,
    images: BTreeMap<(Key, Copy), Image>,
    wanted: BTreeMap<Key, Vec<Copy>>,
    /// The ones scrolled up from their newest message.
    pub(crate) up: BTreeSet<Key>,
    touch: Option<Touch>,
    /// The element each text on screen is drawn by, as far as it's been found.
    texts: BTreeMap<(String, usize), String>,
    boxes: Vec<(String, usize, [f32; 4])>,
    /// How long each Pi on screen had worked when it was last drawn.
    worked: Vec<u64>,
    /// What he opened and hasn't come yet, and the row it's in.
    opening: Option<(Key, String, String)>,
    /// The row that stays where it is through the next change.
    hold: Option<String>,
    /// What's in each session's message box.
    pub(super) drafts: BTreeMap<Key, TextEdit>,
    /// Whether what was written before this launch has been read.
    recalled: bool,
    /// The session whose message box had the keyboard last, until he left it.
    writing: Option<Key>,
    /// The files he added since the launch, by their IDs.
    added: BTreeMap<String, Upload>,
    thumbs: BTreeMap<String, Option<Image>>,
    /// The files on their way, by their sends.
    going: BTreeMap<u64, Going>,
    slow_at: Option<f64>,
    /// Changes with the theme and the fonts.
    pub(crate) looks: u64,
    sans: Option<Option<&'static str>>,
    /// Whether chats show, and go on while the window isn't in front.
    offered: (bool, bool),
    apart: Recalled,
}

/// What was read off this thread of sessions that aren't on screen.
type Recalled = Arc<Mutex<Vec<(Key, Option<Conversation>)>>>;

/// A file on its way to a terminal's machine.
struct Going {
    key: Key,
    token: Token,
    file: String,
    sent: u64,
    total: u64,
}

/// A message this long on its way is waiting.
const SLOW: f64 = 1.0;
/// How big a picture shows in the message box, in points.
pub const THUMB: (f32, f32) = (38.0, 24.0);

impl Chats {
    pub(super) fn new(store: Store) -> Chats {
        Chats {
            store,
            ..Chats::default()
        }
    }
}

/// One thing in the chat, from the oldest down.
#[derive(Clone, Debug, PartialEq)]
pub enum Row<'a> {
    /// Messages that haven't come, before the one named.
    Hole(&'a str),
    Item(&'a Arc<Item>),
    Live(&'a Piece),
    /// What Pi does now.
    Now,
    Outgoing(&'a Outgoing),
}

pub fn rows(chat: &Chat) -> usize {
    let conversation = chat.conversation();
    let live = conversation.live().map_or(0, |l| l.texts.len());
    conversation.entries().len() + live + 1 + chat.outgoing().len()
}

pub fn row(chat: &Chat, i: usize) -> Option<Row<'_>> {
    let entries = chat.conversation().entries();
    if let Some(entry) = entries.get(i) {
        return Some(match entry {
            Entry::Item(item) => Row::Item(item),
            Entry::Hole => {
                let next = entries.get(i + 1).and_then(Entry::item);
                Row::Hole(next.map_or("", |n| n.id.as_str()))
            }
        });
    }
    let i = i - entries.len();
    let live: &[Piece] = chat.conversation().live().map_or(&[], |l| &l.texts);
    if let Some(piece) = live.get(i) {
        return Some(Row::Live(piece));
    }
    let i = i - live.len();
    if i == 0 {
        return Some(Row::Now);
    }
    chat.outgoing().get(i - 1).map(Row::Outgoing)
}

pub fn row_key(row: &Row<'_>) -> String {
    match row {
        Row::Hole(next) => format!("chat-hole-{next}"),
        Row::Item(item) => format!("chat-{}", item.id),
        Row::Live(piece) => format!("chat-live-{}", piece.part),
        Row::Now => "chat-now".into(),
        Row::Outgoing(message) => format!("chat-sent-{}", message.id),
    }
}

/// A text that can be selected, by the row it's in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub text: String,
    /// The element's key, unless it's one of a Markdown's.
    pub key: Option<String>,
}

fn markdown(text: &str) -> Vec<Block> {
    let rendered = Rendered::new(text);
    rendered
        .texts()
        .map(|text| Block {
            text: text.to_owned(),
            key: None,
        })
        .collect()
}

/// What a row's tool call or message says on its first line, and how much of it is the name.
pub fn headline(row: &chat::Row) -> (String, usize) {
    let (name, sep) = match (row.kind.as_str(), row.title.as_str()) {
        (chat::Row::CALL, "bash") => ("$", " "),
        (chat::Row::CALL, title) => (title, " "),
        ("h", _) => ("", ""),
        (_, "") => ("", ""),
        (_, title) => (title, "\n"),
    };
    if row.text.is_empty() {
        return (name.to_owned(), name.len());
    }
    (format!("{name}{sep}{}", row.text), name.len())
}

pub fn whole<'a>(chat: &'a Chat, id: &str) -> Option<&'a chat::Full> {
    chat.whole(id).and_then(|w| w.full.as_ref())
}

/// A row of an opened group, with all of its text once that has come.
pub fn told_whole(chat: &Chat, row: &chat::Row) -> chat::Row {
    let mut row = row.clone();
    if let Some(full) = whole(chat, &row.id) {
        row.text.clone_from(&full.text);
        row.output = full.output.clone().or(row.output);
    }
    row
}

fn plain(key: String, text: String) -> Option<Block> {
    (!text.is_empty()).then_some(Block {
        text,
        key: Some(key),
    })
}

/// A row's texts, in the order they're drawn.
pub fn blocks(chat: &Chat, row: &Row<'_>) -> Vec<Block> {
    let item = match row {
        Row::Live(piece) => return markdown(&piece.text),
        Row::Outgoing(message) => return markdown(&message.text),
        Row::Item(item) => item,
        Row::Hole(_) | Row::Now => return Vec::new(),
    };
    let full = whole(chat, &item.id);
    match item.known() {
        Some(Kind::You { text, .. }) => markdown(full.map_or(text, |f| &f.text)),
        Some(Kind::Pi { text, .. }) => markdown(text),
        Some(Kind::Group(_)) => {
            let rows = chat.group(&item.id).map_or(&[][..], |g| &g.rows);
            rows.iter()
                .flat_map(|row| {
                    let row = told_whole(chat, row);
                    let output = row.output.clone().unwrap_or_default();
                    [
                        plain(format!("chat-x-{}", row.id), headline(&row).0),
                        plain(format!("chat-o-{}", row.id), output),
                    ]
                })
                .flatten()
                .collect()
        }
        Some(Kind::Compacted { .. }) => full
            .and_then(|f| plain(format!("chat-o-{}", item.id), f.text.clone()))
            .into_iter()
            .collect(),
        Some(Kind::Line { text, .. }) => {
            let output = full.map(|f| f.output.as_ref().unwrap_or(&f.text).clone());
            let line = plain(format!("chat-x-{}", item.id), text.clone());
            let rest = output.and_then(|o| plain(format!("chat-o-{}", item.id), o));
            line.into_iter().chain(rest).collect()
        }
        None => Vec::new(),
    }
}

pub fn block_key(row: &str, block: usize) -> String {
    format!("{row}-text-{block}")
}

/// A place between two letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub row: String,
    pub block: usize,
    pub byte: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    pub key: Key,
    pub start: Spot,
    pub end: Spot,
    grab: Option<(Handle, (f32, f32))>,
}

impl Touch {
    pub fn held(&self) -> Option<Handle> {
        self.grab.map(|(which, _)| which)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Word,
    End(Handle),
}

/// The word at a byte, or the one before it when that's a space.
fn word(text: &str, byte: usize) -> Range<usize> {
    let words = text.split_word_bound_indices();
    let words = words.filter(|(at, word)| *at == 0 || !word.trim().is_empty());
    words
        .take_while(|(at, _)| *at <= byte)
        .last()
        .map_or(0..0, |(at, word)| at..at + word.len())
}

pub fn next(text: &str, byte: usize) -> usize {
    let after = text[byte..].graphemes(true).next().map_or(0, str::len);
    byte + after
}

pub fn before(text: &str, byte: usize) -> usize {
    let last = text[..byte].graphemes(true).next_back();
    byte - last.map_or(0, str::len)
}

/// What a selection takes of each row's texts, from its first to its last.
pub struct Selected<'a> {
    chat: &'a Chat,
    touch: &'a Touch,
    first: usize,
    last: usize,
}

impl<'a> Selected<'a> {
    fn new(chat: &'a Chat, touch: &'a Touch) -> Option<Selected<'a>> {
        let place = |key: &str| {
            let mut all = (0..rows(chat)).rev();
            all.find(|&i| row(chat, i).is_some_and(|r| row_key(&r) == key))
        };
        Some(Selected {
            chat,
            touch,
            first: place(&touch.start.row)?,
            last: place(&touch.end.row)?,
        })
    }

    /// The bytes of each text of row `i`.
    pub fn of(&self, i: usize, texts: &[Block]) -> Vec<(usize, Range<usize>)> {
        if !(self.first..=self.last).contains(&i) {
            return Vec::new();
        }
        let (start, end) = (&self.touch.start, &self.touch.end);
        let from = |block: usize| match i == self.first {
            true if block < start.block => None,
            true if block == start.block => Some(start.byte),
            _ => Some(0),
        };
        let to = |block: usize, len: usize| match i == self.last {
            true if block > end.block => None,
            true if block == end.block => Some(end.byte),
            _ => Some(len),
        };
        texts
            .iter()
            .enumerate()
            .filter_map(|(n, block)| {
                let len = block.text.len();
                let (from, to) = (from(n)?.min(len), to(n, len)?.min(len));
                let whole = block.text.is_char_boundary(from) && block.text.is_char_boundary(to);
                (from < to && whole).then_some((n, from..to))
            })
            .collect()
    }

    pub fn starts_before(&self, i: usize) -> bool {
        self.first < i
    }

    pub fn ends_after(&self, i: usize) -> bool {
        self.last > i
    }

    fn text(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for i in self.first..=self.last {
            let Some(row) = row(self.chat, i) else {
                continue;
            };
            let texts = blocks(self.chat, &row);
            let taken = self.of(i, &texts);
            let all = taken.len() == texts.len()
                && taken.iter().all(|(n, r)| *r == (0..texts[*n].text.len()));
            // Drawn, his own line breaks are spaces.
            if let (true, Row::Item(item)) = (all, &row)
                && let Some(Kind::You { text, .. }) = item.known()
            {
                out.push(whole(self.chat, &item.id).map_or(text, |f| &f.text).clone());
                continue;
            }
            out.extend(taken.into_iter().map(|(n, r)| texts[n].text[r].to_owned()));
        }
        out.join("\n\n")
    }
}

/// How big a picture's small copy is drawn, in points.
fn tile(picture: &Picture, room: (f32, f32)) -> (f32, f32) {
    if picture.w == 0 || picture.h == 0 {
        return (room.0, (room.0 / 1.6).round());
    }
    let (w, h) = (picture.w as f32, picture.h as f32);
    let scale = (room.0 / w).min(room.1 / h).min(1.0);
    ((w * scale).max(24.0), (h * scale).max(24.0))
}

impl State {
    pub(super) fn offer_chats(&mut self) {
        let (on, unfocused) = (self.config.settings.chat_view, self.mobile.is_none());
        if (on, unfocused) != self.chats.offered {
            self.chats.offered = (on, unfocused);
            self.step(self.now, Event::Chat(chat::Event::On { on, unfocused }));
            self.redraw = true;
        }
    }

    /// Whether a terminal shows as its chat, and nowhere as itself.
    pub(super) fn behind_chat(&self, address: &str) -> bool {
        self.model.peeked() != Some(address) && self.model.chat_shown(address).is_some()
    }

    /// Detaches from the terminals that show as their chats.
    pub(super) fn leave_to_chats(&mut self) {
        if !self.model.chats() {
            return;
        }
        for (address, viewer) in &mut self.viewers {
            let peeked = self.model.peeked() == Some(address);
            let sending = viewer.typing.holds_any() || viewer.typing.is_mending();
            if !peeked && !sending && self.model.chat_shown(address).is_some() {
                viewer.let_go(self.link.as_mut());
            }
        }
    }

    /// The session a pane shows as its chat.
    pub fn chat_in(&self, pane: &str) -> Option<Key> {
        if pane == super::PEEK {
            return None;
        }
        self.model.chat_shown(self.model.world().address_of(pane)?)
    }

    /// Whether what's typed would go to a chat.
    pub fn chat_focused(&self) -> bool {
        let pane = self.keyboard_surface();
        pane.is_some_and(|pane| self.chat_in(&pane).is_some())
    }

    /// The saved session to show while nothing has connected yet.
    pub fn chat_away(&self) -> Option<&Known> {
        if !self.model.chats() || self.model.shown_tab().is_some() || self.model.listed() {
            return None;
        }
        let place = self.model.view().place.as_ref()?;
        let known = self.chats.known.as_ref()?;
        let mut here = known.iter().filter(|k| k.place() == *place);
        let chosen = here
            .clone()
            .find(|k| self.chats.chosen.as_ref() == Some(&k.key));
        let terminal = self.model.view().as_terminal.contains(place);
        chosen.or_else(|| here.next().filter(|_| !terminal))
    }

    /// The saved sessions, while nothing has connected yet.
    pub fn chats_away(&self) -> &[Known] {
        match &self.chats.known {
            Some(known)
                if self.model.chats() && !self.model.listed() && self.list.cards.is_empty() =>
            {
                known
            }
            _ => &[],
        }
    }

    pub fn read_chat_away(&mut self, known: &Known, tx: &mut Tx) {
        self.chats.chosen = Some(known.key.clone());
        let away = chat::Event::Away(known.key.clone(), known.place());
        self.step(tx.clock(), Event::Chat(away));
        self.open_chat_away();
        self.mobile_opened();
        self.redraw = true;
        self.apply_ui(tx);
    }

    fn open_chat_away(&mut self) {
        let Some(key) = self.chat_away().map(|k| k.key.clone()) else {
            return;
        };
        if self.model.chat(&key).is_none() {
            self.chat_told(Told::Open(key));
        }
    }

    pub(super) fn chat_told(&mut self, told: Told) {
        match told {
            Told::Open(key) => {
                self.chats.wanted.remove(&key);
                let saved = self.chats.store.read(&key);
                self.step(self.now, Event::Chat(chat::Event::Saved(key, saved)));
            }
            Told::Recall(key) if self.synchronous => {
                let saved = self.chats.store.read(&key);
                self.step(self.now, Event::Chat(chat::Event::Recalled(key, saved)));
            }
            Told::Recall(key) => {
                let (apart, waker) = (self.chats.apart.clone(), self.waker.clone());
                self.chats.store.recall(key, move |key, saved| {
                    let mut read = apart.lock().unwrap_or_else(PoisonError::into_inner);
                    read.push((key, saved));
                    drop(read);
                    if let Some(wake) = waker {
                        wake();
                    }
                });
            }
            Told::Save(key, conversation) => {
                let known = self.chat_known(&key);
                if let (false, Some(known)) = (self.behind, known) {
                    self.chats.store.save(known, conversation);
                }
            }
            Told::Picture(key, copy, bytes) => {
                self.chats.store.save_picture(&key, &copy, bytes.clone());
                self.hold_image(key, copy, bytes);
            }
            Told::Log(line) => eprintln!("horde: {line}"),
            Told::Written { now } => self.chats.store.save_written(self.model.written(), now),
            Told::Box(key) => self.fill_box(&key),
            Told::Upload {
                token,
                key,
                file,
                address,
            } => self.send_chat_file(token, key, &file, &address),
            Told::Forget(files) => {
                self.chats.store.forget(&files);
                for id in files {
                    self.chats.added.remove(&id);
                    self.chats.thumbs.remove(&id);
                }
            }
        }
        self.redraw = true;
    }

    fn chat_known(&self, key: &Key) -> Option<Known> {
        let world = self.model.world();
        let mut live = world.live();
        let terminal = live.find(|t| self.model.chat_offered(&t.address).as_ref() == Some(key))?;
        let card = self
            .list
            .cards
            .iter()
            .find(|c| c.address == terminal.address);
        let name = card.map(|c| c.title.clone());
        Some(Known {
            key: key.clone(),
            terminal: world.place_of(&terminal.address)?.terminal,
            name: name
                .or(terminal.name.clone())
                .unwrap_or_else(|| "Pi".into()),
        })
    }

    fn hold_image(&mut self, key: Key, copy: Copy, bytes: Arc<[u8]>) {
        let Some(cache) = &self.images else {
            return;
        };
        let image = cache.load(bytes);
        if self.synchronous {
            let _ = image.wait();
        }
        self.chats.images.insert((key, copy), image);
    }

    pub(crate) fn chat_tile(&self, picture: &Picture) -> (f32, f32) {
        let room = match self.mobile {
            Some(_) => TILE,
            None => DESK_TILE,
        };
        tile(picture, room)
    }

    pub(crate) fn chat_copy(&self, picture: &Picture) -> Copy {
        let (w, h) = self.chat_tile(picture);
        let px = |side: f32| {
            (side * self.zoom() * self.scale)
                .round()
                .clamp(16.0, 2000.0) as u32
        };
        Copy {
            id: picture.id.clone(),
            size: (px(w), px(h)),
        }
    }

    pub(crate) fn chat_image(&self, key: &Key, picture: &Picture) -> Option<&Image> {
        let image = self
            .chats
            .images
            .get(&(key.clone(), self.chat_copy(picture)))?;
        image.error().is_none().then_some(image)
    }

    /// Whether chats are all that's on screen.
    pub(crate) fn only_chats(&self) -> bool {
        let panes = self.shown_panes();
        match panes.is_empty() {
            true => self.chat_away().is_some(),
            false => panes.iter().all(|(pane, ..)| self.chat_in(pane).is_some()),
        }
    }

    fn chats_on_screen(&self) -> Vec<Key> {
        let shown = self.shown_panes().into_iter();
        let mut keys: Vec<Key> = shown.filter_map(|(pane, ..)| self.chat_in(&pane)).collect();
        keys.extend(self.chat_away().map(|k| k.key.clone()));
        keys
    }

    pub(super) fn show_chats(&mut self) {
        if !self.model.chats() {
            return;
        }
        self.recall_written();
        let recalled = {
            let mut read = (self.chats.apart.lock()).unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *read)
        };
        for (key, saved) in recalled {
            self.step(self.now, Event::Chat(chat::Event::Recalled(key, saved)));
        }
        if self.chats.known.is_none() && !self.model.listed() {
            let mut known = self.chats.store.known();
            known.reverse();
            self.chats.known = Some(known);
            self.redraw = true;
        }
        self.open_chat_away();
        if let Some((key, id, row)) = self.chats.opening.clone() {
            let chat = self.model.chat(&key);
            let waits = chat.is_some_and(|chat| {
                chat.group(&id).is_some_and(chat::Opened::loading)
                    || chat.whole(&id).is_some_and(|w| w.full.is_none() && !w.gone)
            });
            if !waits {
                self.chats.opening = None;
                self.chats.hold = Some(row);
            }
        }
        let hidden = self.mobile.as_ref().and_then(|m| m.selection.clone());
        if hidden.is_some_and(|pane| self.chat_in(&pane).is_some()) {
            self.mobile_clear_selection();
        }
        let shown = self.chats_on_screen();
        if shown != self.chats.reading && !self.behind {
            for key in shown.iter().filter(|k| !self.chats.reading.contains(k)) {
                self.chats.store.read_last(key);
            }
            self.chats.reading.clone_from(&shown);
            if self.mobile.is_none() {
                self.write_in_chat();
            }
        }
        let kept = self.chats.touch.as_ref().is_none_or(|t| {
            shown.contains(&t.key)
                && self
                    .model
                    .chat(&t.key)
                    .is_some_and(|chat| Selected::new(chat, t).is_some())
        });
        if !kept {
            self.chats.touch = None;
            self.redraw = true;
        }
        let worked: Vec<u64> = shown.iter().filter_map(|k| self.chat_works(k)).collect();
        if !worked.is_empty() {
            self.wake_at(self.now + 1.0);
        }
        if worked != self.chats.worked {
            self.chats.worked = worked;
            self.redraw = true;
        }
        self.wake_slow();
        for key in shown {
            self.show_chat_pictures(&key);
            self.show_box(&key);
        }
    }

    /// For how many seconds Pi has worked, while that's known.
    pub fn chat_works(&self, key: &Key) -> Option<u64> {
        if self.status != super::Status::Connected || !self.model.chat_reached(key) {
            return None;
        }
        self.model.chat(key)?.worked(super::wall_ms())
    }

    fn show_chat_pictures(&mut self, key: &Key) {
        let Some(chat) = self.model.chat(key) else {
            return;
        };
        let seen = self.chats.rows.get(key).cloned().unwrap_or_default();
        let on_screen: Vec<Copy> = seen
            .filter_map(|i| match row(chat, i) {
                Some(Row::Item(item)) => Some(item.pictures()),
                _ => None,
            })
            .flatten()
            .filter(|p| p.w > 0 && p.h > 0)
            .map(|p| self.chat_copy(p))
            .collect();
        let held = &self.chats.images;
        let mut wanted = Vec::new();
        let mut read = Vec::new();
        for copy in &on_screen {
            if held.contains_key(&(key.clone(), copy.clone())) {
                continue;
            }
            match self.chats.store.picture(key, copy) {
                Some(bytes) => read.push((copy.clone(), bytes)),
                None => wanted.push(copy.clone()),
            }
        }
        for (copy, bytes) in read {
            self.hold_image(key.clone(), copy, bytes.into());
            self.redraw = true;
        }
        if self.chats.images.len() > IMAGES {
            self.chats
                .images
                .retain(|(k, copy), _| k == key && on_screen.contains(copy));
        }
        if self.chats.wanted.get(key) != Some(&wanted) {
            self.chats.wanted.insert(key.clone(), wanted.clone());
            self.step(
                self.now,
                Event::Chat(chat::Event::Pictures(key.clone(), wanted)),
            );
        }
    }

    pub(super) fn chats_taken_from(&mut self, shown: &mut State) {
        self.model.take_chats(&mut shown.model);
        let looks = self.chats.looks.max(shown.chats.looks) + 1;
        let offered = self.chats.offered;
        self.chats = std::mem::take(&mut shown.chats);
        self.chats.looks = looks;
        self.chats.offered = offered;
        self.chats.wanted.clear();
        self.chats.going.clear();
    }

    pub fn chat_seen(&mut self, key: &Key, rows: Range<usize>) -> bool {
        self.chats.rows.insert(key.clone(), rows);
        self.show_chat_pictures(key);
        self.redraw = false;
        true
    }

    pub fn chat_scrolled(&mut self, key: &Key, at_bottom: bool) -> bool {
        match at_bottom {
            true => self.chats.up.remove(key),
            false => self.chats.up.insert(key.clone()),
        }
    }

    pub fn chat_to_newest(&mut self, key: &Key, tx: &mut Tx) {
        let pane = self.chat_pane(key);
        tx.scroll_to_bottom_instant(self.chat_scroll(pane.as_deref(), key));
    }

    /// What Pi asks in its terminal and nowhere else: a question of its own is in the questions.
    pub fn chat_asks(&self, address: &str) -> Option<&str> {
        let asked = self.model.chat_blocked(address)?;
        let listed = self.model.questions().listed();
        (!listed.iter().any(|q| q.address == address)).then_some(asked)
    }

    /// The panes on screen that show a session as its chat.
    fn panes_with(&self, key: &Key) -> impl Iterator<Item = String> {
        let panes = self.model.pane_rects().into_iter().map(|(pane, _)| pane);
        panes.filter(|pane| self.chat_in(pane).as_ref() == Some(key))
    }

    /// The pane a session is used in, when it's on screen.
    fn chat_pane(&self, key: &Key) -> Option<String> {
        let focused = self.model.focused_pane();
        let mut panes = self.panes_with(key);
        let first = panes.next();
        let other = panes.find(|p| focused.as_ref() == Some(p));
        other.or(first)
    }

    /// Whether the message box is in this pane: a session has one, also when it's open in two.
    pub fn chat_box_in(&self, pane: Option<&str>, key: &Key) -> bool {
        let used = self.chat_pane(key);
        pane.is_none() || used.is_none() || used.as_deref() == pane
    }

    /// The key of a pane's messages, its own when the session is open in two.
    pub fn chat_scroll(&self, pane: Option<&str>, key: &Key) -> String {
        let first = self.panes_with(key).next();
        let scroll = crate::view::chat::scroll_key(key);
        match pane.filter(|pane| first.is_some_and(|first| first != *pane)) {
            Some(pane) => format!("{scroll}@{}", pane.replace('/', ":")),
            None => scroll,
        }
    }

    fn go_to_chat(&mut self, pane: Option<&str>, tx: &mut Tx) {
        let focused = self.model.focused_pane();
        if let Some(pane) = pane.filter(|p| focused.as_deref() != Some(p)) {
            self.act(model::Action::FocusPane(pane.to_owned()), tx);
        }
    }

    pub fn chat_pressed(&mut self, pane: Option<&str>, tx: &mut Tx) {
        if self.mobile.is_none() {
            self.chat_use(pane, tx);
            return;
        }
        self.chats.writing = None;
        if self.chat_tap() {
            return;
        }
        self.go_to_chat(pane, tx);
    }

    /// Goes to a chat's pane, with the keyboard in its message box.
    fn chat_use(&mut self, pane: Option<&str>, tx: &mut Tx) {
        self.go_to_chat(pane, tx);
        self.write_in_chat();
        self.apply_ui(tx);
    }

    /// Text in a chat was selected with the mouse.
    pub fn chat_dragged(
        &mut self,
        pane: Option<&str>,
        key: &Key,
        change: &rune::SelectionChange,
        tx: &mut Tx,
    ) {
        let here = self.chat_writing_to().as_ref() == Some(key)
            && self.model.focused_pane().as_deref() == pane;
        let elsewhere = change.started() && !here;
        if elsewhere {
            self.chat_use(pane, tx);
        }
        if !self.copy_selected(change, tx) && !elsewhere {
            tx.live_only();
        }
    }

    pub fn chat_menu(&mut self, pane: Option<&str>, tx: &mut Tx) {
        if let Some(pane) = pane {
            self.act(model::Action::TerminalMenu(pane.to_owned()), tx);
        }
    }

    pub fn chat_does(&mut self, event: chat::Event, tx: &mut Tx) {
        if self.chat_tap() {
            return;
        }
        self.step(tx.clock(), Event::Chat(event));
        self.pump(tx.clock());
        self.redraw = true;
        self.apply_ui(tx);
    }

    /// Opens or closes something in a row, which stays where it is.
    pub fn chat_opens(&mut self, row: &str, event: chat::Event, tx: &mut Tx) {
        let (key, id) = match &event {
            chat::Event::Group(key, id) | chat::Event::Full(key, id) => (key, id),
            _ => return self.chat_does(event, tx),
        };
        if self.chats.touch.is_none() {
            self.chats.opening = Some((key.clone(), id.clone(), row.to_owned()));
            tx.keep_on_screen(row);
        }
        self.chat_does(event, tx);
    }

    pub(super) fn hold_chat(&mut self, tx: &mut Tx) {
        if let Some(row) = self.chats.hold.take() {
            tx.keep_on_screen(row);
        }
    }

    /// Shows a terminal as its chat or as itself.
    pub fn show_chat(&mut self, terminal: &str, chat: bool, tx: &mut Tx) {
        self.chats.touch = None;
        self.chats.writing = None;
        let terminal = terminal.to_owned();
        self.chat_does(chat::Event::Show { terminal, chat }, tx);
        let pane = self.model.focused_pane().map(model::Focus::Pane);
        self.ui.focus = pane;
        self.apply_ui(tx);
    }

    pub fn chat_link(&mut self, source: Option<&str>, url: &str, tx: &mut Tx) {
        if self.chat_tap() {
            return;
        }
        match source {
            Some(source) => self.open_markdown_link(source, url, tx),
            None if model::links::device_opens(url) => {
                self.ui.open.push(url.to_owned());
                self.apply_ui(tx);
            }
            None => {}
        }
    }

    pub(crate) fn chat_touch(&self, key: &Key) -> Option<&Touch> {
        self.chats.touch.as_ref().filter(|t| t.key == *key)
    }

    pub(crate) fn chat_selecting(&self) -> bool {
        self.chats.touch.is_some()
    }

    pub(crate) fn chat_selected(&self, key: &Key) -> Option<Selected<'_>> {
        Selected::new(self.model.chat(key)?, self.chat_touch(key)?)
    }

    pub(crate) fn chat_rows_seen(&self, key: &Key) -> Range<usize> {
        self.chats.rows.get(key).cloned().unwrap_or_default()
    }

    /// Whether a selection was there to put away.
    pub fn chat_tap(&mut self) -> bool {
        let selected = self.chats.touch.take().is_some();
        self.redraw |= selected;
        selected
    }

    pub fn chat_long_press(&mut self, key: &Key, p: rune::PointerEvent, tx: &mut Tx) {
        if self.mobile.as_ref().is_some_and(|mobile| mobile.finger) {
            tx.clear_text_selection();
            self.chat_hit(key, (p.window_x, p.window_y), Hit::Word, tx);
        }
    }

    pub fn chat_handle_drag(
        &mut self,
        key: &Key,
        which: Handle,
        tip: (f32, f32),
        d: &rune::Drag,
        tx: &mut Tx,
    ) {
        let Some(touch) = self.chats.touch.as_mut().filter(|t| t.key == *key) else {
            return;
        };
        let from = match d.phase {
            rune::Phase::Down => {
                touch.grab = Some((which, tip));
                tip
            }
            rune::Phase::Move => match touch.grab {
                Some((_, from)) => from,
                None => return,
            },
            rune::Phase::Up => {
                touch.grab = None;
                self.redraw = true;
                return;
            }
        };
        let at = (from.0 + d.dx, from.1 + d.dy);
        self.chat_hit(key, at, Hit::End(which), tx);
    }

    /// Finds the letter nearest a point of the window, for what's `hit`.
    fn chat_hit(&mut self, key: &Key, at: (f32, f32), hit: Hit, tx: &mut Tx) {
        let Some(chat) = self.model.chat(key) else {
            return;
        };
        let seen = self.chat_rows_seen(key);
        self.chats.boxes.clear();
        let mut last = None;
        for row in seen.filter_map(|i| row(chat, i)) {
            let name = row_key(&row);
            for block in 0..blocks(chat, &row).len() {
                let text = (name.clone(), block);
                last = Some(text.clone());
                tx.read_layout(block_key(&name, block), move |s: &mut State, rect, _| {
                    let (row, block) = text;
                    s.chats.boxes.extend(rect.map(|rect| (row, block, rect)));
                });
            }
        }
        let Some((row, _)) = last else {
            return;
        };
        let key = key.clone();
        tx.read_layout(row, move |s: &mut State, _, tx| {
            s.chat_near(key, at, hit, tx)
        });
    }

    fn chat_near(&mut self, key: Key, (x, y): (f32, f32), hit: Hit, tx: &mut Tx) {
        let away = |[left, top, w, h]: [f32; 4]| {
            let dy = (top - y).max(y - (top + h)).max(0.0);
            let dx = (left - x).max(x - (left + w)).max(0.0);
            dy * 1000.0 + dx
        };
        let boxes = std::mem::take(&mut self.chats.boxes);
        let near = boxes
            .into_iter()
            .filter(|(_, _, [_, _, w, h])| *w > 0.0 && *h > 0.0)
            .min_by(|a, b| away(a.2).total_cmp(&away(b.2)));
        let Some((row, block, [left, top, w, h])) = near else {
            return;
        };
        let within = (
            x.clamp(left + 0.5, (left + w - 0.5).max(left + 0.5)),
            y.clamp(top + 1.0, (top + h - 1.0).max(top + 1.0)),
        );
        let text = (row.clone(), block);
        if let Some(path) = self.chats.texts.get(&text).cloned() {
            self.chat_offset(key, text, path, within, hit, tx);
            return;
        }
        tx.element_at_in(row, within.0, within.1, move |s: &mut State, picked, tx| {
            let Some(path) = picked.map(|p| p.path().to_owned()) else {
                return;
            };
            s.chat_offset(key, text, path, within, hit, tx);
        });
    }

    fn chat_offset(
        &mut self,
        key: Key,
        text: (String, usize),
        path: String,
        (x, y): (f32, f32),
        hit: Hit,
        tx: &mut Tx,
    ) {
        tx.text_offset_at(path.clone(), x, y, move |s: &mut State, byte, _| {
            let Some(byte) = byte else {
                s.chats.texts.remove(&text);
                return;
            };
            s.chats.texts.insert(text.clone(), path);
            s.chat_letter(&key, text, byte, hit);
        });
    }

    fn chat_letter(&mut self, key: &Key, (name, block): (String, usize), byte: usize, hit: Hit) {
        let Some(chat) = self.model.chat(key) else {
            return;
        };
        let found = (0..rows(chat)).filter_map(|i| row(chat, i));
        let Some(texts) = found
            .filter(|r| row_key(r) == name)
            .map(|r| blocks(chat, &r))
            .next()
        else {
            return;
        };
        let Some(text) = texts.get(block).map(|b| b.text.as_str()) else {
            return;
        };
        let byte = text.floor_char_boundary(byte);
        let spot = |byte: usize| Spot {
            row: name.clone(),
            block,
            byte,
        };
        let touch = match hit {
            Hit::Word => {
                let word = word(text, byte);
                Touch {
                    key: key.clone(),
                    start: spot(word.start),
                    end: spot(word.end),
                    grab: None,
                }
            }
            Hit::End(which) => {
                let Some(touch) = self.chat_touch(key).filter(|t| t.grab.is_some()) else {
                    return;
                };
                let mut moved = touch.clone();
                match which {
                    Handle::Start => moved.start = spot(byte),
                    Handle::End => moved.end = spot(byte),
                }
                if !self.chat_goes_on(chat, &moved) {
                    // An end stops a letter short of the other.
                    let fixed = match which {
                        Handle::Start => touch.end.clone(),
                        Handle::End => touch.start.clone(),
                    };
                    let Some(text) = self.chat_text(chat, &fixed) else {
                        return;
                    };
                    match which {
                        Handle::Start => {
                            moved.start = Spot {
                                byte: before(&text, fixed.byte),
                                ..fixed
                            }
                        }
                        Handle::End => {
                            moved.end = Spot {
                                byte: next(&text, fixed.byte),
                                ..fixed
                            }
                        }
                    }
                }
                moved
            }
        };
        self.chats.touch = Some(touch);
        self.redraw = true;
    }

    fn chat_goes_on(&self, chat: &Chat, touch: &Touch) -> bool {
        let Some(selected) = Selected::new(chat, touch) else {
            return false;
        };
        let (start, end) = (&touch.start, &touch.end);
        (selected.first, start.block, start.byte) < (selected.last, end.block, end.byte)
    }

    fn chat_text(&self, chat: &Chat, spot: &Spot) -> Option<String> {
        let mut all = (0..rows(chat)).filter_map(|i| row(chat, i));
        let row = all.find(|r| row_key(r) == spot.row)?;
        Some(blocks(chat, &row).get(spot.block)?.text.clone())
    }

    pub fn chat_edit(&mut self, key: &Key, edit: Edit, tx: &mut Tx) {
        match edit {
            Edit::Copy => {
                let text = self.chat_selected(key).map(|selected| selected.text());
                self.ui.copy = text.filter(|t| !t.is_empty());
                self.chats.touch = None;
            }
            Edit::SelectAll => {
                let Some(chat) = self.model.chat(key) else {
                    return;
                };
                let all = self.chat_selected(key).and_then(|selected| {
                    let last = blocks(chat, &row(chat, selected.last)?);
                    Some((last.len().checked_sub(1)?, last.last()?.text.len()))
                });
                if let (Some((block, byte)), Some(touch)) = (all, self.chats.touch.as_mut()) {
                    (touch.start.block, touch.start.byte) = (0, 0);
                    (touch.end.block, touch.end.byte) = (block, byte);
                }
            }
            Edit::Paste | Edit::More => {}
        }
        self.redraw = true;
        self.apply_ui(tx);
    }

    fn recall_written(&mut self) {
        // Until it's the one on screen, another State has what he writes.
        if self.chats.recalled || self.behind {
            return;
        }
        self.chats.recalled = true;
        let written = self.chats.store.written();
        if !written.is_empty() {
            self.step(self.now, Event::Chat(chat::Event::Written(written)));
            self.redraw = true;
        }
        self.chats.store.sweep(&self.model.written_files());
    }

    /// Saves what he wrote before this one goes.
    pub(super) fn keep_written(&mut self) {
        if self.chats.recalled && !self.behind {
            self.chats.store.save_written(self.model.written(), true);
        }
    }

    /// The session whose message box gets what's typed.
    pub fn chat_writing_to(&self) -> Option<Key> {
        let covered =
            matches!(self.model.mode(), Mode::Popup(_)) || self.model.pictures().is_some();
        if covered || self.model.peeked().is_some() {
            return None;
        }
        match self.model.focused_pane() {
            Some(pane) => self.chat_in(&pane),
            None => self.chat_away().map(|k| k.key.clone()),
        }
    }

    /// Puts the keyboard in the message box. Whether there's one.
    pub(super) fn write_in_chat(&mut self) -> bool {
        let key = self.chat_writing_to();
        self.ui.focus_key = key.as_ref().map(field_key).or(self.ui.focus_key.take());
        key.is_some()
    }

    /// Takes the keyboard out of the message box, for a later tap elsewhere not to bring it back.
    pub(super) fn leave_the_box(&mut self) {
        self.chats.writing = None;
        match self.model.focused_pane() {
            Some(pane) => self.ui.focus = Some(model::Focus::Pane(pane)),
            None => self.ui.focus_key = Some("chat-away".into()),
        }
    }

    /// What was open over the chat closed: the keyboard goes back to the box it came from.
    pub(super) fn back_to_the_box(&mut self) {
        let Some(model::Focus::Pane(pane)) = &self.ui.focus else {
            return;
        };
        let shown = self.chat_in(pane);
        match self
            .chats
            .writing
            .take_if(|key| shown.as_ref() != Some(key))
        {
            None if self.chats.writing.is_some() => {
                self.ui.focus = None;
                self.ui.focus_key = self.chats.writing.as_ref().map(field_key);
            }
            _ => {}
        }
    }

    pub fn chat_box_focus(&mut self, pane: Option<&str>, key: &Key, gained: bool, tx: &mut Tx) {
        if !gained {
            return;
        }
        self.go_to_chat(pane, tx);
        self.chats.writing = Some(key.clone());
    }

    pub fn chat_edit_box(&mut self, key: &Key) -> &mut TextEdit {
        self.chats.drafts.entry(key.clone()).or_default()
    }

    pub(crate) fn chat_box(&self, key: &Key) -> Option<&TextEdit> {
        self.chats.drafts.get(key)
    }

    fn show_box(&mut self, key: &Key) {
        let draft = self.model.draft(key);
        if !self.chats.drafts.contains_key(key) {
            let edit = TextEdit::new(draft.text.clone());
            self.chats.drafts.insert(key.clone(), edit);
            self.redraw = true;
        }
        for file in &draft.files {
            if !self.chats.thumbs.contains_key(&file.id) {
                let thumb = self.thumb(file);
                self.chats.thumbs.insert(file.id.clone(), thumb);
                self.redraw = true;
            }
        }
    }

    fn thumb(&self, file: &Attached) -> Option<Image> {
        const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
        let extension = file.name.rsplit_once('.')?.1.to_ascii_lowercase();
        let cache = self.images.as_ref();
        let cache = cache.filter(|_| PICTURES.contains(&extension.as_str()))?;
        let bytes: Arc<[u8]> = match self.chats.added.get(&file.id) {
            Some(Upload::Bytes { data, .. }) => data.clone(),
            Some(Upload::File(path)) => std::fs::read(path).ok()?.into(),
            _ => {
                let here = self.landed_here(file);
                let path = here.or_else(|| self.chats.store.kept(file))?;
                std::fs::read(path).ok()?.into()
            }
        };
        let image = cache.load_scaled(bytes, 2.0 * THUMB.0, self.zoom() * self.scale);
        if self.synchronous {
            let _ = image.wait();
        }
        Some(image)
    }

    pub(crate) fn chat_thumb(&self, file: &str) -> Option<&Image> {
        let image = self.chats.thumbs.get(file)?.as_ref()?;
        image.error().is_none().then_some(image)
    }

    fn fill_box(&mut self, key: &Key) {
        let text = self.model.draft(key).text;
        self.chat_edit_box(key).replace_text(text);
    }

    pub fn chat_wrote(&mut self, key: &Key) {
        let text = self.chat_edit_box(key).text.clone();
        self.step(self.now, Event::Chat(chat::Event::Draft(key.clone(), text)));
        self.redraw = true;
    }

    pub(super) fn chat_pasted(&mut self, key: &Key, text: &str) {
        self.chat_edit_box(key).paste(text);
        self.chat_wrote(key);
    }

    /// Pastes as a terminal does, with files and pictures going with the message.
    pub(super) fn chat_paste(&mut self, key: &Key, content: &ClipboardContent) {
        if !content.files().is_empty() {
            self.chat_add_files(key, content.files());
        } else if !content.text().is_empty() {
            self.chat_pasted(key, content.text());
        } else if let Some(image) = content.image() {
            self.chat_attach(key, vec![super::pasted_image(image)]);
        }
    }

    pub fn chat_dropped(&mut self, pane: Option<&str>, key: &Key, paths: &[PathBuf], tx: &mut Tx) {
        self.chat_add_files(key, paths);
        self.chat_use(pane, tx);
    }

    /// Opens the phone's pickers, or the desktop's file dialog, for files to go with the message.
    pub fn chat_share(&mut self, key: &Key, tx: &mut Tx) {
        if self.mobile.is_some() {
            self.mobile_request(Request::Share(crate::chats::target(key)));
            return;
        }
        let options = rune::FileDialogOptions {
            title: "Attach".into(),
            ..Default::default()
        };
        let pane = self.chat_pane(key);
        let key = key.clone();
        tx.open_files(options, move |s: &mut State, picked, tx| {
            match picked {
                Ok(paths) => s.chat_add_files(&key, &paths.unwrap_or_default()),
                Err(error) => s.toast(model::Toast::new(
                    model::Level::Error,
                    "Can't pick a file",
                    error.to_string(),
                )),
            }
            s.chat_use(pane.as_deref(), tx);
        });
    }

    fn chat_add_files(&mut self, key: &Key, paths: &[PathBuf]) {
        let world = self.model.world();
        let beside = world
            .live()
            .filter(|t| self.on_this_device(&t.address))
            .find(|t| self.model.chat_offered(&t.address).as_ref() == Some(key))
            .and_then(|t| world.place_of(&t.address));
        let Some(beside) = beside else {
            let uploads = paths.iter().cloned().map(Upload::File);
            self.chat_attach(key, uploads.collect());
            return;
        };
        // Pi is on this machine too, so it reads them where they are.
        let files = paths.iter().map(|path| {
            let name = Upload::File(path.clone()).name();
            Attached {
                landed: Some(Landed {
                    path: path.to_string_lossy().into_owned(),
                    beside: beside.clone(),
                }),
                ..Attached::new(name.unwrap_or_else(|| "a file".into()))
            }
        });
        let attach = chat::Event::Attach(key.clone(), files.collect());
        self.step(self.now, Event::Chat(attach));
        self.redraw = true;
    }

    /// Where a file is that Pi read from this machine.
    fn landed_here(&self, file: &Attached) -> Option<PathBuf> {
        let landed = file.landed.as_ref().filter(|_| self.mobile.is_none())?;
        let here = self.model.world().core_of(None) == Some(&*landed.beside.core);
        let path = PathBuf::from(&landed.path);
        (here && path.exists()).then_some(path)
    }

    pub(crate) fn chat_attach(&mut self, key: &Key, uploads: Vec<Upload>) {
        let mut files = Vec::new();
        for upload in uploads {
            let file = Attached::new(upload.name().unwrap_or_else(|| "a file".into()));
            self.chats.store.keep(&file, upload.clone());
            self.chats.added.insert(file.id.clone(), upload);
            files.push(file);
        }
        let attach = chat::Event::Attach(key.clone(), files);
        self.step(self.now, Event::Chat(attach));
        self.redraw = true;
    }

    pub fn chat_send(&mut self, key: &Key, tx: &mut Tx) {
        if self.chat_edit_box(key).finish_composition() {
            self.chat_wrote(key);
        }
        if self.model.draft(key).is_empty() {
            return;
        }
        self.chat_does(chat::Event::Send(key.clone()), tx);
        self.chat_to_newest(key, tx);
    }

    pub fn chat_stop(&mut self, key: &Key, tx: &mut Tx) {
        self.chat_does(chat::Event::Stop(key.clone()), tx);
    }

    /// Puts a message that hasn't gone back in the box.
    pub fn chat_take_back(&mut self, key: &Key, id: &str, to: &Key, tx: &mut Tx) {
        if self.chat_tap() {
            return;
        }
        let going = self.chats.going.iter();
        let stopped: Vec<u64> = going
            .filter(|(_, going)| going.key == *key)
            .map(|(send, _)| *send)
            .collect();
        for send in stopped {
            self.link.stop_put(send);
            self.chats.going.remove(&send);
        }
        let back = chat::Event::TakeBack {
            key: key.clone(),
            id: id.to_owned(),
            to: to.clone(),
        };
        self.chat_does(back, tx);
    }

    /// Whether Return sends the message, as a hardware keyboard's does, or starts a new line in it.
    fn return_sends(&self, ev: &KeyEvent) -> bool {
        let hardware = self.mobile.as_ref().is_none_or(|m| m.hardware_keyboard);
        hardware && !ev.mods.shift && !ev.mods.alt
    }

    /// A key no shortcut took, with the keyboard in a chat or its message box.
    pub(super) fn chat_key(&mut self, ev: &KeyEvent, focused: Option<&str>, tx: &mut Tx) -> bool {
        use rune::Key as Typed;
        let Some(key) = self.chat_writing_to() else {
            return false;
        };
        let pane = self.model.focused_pane();
        let field = field_key(&key);
        let in_box = focused == Some(&*field);
        if !in_box && focused.is_some_and(|f| !f.starts_with("pane-") && f != "chat-away") {
            return false;
        }
        if self.chat_box(&key).is_some_and(TextEdit::is_composing) {
            return false;
        }
        match &ev.key {
            Typed::Escape => {
                if !self.chat_tap() && self.chat_works(&key).is_some() {
                    self.chat_stop(&key, tx);
                }
                true
            }
            Typed::Tab => true,
            _ if self.mobile.is_none()
                && matches!(
                    self.terminal_key(ev, tx),
                    Some(model::TerminalAction::Paste | model::TerminalAction::PasteImage)
                ) =>
            {
                tx.read_clipboard(move |s: &mut State, content, tx| {
                    s.chat_paste(&key, content);
                    s.chat_use(pane.as_deref(), tx);
                });
                true
            }
            Typed::Command('v') if self.mobile.is_some() => {
                self.mobile_paste(Some(&field));
                true
            }
            _ if !in_box => {
                tx.focus(field, false);
                tx.send_key(ev.clone());
                true
            }
            Typed::Enter => {
                if self.return_sends(ev) {
                    self.chat_send(&key, tx);
                } else {
                    self.chat_edit_box(&key).insert("\n");
                    self.chat_wrote(&key);
                }
                true
            }
            _ => false,
        }
    }

    /// A message on its way for longer than that says it waits.
    fn wake_slow(&mut self) {
        let chats = self.chats_on_screen();
        let sent = chats.iter().filter_map(|key| self.model.chat(key));
        let since = sent.flat_map(Chat::outgoing).filter_map(|m| match m.how {
            chat::How::Sending(since) => Some(since + SLOW),
            _ => None,
        });
        if let Some(due) = since.filter(|due| *due > self.now).reduce(f64::min) {
            self.wake_at(due);
            self.chats.slow_at = Some(due);
        } else if self.chats.slow_at.take().is_some_and(|due| due <= self.now) {
            self.redraw = true;
        }
    }

    pub(crate) fn chat_slow(&self, since: f64) -> bool {
        self.now >= since + SLOW
    }

    fn send_chat_file(&mut self, token: Token, key: Key, file: &Attached, address: &str) {
        let here = self.landed_here(file);
        if let Some(path) = here.as_ref().filter(|_| self.on_this_device(address)) {
            let landed = Ok(path.to_string_lossy().into_owned());
            let landed = chat::Event::Uploaded(key, token, landed);
            self.step(self.now, Event::Chat(landed));
            return;
        }
        let added = self.chats.added.get(&file.id).cloned();
        let kept = || here.or_else(|| self.chats.store.kept(file));
        let Some(upload) = added.or_else(|| kept().map(Upload::File)) else {
            let gone = Unlanded::Refused("It's no longer on this device".into());
            let landed = chat::Event::Uploaded(key, token, Err(gone));
            self.step(self.now, Event::Chat(landed));
            return;
        };
        let send = self.next_send();
        let going = Going {
            key,
            token,
            file: file.id.clone(),
            sent: 0,
            total: 0,
        };
        self.chats.going.insert(send, going);
        self.link.put(send, address, vec![upload]);
    }

    pub(super) fn chat_file_sending(&mut self, send: u64, sent: u64, total: u64) -> bool {
        let Some(going) = self.chats.going.get_mut(&send) else {
            return false;
        };
        (going.sent, going.total) = (sent, total);
        self.redraw = true;
        true
    }

    pub(super) fn chat_file_sent(
        &mut self,
        send: u64,
        paths: &[String],
        failed: &[PutFailed],
    ) -> bool {
        let Some(going) = self.chats.going.remove(&send) else {
            return false;
        };
        let landed = match (paths.first(), failed.first()) {
            (Some(path), _) => Ok(path.clone()),
            (None, Some(failed)) if !failed.lost => {
                Err(Unlanded::Refused(super::send::capitalized(&failed.why)))
            }
            (None, _) => Err(Unlanded::Lost),
        };
        let landed = chat::Event::Uploaded(going.key, going.token, landed);
        self.step(self.now, Event::Chat(landed));
        self.redraw = true;
        true
    }

    pub(super) fn end_chat_files(&mut self) {
        self.chats.going.clear();
    }

    /// How far a file on its way is.
    pub(crate) fn chat_progress(&self, file: &str) -> Option<String> {
        let mut going = self.chats.going.values();
        let going = going.find(|g| g.file == file && g.total > 0)?;
        Some(super::send::progress(going.sent, going.total))
    }

    /// The font the phone's own apps are read in.
    pub(super) fn load_chat_font(&mut self, tx: &mut Tx) {
        if self.chats.sans.is_some() || !self.model.chats() {
            return;
        }
        let file = crate::config::fonts::files::system_sans();
        let family = file.and_then(|bytes| tx.add_font(bytes).into_iter().next());
        self.chats.sans = Some(family.map(|f| &*f.leak()));
        self.chats.looks += 1;
        self.redraw = true;
    }

    pub fn chat_font(&self, size: f32, weight: f32) -> rune::TextStyle {
        let style = rune::TextStyle::new(size, weight);
        match self.chats.sans.flatten() {
            Some(family) => style.family(rune::Family::Named(family)),
            None => style,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_space_takes_the_word_before_it() {
        let text = "the widget now shows";
        let at = |byte| &text[word(text, byte)];
        assert_eq!(at(0), "the");
        assert_eq!(at(5), "widget");
        assert_eq!(at(14), "now");
        assert_eq!(at(text.len()), "shows");
        assert_eq!(word("", 0), 0..0);
    }

    #[test]
    fn a_long_press_takes_the_word_and_an_end_moves_by_letters() {
        assert_eq!(word("npm test, ok", 5), 4..8);
        assert_eq!(word("npm test", 8), 4..8, "past the end");
        assert_eq!(word("", 0), 0..0);
        assert_eq!(next("a🌊b", 1), 5);
        assert_eq!(before("a🌊b", 5), 1);
        assert_eq!(before("a", 0), 0);
    }

    #[test]
    fn a_picture_fits_its_tile_and_is_never_bigger_than_it_is() {
        let picture = |w, h| Picture {
            id: "a".into(),
            w,
            h,
        };
        assert_eq!(tile(&picture(1600, 1000), TILE), (166.0, 103.75));
        assert_eq!(tile(&picture(1000, 2000), TILE), (70.0, 140.0));
        assert_eq!(tile(&picture(40, 30), TILE), (40.0, 30.0));
        assert_eq!(tile(&picture(0, 0), TILE), (166.0, 104.0));
        assert_eq!(tile(&picture(1600, 1000), DESK_TILE), (248.0, 155.0));
        assert_eq!(tile(&picture(0, 0), DESK_TILE), (248.0, 155.0));
    }

    #[test]
    fn a_rows_first_line_is_its_tool_and_what_it_was_given() {
        let row = |kind: &str, title: &str, text: &str| chat::Row {
            kind: kind.into(),
            title: title.into(),
            text: text.into(),
            ..chat::Row::default()
        };
        assert_eq!(
            headline(&row("t", "bash", "npm test")),
            ("$ npm test".into(), 1)
        );
        assert_eq!(headline(&row("t", "read", "a.ts")), ("read a.ts".into(), 4));
        assert_eq!(headline(&row("t", "read", "")), ("read".into(), 4));
        assert_eq!(headline(&row("h", "", "Hm")), ("Hm".into(), 0));
        assert_eq!(
            headline(&row("m", "PR Watch", "CI")),
            ("PR Watch\nCI".into(), 8)
        );
        assert_eq!(headline(&row("f", "", "aborted")), ("aborted".into(), 0));
    }
}
