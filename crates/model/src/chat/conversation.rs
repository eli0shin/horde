use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::feed::{New, Old};

/// UTF-16 code units, which the feed counts text in.
pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(rename = "d")]
    pub id: String,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Kind {
    Known(Known),
    Unknown(Map<String, Value>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum Known {
    #[serde(rename = "u")]
    You {
        #[serde(rename = "x", default)]
        text: String,
        #[serde(rename = "xa", default, skip_serializing_if = "Option::is_none")]
        whole: Option<u64>,
        #[serde(rename = "n", default, skip_serializing_if = "Option::is_none")]
        sent: Option<String>,
        #[serde(rename = "sk", default, skip_serializing_if = "Option::is_none")]
        skill: Option<String>,
        #[serde(rename = "p", default, skip_serializing_if = "Vec::is_empty")]
        pictures: Vec<Picture>,
    },
    #[serde(rename = "a")]
    Pi {
        #[serde(rename = "x", default)]
        text: String,
        /// How many units of it came as live text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<usize>,
    },
    #[serde(rename = "g")]
    Group(Group),
    #[serde(rename = "z")]
    Compacted {
        #[serde(rename = "tk", default, skip_serializing_if = "Option::is_none")]
        tokens: Option<u64>,
    },
    #[serde(rename = "n")]
    Line {
        #[serde(rename = "x", default)]
        text: String,
        #[serde(rename = "o", default, skip_serializing_if = "zero")]
        more: u8,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    #[serde(rename = "c", skip_serializing_if = "none")]
    pub commands: u32,
    #[serde(rename = "r", skip_serializing_if = "none")]
    pub reads: u32,
    #[serde(rename = "e", skip_serializing_if = "none")]
    pub edits: u32,
    #[serde(rename = "m", skip_serializing_if = "none")]
    pub messages: u32,
    #[serde(rename = "p", skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<Picture>,
}

fn zero(n: &u8) -> bool {
    *n == 0
}

fn none(n: &u32) -> bool {
    *n == 0
}

impl Group {
    /// Whether it went back to before something it did.
    pub fn lost_some_of(&self, had: &Group) -> bool {
        self.commands < had.commands
            || self.reads < had.reads
            || self.edits < had.edits
            || self.messages < had.messages
    }

    /// As Pi's own layout words it.
    pub fn summary(&self) -> String {
        let counts = [
            (self.commands, "command"),
            (self.reads, "read"),
            (self.edits, "edit"),
            (self.messages, "message"),
        ];
        let words: Vec<String> = counts
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, word)| format!("{n} {word}{}", if *n == 1 { "" } else { "s" }))
            .collect();
        words.join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    #[serde(rename = "d")]
    pub id: String,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
}

impl Item {
    pub fn known(&self) -> Option<&Known> {
        match &self.kind {
            Kind::Known(known) => Some(known),
            Kind::Unknown(_) => None,
        }
    }

    pub fn pictures(&self) -> &[Picture] {
        match self.known() {
            Some(Known::You { pictures, .. } | Known::Group(Group { pictures, .. })) => pictures,
            _ => &[],
        }
    }

    /// The part of Pi's message it is, which only live text needs to know.
    fn part(&self) -> Option<u32> {
        self.id.rsplit_once('.')?.1.parse().ok()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Live {
    #[serde(rename = "m")]
    pub message: String,
    #[serde(rename = "p", default)]
    pub texts: Vec<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Piece {
    #[serde(rename = "b")]
    pub part: u32,
    #[serde(rename = "o")]
    pub start: usize,
    #[serde(rename = "n")]
    pub end: usize,
    #[serde(rename = "x")]
    pub text: String,
}

impl Live {
    fn held(&self) -> Option<String> {
        let last = self.texts.last()?;
        Some(format!("{}.{}.{}", self.message, last.part, last.end))
    }

    fn whole(&self) -> bool {
        self.texts
            .iter()
            .all(|t| t.start == 0 && units(&t.text) == t.end)
    }

    /// `None` when `more` doesn't go on from it.
    fn grown(&self, more: &Live) -> Option<Live> {
        let mut live = self.clone();
        for piece in &more.texts {
            match live.texts.iter_mut().find(|t| t.part == piece.part) {
                Some(text) if text.end == piece.start => {
                    text.text.push_str(&piece.text);
                    text.end = piece.end;
                }
                Some(_) => return None,
                None => live.texts.push(piece.clone()),
            }
        }
        live.whole().then_some(live)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Status {
    #[serde(rename = "v")]
    pub version: String,
    /// The machine's clock.
    #[serde(default)]
    pub now: f64,
    #[serde(rename = "w", default)]
    pub working: Option<f64>,
    #[serde(rename = "q", default)]
    pub waiting: Vec<Queued>,
    #[serde(rename = "e", default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Queued {
    #[serde(rename = "n")]
    pub id: String,
    #[serde(rename = "x", default)]
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Item(Arc<Item>),
    /// Messages that haven't been fetched.
    Hole,
}

impl Entry {
    pub fn item(&self) -> Option<&Arc<Item>> {
        match self {
            Entry::Item(item) => Some(item),
            Entry::Hole => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Written {
    hole: u8,
}

impl Serialize for Entry {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Entry::Hole => Written { hole: 1 }.serialize(to),
            Entry::Item(item) => item.serialize(to),
        }
    }
}

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Read {
            Hole(Written),
            Item(Item),
        }
        Ok(match Read::deserialize(from)? {
            Read::Hole(written) if written.hole == 1 => Entry::Hole,
            Read::Hole(_) => return Err(serde::de::Error::custom("neither a message nor a hole")),
            Read::Item(item) => Entry::Item(Arc::new(item)),
        })
    }
}

/// A session's messages as this device has them. What's saved is the entries and `have`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    #[serde(rename = "items")]
    entries: Vec<Entry>,
    #[serde(rename = "h")]
    have: Option<String>,
    #[serde(skip)]
    live: Option<Live>,
    #[serde(skip)]
    status: Option<Status>,
}

/// What applying an answer did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    Nothing,
    /// Only what isn't saved.
    Shown,
    Saved,
}

impl Conversation {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn have(&self) -> Option<&str> {
        self.have.as_deref()
    }

    /// Whether it has come from the feed at least once.
    pub fn started(&self) -> bool {
        self.have.is_some()
    }

    pub fn live(&self) -> Option<&Live> {
        self.live.as_ref()
    }

    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    pub fn item(&self, id: &str) -> Option<&Arc<Item>> {
        let mut items = self.entries.iter().rev().filter_map(Entry::item);
        items.find(|i| i.id == id)
    }

    /// Whether the message a Horde sent with this ID is in it.
    pub fn has_sent(&self, id: &str) -> bool {
        let mut items = self.entries.iter().rev().filter_map(Entry::item);
        items.any(|i| matches!(i.known(), Some(Known::You { sent: Some(sent), .. }) if sent == id))
    }

    /// What the next `new` says: `h`, `l` and `t`.
    pub fn says(&self) -> (Option<String>, Option<String>, Option<String>) {
        let have = self.have.clone();
        let live = self.live.as_ref().and_then(Live::held);
        (
            have.clone(),
            live.filter(|_| have.is_some()),
            self.status.as_ref().map(|s| s.version.clone()),
        )
    }

    /// The feed went away, so what it said of Pi no longer counts.
    pub fn no_feed(&mut self) -> bool {
        self.status.take().is_some()
    }

    pub fn apply(&mut self, new: New) -> Applied {
        let mut applied = Applied::Nothing;
        if let (Some(items), Some(have)) = (new.items, new.have) {
            let Some(items) = self.completed(items) else {
                self.live = None;
                return Applied::Shown;
            };
            let kept = new.after.as_deref().and_then(|after| self.place(after));
            self.entries.truncate(kept.map_or(0, |at| at + 1));
            let lost = new.after.is_some() && kept.is_none();
            if new.more > 0 || lost {
                self.entries.push(Entry::Hole);
            }
            let items = items.into_iter().map(|item| Entry::Item(Arc::new(item)));
            self.entries.extend(items);
            self.have = Some(have);
            applied = Applied::Saved;
        }
        if let Some(live) = new.live {
            self.live = match (live, &self.live) {
                (None, _) => None,
                (Some(more), Some(live)) if live.message == more.message => live.grown(&more),
                (Some(live), _) => Some(live).filter(Live::whole),
            };
            applied = match applied {
                Applied::Saved => Applied::Saved,
                _ => Applied::Shown,
            };
        }
        if let Some(status) = new.status {
            self.status = Some(status);
            applied = match applied {
                Applied::Saved => Applied::Saved,
                _ => Applied::Shown,
            };
        }
        applied
    }

    /// Items with the start of their text from what came live, or `None` when it isn't there.
    fn completed(&self, items: Vec<Item>) -> Option<Vec<Item>> {
        let whole = |mut item: Item| {
            let part = item.part();
            let Kind::Known(Known::Pi { text, from }) = &mut item.kind else {
                return Some(item);
            };
            let Some(from) = from.take().filter(|from| *from > 0) else {
                return Some(item);
            };
            let mut texts = self.live.iter().flat_map(|live| &live.texts);
            let live = texts.find(|t| Some(t.part) == part && t.end == from)?;
            text.insert_str(0, &live.text);
            Some(item)
        };
        items.into_iter().map(whole).collect()
    }

    fn place(&self, id: &str) -> Option<usize> {
        let is = |e: &Entry| e.item().is_some_and(|i| i.id == id);
        self.entries.iter().rposition(is)
    }

    /// The newest hole, by the items after and before it.
    pub fn hole(&self) -> Option<(&str, Option<&str>)> {
        let at = self.entries.iter().rposition(|e| *e == Entry::Hole)?;
        let after = self.entries.get(at + 1)?.item()?;
        let before = at.checked_sub(1).and_then(|at| self.entries[at].item());
        Some((&after.id, before.map(|i| i.id.as_str())))
    }

    /// `false` when the hole it was for is gone.
    pub fn fill(&mut self, before: &str, after: Option<&str>, old: Old) -> bool {
        let Some(end) = self.place(before) else {
            return false;
        };
        let hole = end
            .checked_sub(1)
            .filter(|&at| self.entries[at] == Entry::Hole);
        let Some(hole) = hole else {
            return false;
        };
        let holds = hole
            .checked_sub(1)
            .and_then(|at| self.entries[at].item())
            .map(|i| i.id.as_str());
        if holds != after {
            return false;
        }
        let more = (old.more > 0 && !old.items.is_empty()).then_some(Entry::Hole);
        let items = old.items.into_iter().map(|i| Entry::Item(Arc::new(i)));
        self.entries
            .splice(hole..=hole, more.into_iter().chain(items));
        true
    }
}
