use std::collections::BTreeMap;
use std::sync::Arc;

use herdr_proto::RpcError;
use herdr_proto::methods::{ExecResult, MachineExec};
use serde::Deserialize;

use crate::effect::{Effects, Request};
use crate::mode::{Mode, PopupState};
use crate::model::{Model, Pending};

/// Small enough that a big picture on a slow line doesn't hold up the terminals' output.
pub const PIECE: usize = 256 * 1024;

const TIMEOUT: f64 = 60.0;

/// The pictures a program asked this window to open, and the one that shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Pictures {
    opening: u64,
    machine: Option<String>,
    list: String,
    files: Vec<String>,
    at: usize,
    turns: u64,
    read: BTreeMap<String, Result<Arc<[u8]>, String>>,
    reading: Option<Reading>,
}

#[derive(Clone, Debug, PartialEq)]
struct Reading {
    path: String,
    bytes: Vec<u8>,
}

#[derive(Deserialize)]
struct List {
    pictures: Vec<String>,
    at: usize,
}

impl Pictures {
    fn new(opening: u64, machine: Option<String>, list: String) -> Pictures {
        Pictures {
            opening,
            machine,
            list,
            files: Vec::new(),
            at: 0,
            turns: 0,
            read: BTreeMap::new(),
            reading: None,
        }
    }

    /// The file that shows: the list itself until it has been read.
    pub fn shown(&self) -> &str {
        self.files.get(self.at).unwrap_or(&self.list)
    }

    /// Changes with each opening and each arrow that shows another picture.
    pub fn view(&self) -> (u64, u64) {
        (self.opening, self.turns)
    }

    /// `None` while the file that shows is still being read.
    pub fn picture(&self) -> Option<Result<&Arc<[u8]>, &str>> {
        let read = self.read.get(self.shown())?;
        Some(read.as_ref().map_err(String::as_str))
    }

    /// The pictures read so far, by file: the one that shows and its neighbours.
    pub fn loaded(&self) -> impl Iterator<Item = (&str, &Arc<[u8]>)> {
        self.read
            .iter()
            .filter_map(|(path, read)| Some((path.as_str(), read.as_ref().ok()?)))
    }

    fn step(&mut self, by: isize) {
        let last = self.files.len().saturating_sub(1);
        let at = self.at.saturating_add_signed(by).min(last);
        self.turns += u64::from(at != self.at);
        self.at = at;
        let shown = self.shown().to_owned();
        if self.read.get(&shown).is_some_and(Result::is_err) {
            self.read.remove(&shown);
        }
        let near = self.wanted();
        self.read.retain(|path, _| near.contains(path));
    }

    fn wanted(&self) -> Vec<String> {
        if self.files.is_empty() {
            return vec![self.list.clone()];
        }
        [
            Some(self.at),
            self.at.checked_add(1),
            self.at.checked_sub(1),
        ]
        .into_iter()
        .flatten()
        .filter_map(|at| self.files.get(at).cloned())
        .collect()
    }

    fn next(&mut self) -> Option<MachineExec> {
        if self.reading.is_some() {
            return None;
        }
        let path = self
            .wanted()
            .into_iter()
            .find(|path| !self.read.contains_key(path))?;
        self.reading = Some(Reading {
            path,
            bytes: Vec::new(),
        });
        self.piece()
    }

    fn piece(&self) -> Option<MachineExec> {
        let reading = self.reading.as_ref()?;
        Some(MachineExec {
            argv: vec![
                "dd".into(),
                format!("if={}", reading.path),
                format!("bs={PIECE}"),
                format!("skip={}", reading.bytes.len() / PIECE),
                "count=1".into(),
            ],
            on: self.machine.clone(),
            timeout: Some(TIMEOUT),
            ..Default::default()
        })
    }

    /// What to run next.
    fn answered(&mut self, result: &Result<ExecResult, RpcError>) -> Option<MachineExec> {
        let mut reading = self.reading.take()?;
        let done = match piece(result) {
            Ok(bytes) => {
                reading.bytes.extend_from_slice(&bytes);
                if bytes.len() == PIECE && self.wanted().contains(&reading.path) {
                    self.reading = Some(reading);
                    return self.piece();
                }
                Ok(reading.bytes)
            }
            Err(why) => Err(why),
        };
        if reading.path == self.list {
            match done.and_then(|bytes| read_list(&bytes)) {
                Ok(list) => {
                    self.at = list.at.min(list.pictures.len() - 1);
                    self.files = list.pictures;
                }
                Err(why) => {
                    self.read.insert(reading.path, Err(why));
                }
            }
        } else if self.wanted().contains(&reading.path) {
            self.read.insert(reading.path, done.map(Arc::from));
        }
        self.next()
    }
}

fn read_list(bytes: &[u8]) -> Result<List, String> {
    let list: List = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if list.pictures.is_empty() {
        return Err("the list of pictures is empty".into());
    }
    Ok(list)
}

fn piece(result: &Result<ExecResult, RpcError>) -> Result<Vec<u8>, String> {
    let ran = result.as_ref().map_err(|e| e.message.clone())?;
    if ran.timed_out {
        return Err("it took too long to read".into());
    }
    if ran.succeeded() {
        return Ok(ran.stdout_bytes());
    }
    let said = ran.stderr_text();
    let why = said.lines().next().unwrap_or_default();
    Err(match why.rsplit_once(": ") {
        Some((_, why)) => why.to_owned(),
        None => "it can't be read".into(),
    })
}

impl Model {
    pub fn pictures(&self) -> Option<&Pictures> {
        self.pictures.as_ref()
    }

    pub(crate) fn open_pictures(&mut self, machine: Option<String>, list: &str, fx: &mut Effects) {
        self.openings += 1;
        self.pictures = Some(Pictures::new(self.openings, machine, list.to_owned()));
        self.open_popup(PopupState::Picture, fx);
        self.read_pictures(fx);
    }

    pub(crate) fn step_pictures(&mut self, by: isize, fx: &mut Effects) {
        if let Some(pictures) = &mut self.pictures {
            pictures.step(by);
        }
        self.read_pictures(fx);
    }

    /// The old connection's answers no longer count.
    pub(crate) fn pictures_reconnected(&mut self, fx: &mut Effects) {
        if let Some(pictures) = &mut self.pictures {
            pictures.reading = None;
            pictures.read.retain(|_, read| read.is_ok());
        }
        self.read_pictures(fx);
    }

    fn read_pictures(&mut self, fx: &mut Effects) {
        let Some(pictures) = &mut self.pictures else {
            return;
        };
        let opening = pictures.opening;
        if let Some(exec) = pictures.next() {
            self.call(fx, Request::Exec(exec), Some(Pending::Picture(opening)));
        }
    }

    pub(crate) fn picture_read(
        &mut self,
        opening: u64,
        result: &Result<ExecResult, RpcError>,
        fx: &mut Effects,
    ) {
        let Some(pictures) = self.pictures.as_mut().filter(|p| p.opening == opening) else {
            return;
        };
        if let Some(exec) = pictures.answered(result) {
            self.call(fx, Request::Exec(exec), Some(Pending::Picture(opening)));
        }
    }

    pub(crate) fn close_pictures(&mut self) {
        if !matches!(self.mode, Mode::Popup(PopupState::Picture)) {
            self.pictures = None;
        }
    }
}
