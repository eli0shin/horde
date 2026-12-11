use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use model::{ELI_KEYS, KEY_FILE, Keymap};

pub const KEY_ERRORS: &str = "keys.error";

pub const EVERY: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub enum Loaded {
    Keys(Keymap),
    Bad(String),
}

#[derive(Debug)]
pub struct Start {
    pub keymap: Keymap,
    pub problem: Option<String>,
    pub text: Option<String>,
}

pub fn load(dir: &Path) -> Start {
    let text = std::fs::read_to_string(dir.join(KEY_FILE)).ok();
    let (keymap, problem) = match text.as_deref().map(Keymap::from_key_file) {
        Some(Ok(keys)) => (keys, None),
        Some(Err(e)) => (Keymap::eli(), Some(e.to_string())),
        None => (Keymap::eli(), None),
    };
    Start {
        keymap,
        problem,
        text,
    }
}

pub struct Watcher {
    news: Receiver<Loaded>,
    _alive: Sender<()>,
}

impl Watcher {
    pub fn start(
        dir: PathBuf,
        state: PathBuf,
        known: Option<String>,
        every: Duration,
        wake: rune::Waker,
    ) -> Watcher {
        let (news_tx, news) = mpsc::channel();
        let (alive, gone) = mpsc::channel();
        std::thread::Builder::new()
            .name("horde-keys".into())
            .spawn(move || watch(&dir, &state, known, every, &gone, &news_tx, &wake))
            .expect("spawning the key file thread");
        Watcher {
            news,
            _alive: alive,
        }
    }

    pub fn next(&self) -> Option<Loaded> {
        self.news.try_recv().ok()
    }
}

fn watch(
    dir: &Path,
    state: &Path,
    known: Option<String>,
    every: Duration,
    gone: &Receiver<()>,
    news: &Sender<Loaded>,
    wake: &rune::Waker,
) {
    let path = dir.join(KEY_FILE);
    let read = || std::fs::read_to_string(&path).ok();
    let mut last = known;
    if last.is_none() && read().is_none() {
        write_defaults(&path);
        last = Some(ELI_KEYS.to_owned());
    }
    errors(state, last.as_deref());
    while let Err(RecvTimeoutError::Timeout) = gone.recv_timeout(every) {
        let mut text = read();
        if text == last {
            continue;
        }
        while let Some(t) = &text
            && Keymap::from_json(t).is_err()
        {
            std::thread::sleep(every);
            let again = read();
            if again == text {
                break;
            }
            text = again;
        }
        last = text;
        let loaded = match last.as_deref().map(Keymap::from_key_file) {
            None => Loaded::Keys(Keymap::eli()),
            Some(Ok(keys)) => Loaded::Keys(keys),
            Some(Err(e)) => Loaded::Bad(e.to_string()),
        };
        errors(state, last.as_deref());
        if news.send(loaded).is_err() {
            return;
        }
        wake();
    }
}

fn errors(dir: &Path, text: Option<&str>) {
    let path = dir.join(KEY_ERRORS);
    match text.map(Keymap::from_json) {
        Some(Err(e)) => {
            let written =
                std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, format!("{e}\n")));
            if let Err(error) = written {
                eprintln!("horde: couldn't write {}: {error}", path.display());
            }
        }
        _ => {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn write_defaults(path: &Path) {
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            let mut tmp = path.as_os_str().to_owned();
            tmp.push(".tmp");
            std::fs::write(&tmp, ELI_KEYS)?;
            std::fs::rename(&tmp, path)
        });
    if let Err(error) = written {
        eprintln!("horde: couldn't write {}: {error}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::{Action, Chord};
    use std::sync::Arc;
    use std::time::Instant;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("herdr-frontend-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn seq(text: &str) -> Vec<Chord> {
        Chord::parse_sequence(text).unwrap()
    }

    fn next(w: &Watcher) -> Loaded {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(news) = w.next() {
                return news;
            }
            assert!(Instant::now() < deadline, "no news from the key file");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn save(path: &Path, text: &str) {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text).unwrap();
        std::fs::rename(&tmp, path).unwrap();
    }

    fn wait_for(path: &Path) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !path.exists() {
            assert!(
                Instant::now() < deadline,
                "{} never written",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_missing_file_is_elis_keys_and_is_written_for_editing() {
        let dir = scratch("missing");
        let start = load(&dir);
        assert_eq!(start.keymap, Keymap::eli());
        assert_eq!(start.problem, None);
        let w = Watcher::start(
            dir.clone(),
            dir.clone(),
            start.text,
            Duration::from_millis(10),
            Arc::new(|| {}),
        );
        wait_for(&dir.join(KEY_FILE));
        assert_eq!(
            std::fs::read_to_string(dir.join(KEY_FILE)).unwrap(),
            ELI_KEYS
        );
        std::thread::sleep(Duration::from_millis(50));
        assert!(w.next().is_none(), "the keys were Eli's already");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edits_apply_live_and_a_bad_file_keeps_the_keys_and_says_why() {
        let dir = scratch("live");
        let file = dir.join(KEY_FILE);
        std::fs::write(&file, r#"{"global": {"cmd-k": "tab.new"}}"#).unwrap();
        let start = load(&dir);
        assert_eq!(start.problem, None);
        assert_eq!(
            start.keymap.lookup(false, &seq("cmd-k")),
            model::Lookup::Action(&Action::TabNew)
        );
        let state = dir.join("state");
        let w = Watcher::start(
            dir.clone(),
            state.clone(),
            start.text,
            Duration::from_millis(10),
            Arc::new(|| {}),
        );

        save(
            &file,
            r#"{"global": {"cmd-j": "tab.new", "cmd-k": "tab.close"}}"#,
        );
        let Loaded::Keys(keys) = next(&w) else {
            panic!("the new keys")
        };
        assert_eq!(
            keys.lookup(false, &seq("cmd-k")),
            model::Lookup::Action(&Action::TabClose)
        );

        save(&file, r#"{"global": {"cmd-j": "tab.nope"}}"#);
        let Loaded::Bad(why) = next(&w) else {
            panic!("the file's problem")
        };
        assert_eq!(why, r#"global "cmd-j": unknown action "tab.nope""#);
        wait_for(&state.join(KEY_ERRORS));
        assert_eq!(
            std::fs::read_to_string(state.join(KEY_ERRORS)).unwrap(),
            format!("{why}\n")
        );
        assert!(!dir.join(KEY_ERRORS).exists());

        save(&file, r#"{"global": {"cmd-j": "tab.new"}}"#);
        assert!(matches!(next(&w), Loaded::Keys(_)));
        assert!(!state.join(KEY_ERRORS).exists(), "the problem is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_is_read_over_the_defaults_and_never_written() {
        let dir = scratch("over");
        let file = dir.join(KEY_FILE);
        let mine = r#"{"global": {"ctrl-g s": "tab.new"}}"#;
        std::fs::write(&file, mine).unwrap();
        let start = load(&dir);
        let run = |k: &Keymap, keys: &str| match k.lookup(true, &seq(keys)) {
            model::Lookup::Action(action) => Some(action.clone()),
            _ => None,
        };
        assert_eq!(run(&start.keymap, "ctrl-g s"), Some(Action::TabNew));
        assert_eq!(
            run(&start.keymap, "ctrl-g a"),
            Some(Action::Open(model::Popup::Questions))
        );
        let w = Watcher::start(
            dir.clone(),
            dir.clone(),
            start.text,
            Duration::from_millis(10),
            Arc::new(|| {}),
        );
        std::thread::sleep(Duration::from_millis(50));
        assert!(w.next().is_none(), "nothing changed");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no other file");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
