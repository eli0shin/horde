//! The Pi sessions read as chats, as this device keeps them.

use std::collections::BTreeMap;

use model::Place;
use model::chat::{Conversation, Copy, Key};
use serde::{Deserialize, Serialize};

use crate::home::Home;

const FOLDER: &str = "chats";
const INDEX: &str = "chats/index.json";
const KEPT: usize = 50;

/// A session with a saved conversation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    #[serde(flatten)]
    pub key: Key,
    pub terminal: String,
    pub name: String,
}

impl Known {
    pub fn place(&self) -> Place {
        Place {
            core: self.key.core.clone(),
            terminal: self.terminal.clone(),
        }
    }
}

#[derive(Clone, Default)]
pub struct Store {
    home: Option<Home>,
}

fn plain(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' => out.push(byte.into()),
            _ => out.push_str(&format!("_{byte:02x}")),
        }
    }
    out
}

fn folder(key: &Key) -> String {
    format!("{FOLDER}/{}.{}", plain(&key.core), plain(&key.session))
}

fn conversation(key: &Key) -> String {
    format!("{}/conversation.json", folder(key))
}

fn picture(key: &Key, copy: &Copy) -> String {
    let (w, h) = copy.size;
    format!("{}/{}.{w}x{h}", folder(key), plain(&copy.id))
}

impl Store {
    pub fn new(home: Option<Home>) -> Store {
        Store { home }
    }

    /// The last one used comes last.
    pub fn known(&self) -> Vec<Known> {
        let text = self.home.as_ref().and_then(|home| home.read(INDEX));
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn read(&self, key: &Key) -> Option<Conversation> {
        let text = self.home.as_ref()?.read(&conversation(key))?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, known: Known, saved: &Conversation) {
        let Some(home) = &self.home else {
            return;
        };
        let saved = saved.clone();
        home.save_with(&conversation(&known.key), move || {
            serde_json::to_vec(&saved).expect("a conversation always serializes")
        });
        let mut all = self.known();
        if all.last() == Some(&known) {
            return;
        }
        all.retain(|k| k.key != known.key);
        all.push(known);
        let over = all.len().saturating_sub(KEPT);
        for old in all.drain(..over) {
            home.remove(&folder(&old.key));
        }
        let text = serde_json::to_string(&all).expect("names always serialize");
        home.save_now(INDEX, text);
    }

    pub fn picture(&self, key: &Key, copy: &Copy) -> Option<Vec<u8>> {
        self.home.as_ref()?.read_bytes(&picture(key, copy))
    }

    pub fn save_picture(&self, key: &Key, copy: &Copy, bytes: std::sync::Arc<[u8]>) {
        if let Some(home) = &self.home {
            home.save_with(&picture(key, copy), move || bytes.to_vec());
        }
    }
}

/// The newest session of each terminal, the last one used first.
pub fn by_terminal(known: Vec<Known>) -> Vec<Known> {
    let mut seen = BTreeMap::new();
    for (i, k) in known.into_iter().rev().enumerate() {
        seen.entry(k.place()).or_insert((i, k));
    }
    let mut list: Vec<(usize, Known)> = seen.into_values().collect();
    list.sort_by_key(|(i, _)| *i);
    list.into_iter().map(|(_, k)| k).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(session: &str, terminal: &str) -> Known {
        Known {
            key: Key {
                core: "c/1".into(),
                session: session.into(),
            },
            terminal: terminal.into(),
            name: session.into(),
        }
    }

    fn store(name: &str) -> (Store, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("horde-chats-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (Store::new(Some(Home::at(&dir))), dir)
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        for _ in 0..500 {
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("never {what}");
    }

    #[test]
    fn a_conversation_and_its_pictures_come_back_as_they_were_saved() {
        let (store, dir) = store("back");
        let saved: Conversation =
            serde_json::from_str(r#"{"items":[{"hole":1},{"d":"1.0","k":"a","x":"Hé"}],"h":"1"}"#)
                .unwrap();
        let one = known("s 1", "t1");
        store.save(one.clone(), &saved);
        let copy = Copy {
            id: "1.0".into(),
            size: (498, 312),
        };
        store.save_picture(&one.key, &copy, b"JPEG".as_slice().into());
        until("saved", || store.picture(&one.key, &copy).is_some());
        assert_eq!(store.read(&one.key), Some(saved));
        assert_eq!(store.picture(&one.key, &copy).unwrap(), b"JPEG");
        assert_eq!(store.known(), [one]);
        assert_eq!(store.read(&known("other", "t1").key), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_the_last_ones_used_are_kept() {
        let (store, dir) = store("kept");
        let saved = Conversation::default();
        for i in 0..=KEPT {
            store.save(known(&format!("s{i}"), "t1"), &saved);
        }
        let all = store.known();
        assert_eq!(all.len(), KEPT);
        assert_eq!(all[0].name, "s1");
        until("removed", || store.read(&known("s0", "t1").key).is_none());
        until("saved", || store.read(&all.last().unwrap().key).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn each_terminal_has_its_newest_session() {
        let all = vec![known("a", "t1"), known("b", "t2"), known("c", "t1")];
        let names: Vec<String> = by_terminal(all).into_iter().map(|k| k.name).collect();
        assert_eq!(names, ["c", "b"]);
    }
}
