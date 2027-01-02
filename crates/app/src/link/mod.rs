mod fake;
mod flow;
mod live;
mod logout;
mod put;

pub use fake::{Fake, FakeCore, packed, printed};
pub use live::Live;

use std::time::Duration;

use herdr_proto::methods::TerminalAttach;
use herdr_proto::{CloseReason, Display, ErrorKind, Hello, RpcError, StreamCaps, Terminal};
use herdr_shared::Round;
use model::machines::MachineCall;
use model::{Request, Token};

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Connected(Option<Box<Hello>>),
    Waiting(bool),
    /// The connection has stopped answering, and another is being opened.
    Replacing(bool),
    /// The terminals whose last input may not have arrived before the connection was lost.
    InDoubt(Vec<String>),
    Lost(String),
    Unavailable(String),
    Event(model::Event),
    Restarted(Vec<String>),
    CaughtUp(String),
    Sizes(Vec<(String, u16, u16)>),
    Attached {
        address: String,
        result: Result<Attachment, String>,
    },
    Ended {
        address: String,
        reason: Option<CloseReason>,
    },
    Sending {
        id: u64,
        sent: u64,
        total: u64,
    },
    Put {
        id: u64,
        address: String,
        paths: Vec<String>,
        failed: Vec<PutFailed>,
    },
    Machine {
        call: MachineCall,
        result: Result<(), RpcError>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub terminal: Box<Terminal>,
    pub caps: StreamCaps,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    Input(Vec<u8>),
    Automatic(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    GiveUpSize,
    Focus(bool),
    Facts(Display),
}

pub trait Link {
    fn start(&mut self, wake: rune::Waker);

    fn poll(&mut self, news: &mut Vec<News>);

    fn call(&mut self, token: Token, request: Request);

    fn doc(&mut self, machine: Option<String>, round: Round);

    fn attach(&mut self, params: TerminalAttach, writer: terminal::Writer, fresh: bool);

    fn send(&mut self, address: &str, out: Out);

    fn detach(&mut self, address: &str);

    fn hide(&mut self, address: &str);

    fn show(&mut self, params: TerminalAttach);

    fn put(&mut self, id: u64, address: &str, uploads: Vec<Upload>);

    /// Ends a put once the piece on its way is there. What arrived stays, and its `News::Put` has the
    /// files that came whole.
    fn stop_put(&mut self, _id: u64) {}

    fn machine(&mut self, call: MachineCall);

    fn network_changed(&mut self) {}

    fn round_trip(&self) -> Option<Duration> {
        None
    }

    fn connected(&self) -> bool {
        false
    }

    /// The terminals whose last input may not have arrived yet.
    fn in_doubt(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether the machine answered the last connect with a refusal.
    fn refused(&self) -> bool {
        false
    }

    fn close_in_background(self: Box<Self>) {
        drop(self);
    }

    /// Closes, dropping what was sent and hasn't arrived.
    fn abandon_in_background(self: Box<Self>) {
        self.close_in_background();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Upload {
    File(std::path::PathBuf),
    Bytes {
        name: String,
        data: std::sync::Arc<[u8]>,
    },
    Open {
        name: String,
        file: Opened,
    },
}

/// A file read from its open handle, which works once whoever handed it over has removed it.
#[derive(Clone, Debug)]
pub struct Opened(std::sync::Arc<std::fs::File>);

impl Opened {
    pub fn new(file: std::fs::File) -> Opened {
        Opened(std::sync::Arc::new(file))
    }
}

impl std::ops::Deref for Opened {
    type Target = std::fs::File;

    fn deref(&self) -> &std::fs::File {
        &self.0
    }
}

impl PartialEq for Opened {
    fn eq(&self, other: &Opened) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Opened {}

impl Upload {
    pub fn name(&self) -> Option<String> {
        match self {
            Upload::File(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            Upload::Bytes { name, .. } | Upload::Open { name, .. } => Some(name.clone()),
        }
    }

    pub fn copy_to(&self, to: &mut std::fs::File) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::FileExt;
        let file = match self {
            Upload::File(path) => &std::fs::File::open(path)?,
            Upload::Bytes { data, .. } => return to.write_all(data),
            Upload::Open { file, .. } => &**file,
        };
        let (mut piece, mut at) = (vec![0; 256 << 10], 0);
        loop {
            let read = match file.read_at(&mut piece, at) {
                Ok(0) => return Ok(()),
                Ok(read) => read,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            to.write_all(&piece[..read])?;
            at += read as u64;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PutFailed {
    pub name: String,
    pub why: String,
    /// It may go once the connection is back.
    pub lost: bool,
}

#[derive(Default)]
pub struct Offline;

impl Link for Offline {
    fn start(&mut self, _wake: rune::Waker) {}
    fn poll(&mut self, _news: &mut Vec<News>) {}
    fn call(&mut self, _token: Token, _request: Request) {}
    fn doc(&mut self, _machine: Option<String>, _round: Round) {}
    fn attach(&mut self, _params: TerminalAttach, _writer: terminal::Writer, _fresh: bool) {}
    fn send(&mut self, _address: &str, _out: Out) {}
    fn detach(&mut self, _address: &str) {}
    fn hide(&mut self, _address: &str) {}
    fn show(&mut self, _params: TerminalAttach) {}
    fn put(&mut self, _id: u64, _address: &str, _uploads: Vec<Upload>) {}
    fn machine(&mut self, _call: MachineCall) {}
}

pub(crate) fn unavailable(message: impl Into<String>) -> RpcError {
    RpcError {
        code: -32000,
        message: message.into(),
        kind: ErrorKind::Unavailable,
        hint: None,
        data: Default::default(),
    }
}
