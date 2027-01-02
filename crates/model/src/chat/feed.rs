use std::collections::BTreeMap;
use std::io::Read;

use herdr_proto::methods::{ExecResult, MachineExec};
use herdr_proto::{ErrorKind, RpcError, Terminal};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use super::conversation::{Item, Live, Status};

pub const LABEL: &str = "dotfiles.pi_chat";
pub const VERSION: u32 = 1;

/// How long the feed holds a `new` while nothing is missing.
pub const WAIT: u32 = 25;
const TIMEOUT: f64 = 30.0;
const MOST: u64 = 32 * 1024 * 1024;

/// Where a Pi session's messages are served, from its terminal's label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feed {
    pub versions: Vec<u32>,
    pub session: String,
    pub socket: String,
}

impl Feed {
    pub fn parse(label: &str) -> Option<Feed> {
        let mut words = label.splitn(3, ' ');
        let versions = words
            .next()?
            .split(',')
            .map(|v| v.parse().ok())
            .collect::<Option<Vec<u32>>>()?;
        let session = words.next().filter(|s| !s.is_empty())?;
        let socket = words.next().filter(|s| s.starts_with('/'))?;
        Some(Feed {
            versions,
            session: session.to_owned(),
            socket: socket.to_owned(),
        })
    }

    pub fn of(terminal: &Terminal) -> Option<Feed> {
        Feed::parse(terminal.label(LABEL)?).filter(Feed::speaks)
    }

    pub fn speaks(&self) -> bool {
        self.versions.contains(&VERSION)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    New {
        have: Option<String>,
        live: Option<String>,
        status: Option<String>,
        most: Option<u32>,
        wait: u32,
    },
    Old {
        before: String,
        after: Option<String>,
    },
    Open {
        group: String,
        from: Option<String>,
    },
    Full(String),
    Picture {
        id: String,
        size: (u32, u32),
    },
    File(String),
    Send {
        session: String,
        id: String,
        text: String,
    },
    /// The work to stop, by when it began.
    Stop(f64),
}

impl Call {
    pub fn exec(&self, feed: &Feed, machine: Option<&str>) -> MachineExec {
        let mut query: Vec<(&str, String)> = Vec::new();
        let mut timeout = TIMEOUT;
        let mut body = None;
        let name = match self {
            Call::New {
                have,
                live,
                status,
                most,
                wait,
            } => {
                query.extend(have.clone().map(|v| ("h", v)));
                query.extend(live.clone().map(|v| ("l", v)));
                query.extend(status.clone().map(|v| ("t", v)));
                query.extend(most.map(|v| ("n", v.to_string())));
                query.extend((*wait > 0).then(|| ("wait", wait.to_string())));
                timeout = f64::from(*wait) + 10.0;
                "new"
            }
            Call::Old { before, after } => {
                query.push(("before", before.clone()));
                query.extend(after.clone().map(|v| ("after", v)));
                "old"
            }
            Call::Open { group, from } => {
                query.push(("d", group.clone()));
                query.extend(from.clone().map(|v| ("from", v)));
                "open"
            }
            Call::Full(id) => {
                query.push(("d", id.clone()));
                "full"
            }
            Call::Picture { id, size: (w, h) } => {
                query.push(("d", id.clone()));
                query.push(("w", w.to_string()));
                query.push(("h", h.to_string()));
                "pic"
            }
            Call::File(id) => {
                query.push(("d", id.clone()));
                "file"
            }
            Call::Send { session, id, text } => {
                body = Some(json!({"s": session, "n": id, "x": text}));
                "send"
            }
            Call::Stop(since) => {
                body = Some(json!({"w": *since as u64}));
                "stop"
            }
        };
        let query: Vec<String> = query
            .into_iter()
            .map(|(key, value)| format!("{key}={}", encoded(&value)))
            .collect();
        let mut url = format!("http://pi/v{VERSION}/{name}");
        if !query.is_empty() {
            url.push('?');
            url.push_str(&query.join("&"));
        }
        let mut argv = vec![
            "curl",
            "-q",
            "-s",
            "--fail-with-body",
            "--unix-socket",
            &feed.socket,
        ];
        if body.is_some() {
            argv.extend(["--data-binary", "@-"]);
        }
        argv.push(&url);
        let mut exec = MachineExec {
            argv: argv.into_iter().map(str::to_owned).collect(),
            on: machine.map(str::to_owned),
            timeout: Some(timeout),
            ..Default::default()
        };
        if let Some(body) = body {
            exec.set_input(body.to_string().as_bytes());
        }
        exec
    }
}

fn encoded(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'~' => {
                out.push(byte.into())
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Why a call brought no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Pi quit, was killed or is reloading.
    NoFeed,
    /// The machine has no `curl`.
    NoChat,
    Lost,
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Refusal {
    #[serde(rename = "e")]
    pub name: String,
    #[serde(rename = "m", default)]
    pub why: String,
}

type Ran = Result<ExecResult, RpcError>;

/// What the feed sent, as it came.
pub fn sent(ran: &Ran) -> Result<Vec<u8>, Failure> {
    let ran = match ran {
        Ok(ran) => ran,
        Err(e) if e.kind == ErrorKind::SpawnFailed => return Err(Failure::NoChat),
        Err(_) => return Err(Failure::Lost),
    };
    if ran.timed_out || ran.truncated || ran.signal.is_some() {
        return Err(Failure::Lost);
    }
    match ran.code {
        Some(0) => Ok(ran.stdout_bytes()),
        Some(22) => Err(unpacked(&ran.stdout_bytes()).map_or(Failure::Lost, Failure::Refused)),
        Some(7 | 52 | 56) => Err(Failure::NoFeed),
        _ => Err(Failure::Lost),
    }
}

/// Whether the feed can't have taken what was sent: nobody was there, or it said no.
pub fn never_came(ran: &Ran) -> bool {
    match ran {
        Ok(ran) if ran.code == Some(7) => true,
        Err(e) => e.kind == ErrorKind::SpawnFailed,
        _ => match sent(ran) {
            Err(Failure::Refused(no)) => matches!(&*no.name, "session" | "bad" | "call" | "big"),
            _ => false,
        },
    }
}

pub fn answer<T: DeserializeOwned>(ran: &Ran) -> Result<T, Failure> {
    unpacked(&sent(ran)?).ok_or(Failure::Lost)
}

fn unpacked<T: DeserializeOwned>(packed: &[u8]) -> Option<T> {
    let mut json = Vec::new();
    flate2::read::DeflateDecoder::new(packed)
        .take(MOST + 1)
        .read_to_end(&mut json)
        .ok()?;
    if json.len() as u64 > MOST {
        return None;
    }
    serde_json::from_slice(&json).ok()
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct New {
    #[serde(rename = "i")]
    pub items: Option<Vec<Item>>,
    #[serde(rename = "a")]
    pub after: Option<String>,
    #[serde(rename = "h")]
    pub have: Option<String>,
    pub more: u8,
    #[serde(rename = "l", deserialize_with = "given")]
    pub live: Option<Option<Live>>,
    #[serde(rename = "t")]
    pub status: Option<Status>,
}

fn given<'de, D, T>(from: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(from).map(Some)
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Old {
    #[serde(rename = "i")]
    pub items: Vec<Item>,
    pub more: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Open {
    #[serde(rename = "r")]
    pub rows: Vec<Row>,
    pub more: u8,
}

/// One thing a group did.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Row {
    #[serde(rename = "d")]
    pub id: String,
    #[serde(rename = "k")]
    pub kind: String,
    #[serde(rename = "t", default)]
    pub title: String,
    #[serde(rename = "x", default)]
    pub text: String,
    #[serde(rename = "xa", default)]
    pub text_whole: Option<u64>,
    #[serde(rename = "o", default)]
    pub output: Option<String>,
    #[serde(rename = "oa", default)]
    pub output_whole: Option<u64>,
    #[serde(rename = "df", default)]
    pub diff: u8,
    #[serde(rename = "er", default)]
    pub failed: u8,
    #[serde(rename = "run", default)]
    pub running: u8,
    #[serde(rename = "p", default)]
    pub pictures: Vec<super::conversation::Picture>,
}

impl Row {
    pub const CALL: &str = "t";

    pub fn cut(&self) -> bool {
        self.text_whole.is_some() || self.output_whole.is_some()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Full {
    #[serde(rename = "x")]
    pub text: String,
    #[serde(rename = "o")]
    pub output: Option<String>,
}

/// What became of a message, or of a Stop.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Sent {
    #[serde(rename = "st")]
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct File {
    pub list: String,
}

/// When to ask again for what hasn't come.
#[derive(Clone, Debug, PartialEq)]
pub struct Again<K: Ord>(BTreeMap<K, (u32, f64)>);

impl<K: Ord> Default for Again<K> {
    fn default() -> Self {
        Again(BTreeMap::new())
    }
}

impl<K: Ord> Again<K> {
    pub fn failed(&mut self, key: K, now: f64) {
        let (tries, due) = self.0.entry(key).or_insert((0, 0.0));
        *due = now + f64::from((1_u32 << (*tries).min(5)).min(30));
        *tries += 1;
    }

    pub fn answered(&mut self, key: &K) {
        self.0.remove(key);
    }

    pub fn now(&mut self) {
        self.0.clear();
    }

    pub fn due(&self, key: &K, now: f64) -> bool {
        self.0.get(key).is_none_or(|(_, due)| now >= *due)
    }

    pub fn next(&self, now: f64) -> Option<f64> {
        let waiting = self
            .0
            .values()
            .map(|(_, due)| *due)
            .filter(|due| *due > now);
        waiting.reduce(f64::min)
    }
}
