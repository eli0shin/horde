//! The Pi sessions read as chats, as this device keeps them.

use std::path::PathBuf;

use model::Place;
use model::chat::{Attached, Conversation, Copy, Key, Written};
use serde::{Deserialize, Serialize};

use crate::home::Home;
use crate::link::Upload;

const FOLDER: &str = "chats";
const INDEX: &str = "chats/index.json";
const WRITTEN: &str = "chats/written.json";
const FILES: &str = "chats/files";

const CHAT: &str = "chat:";

/// What a phone's pickers and its clipboard name instead of a terminal, for a session's message box.
pub fn target(key: &Key) -> String {
    let key = serde_json::to_string(key).expect("names always serialize");
    format!("{CHAT}{key}")
}

pub fn targeted(address: &str) -> Option<Key> {
    serde_json::from_str(address.strip_prefix(CHAT)?).ok()
}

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

    /// The last one read comes last.
    pub fn known(&self) -> Vec<Known> {
        let text = self.home.as_ref().and_then(|home| home.read(INDEX));
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn read(&self, key: &Key) -> Option<Conversation> {
        let text = self.home.as_ref()?.read(&conversation(key))?;
        serde_json::from_str(&text).ok()
    }

    /// Reads a conversation off this thread.
    pub fn recall(&self, key: Key, read: impl FnOnce(Key, Option<Conversation>) + Send + 'static) {
        let store = self.clone();
        let recall = move || {
            let saved = store.read(&key);
            read(key, saved);
        };
        let thread = std::thread::Builder::new().name("horde-chats".into());
        if let Err(error) = thread.spawn(recall) {
            eprintln!("horde: couldn't read a chat: {error}");
        }
    }

    pub fn save(&self, known: Known, saved: Conversation) {
        let Some(home) = &self.home else {
            return;
        };
        home.save_with(&conversation(&known.key), move || {
            serde_json::to_vec(&saved).expect("a conversation always serializes")
        });
        let mut all = self.known();
        match all.iter_mut().find(|k| k.key == known.key) {
            Some(old) if *old == known => return,
            Some(old) => *old = known,
            None => all.push(known),
        }
        self.list(&all);
    }

    /// Makes a session the last one read.
    pub fn read_last(&self, key: &Key) {
        let mut all = self.known();
        let at = all.iter().position(|k| k.key == *key);
        if let Some(at) = at.filter(|at| at + 1 < all.len()) {
            all[at..].rotate_left(1);
            self.list(&all);
        }
    }

    fn list(&self, all: &[Known]) {
        if let Some(home) = &self.home {
            let text = serde_json::to_string(all).expect("names always serialize");
            home.save_now(INDEX, text);
        }
    }

    /// What he wrote that isn't in yet.
    pub fn written(&self) -> Vec<Written> {
        let text = self.home.as_ref().and_then(|home| home.read(WRITTEN));
        let Some(text) = text else {
            return Vec::new();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            eprintln!("horde: can't read what was written: {error}");
            Vec::new()
        })
    }

    pub fn save_written(&self, written: Vec<Written>, now: bool) {
        let Some(home) = &self.home else {
            return;
        };
        let text = move || serde_json::to_string(&written).expect("words always serialize");
        match now {
            true => home.save_now(WRITTEN, text()),
            false => home.save_with(WRITTEN, move || text().into_bytes()),
        }
    }

    /// Where a file of a message is kept.
    fn file(file: &Attached) -> String {
        format!(
            "{FILES}/{}/{}",
            plain(&file.id),
            file.name.replace('/', "_")
        )
    }

    pub fn kept(&self, file: &Attached) -> Option<PathBuf> {
        let path = self.home.as_ref()?.state().join(Store::file(file));
        path.exists().then_some(path)
    }

    pub fn keep(&self, file: &Attached, upload: Upload) {
        if let Some(home) = &self.home {
            home.write_in_background(&Store::file(file), move |to| upload.copy_to(to));
        }
    }

    pub fn forget(&self, files: &[String]) {
        for id in files {
            if let Some(home) = &self.home {
                let _ = std::fs::remove_dir_all(home.state().join(FILES).join(plain(id)));
            }
        }
    }

    /// Removes the files that none of what he wrote has.
    pub fn sweep(&self, kept: &[String]) {
        let Some(home) = &self.home else {
            return;
        };
        let Ok(all) = std::fs::read_dir(home.state().join(FILES)) else {
            return;
        };
        for folder in all.flatten() {
            let kept = kept.iter().any(|id| *plain(id) == *folder.file_name());
            if !kept {
                let _ = std::fs::remove_dir_all(folder.path());
            }
        }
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
        store.save(one.clone(), saved.clone());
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
    fn a_target_names_its_session_and_no_terminal_is_one() {
        let key = known("s/1 é", "t1").key;
        assert_eq!(targeted(&target(&key)), Some(key));
        assert_eq!(targeted("devbox/t4"), None);
    }

    #[test]
    fn files_stay_until_no_message_has_them() {
        let (store, dir) = store("files");
        let files = ["a.txt", "b.txt", "c/d.txt"].map(Attached::new);
        for file in &files {
            let data = file.name.as_bytes().to_vec().into();
            let name = file.name.clone();
            store.keep(file, Upload::Bytes { name, data });
        }
        until("kept", || files.iter().all(|f| store.kept(f).is_some()));
        let read = |file: &Attached| std::fs::read(store.kept(file)?).ok();
        assert_eq!(read(&files[2]).unwrap(), b"c/d.txt");
        store.forget(std::slice::from_ref(&files[0].id));
        assert_eq!(
            files.each_ref().map(|f| read(f).is_some()),
            [false, true, true]
        );
        store.sweep(std::slice::from_ref(&files[2].id));
        assert_eq!(
            files.each_ref().map(|f| read(f).is_some()),
            [false, false, true]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_session_stays_in_the_order_they_were_read() {
        let (store, dir) = store("order");
        let saved = Conversation::default();
        for i in 0..120 {
            store.save(known(&format!("s{i}"), "t1"), saved.clone());
        }
        store.read_last(&known("s3", "t1").key);
        store.save(known("s5", "t2"), saved);
        store.read_last(&known("other", "t1").key);
        let all = store.known();
        assert_eq!(all.len(), 120);
        assert_eq!(all.last().unwrap().name, "s3");
        assert_eq!(all[4], known("s5", "t2"), "news of it isn't reading it");
        until("saved", || store.read(&known("s0", "t1").key).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
