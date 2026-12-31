use std::borrow::Cow;
use std::fs::File;
use std::io::ErrorKind;
use std::os::unix::fs::FileExt;
use std::time::Duration;

use base64::Engine;
use herdr_client::{Connection, Error};
use herdr_proto::methods::{
    MachineExec, TerminalPut, TerminalPutAbort, TerminalPutBegin, TerminalPutChunk,
    TerminalPutFinish,
};

use super::{News, Opened, PutFailed, Upload};

pub const MAX_BYTES: u64 = 8 << 20;

const CHUNK: usize = 256 << 10;

const WHOLE_FILE: Duration = Duration::from_secs(300);

const PIECE: Duration = Duration::from_secs(120);

/// Adds its input to the file and says how big that made it.
const APPEND: &str = r#"cat >> "$1" && wc -c < "$1""#;

pub fn send(
    connection: &Connection,
    id: u64,
    address: &str,
    uploads: &[Upload],
    mut report: impl FnMut(News),
) {
    let files: Vec<Result<(&Upload, String, u64), PutFailed>> = uploads
        .iter()
        .map(|upload| check(upload).map(|(name, size)| (upload, name, size)))
        .collect();
    let total = files.iter().flatten().map(|(_, _, size)| size).sum();
    let pieces = !address.contains('/')
        && connection
            .hello()
            .methods
            .iter()
            .any(|m| m == "terminal.put_begin");
    report(News::Sending { id, sent: 0, total });
    let (mut sent, mut paths, mut failed) = (0, Vec::new(), Vec::new());
    for file in files {
        let (upload, name, size) = match file {
            Ok(file) => file,
            Err(why) => {
                failed.push(why);
                continue;
            }
        };
        let progress = |n| {
            report(News::Sending {
                id,
                sent: sent + n,
                total,
            })
        };
        let landed = Body::of(upload).and_then(|body| {
            if size > MAX_BYTES {
                appended(connection, address, &name, &body, size, progress)
            } else {
                let data = body.read(0, size as usize)?;
                if pieces {
                    in_pieces(connection, address, &name, &data, progress)
                } else {
                    whole(connection, address, &name, &data)
                }
                .map_err(|error| why(&error))
            }
        });
        sent += size;
        report(News::Sending { id, sent, total });
        match landed {
            Ok(path) => paths.push(path),
            Err(why) => failed.push(PutFailed { name, why }),
        }
    }
    report(News::Put {
        id,
        address: address.to_owned(),
        paths,
        failed,
    });
}

fn check(upload: &Upload) -> Result<(String, u64), PutFailed> {
    let Some(name) = upload.name() else {
        let shown = match upload {
            Upload::File(path) => path.display().to_string(),
            Upload::Bytes { name, .. } | Upload::Open { name, .. } => name.clone(),
        };
        return Err(PutFailed {
            name: shown,
            why: "it has no file name".into(),
        });
    };
    let size = match upload {
        Upload::File(path) => size_of(std::fs::metadata(path)),
        Upload::Bytes { data, .. } => Ok(data.len() as u64),
        Upload::Open { file, .. } => size_of(file.metadata()),
    };
    match size {
        Ok(size) => Ok((name, size)),
        Err(why) => Err(PutFailed { name, why }),
    }
}

fn size_of(meta: std::io::Result<std::fs::Metadata>) -> Result<u64, String> {
    match meta {
        Ok(meta) if meta.is_dir() => Err("it's a folder".to_owned()),
        Ok(meta) => Ok(meta.len()),
        Err(e) => Err(unreadable(e)),
    }
}

fn unreadable(error: std::io::Error) -> String {
    format!("can't read it: {error}")
}

enum Body<'a> {
    Memory(&'a [u8]),
    Path(File),
    Open(&'a Opened),
}

impl Body<'_> {
    fn of(upload: &Upload) -> Result<Body<'_>, String> {
        Ok(match upload {
            Upload::File(path) => Body::Path(File::open(path).map_err(unreadable)?),
            Upload::Bytes { data, .. } => Body::Memory(data),
            Upload::Open { file, .. } => Body::Open(file),
        })
    }

    fn read(&self, offset: u64, len: usize) -> Result<Cow<'_, [u8]>, String> {
        let file: &File = match self {
            Body::Memory(data) => return Ok(data[offset as usize..][..len].into()),
            Body::Path(file) => file,
            Body::Open(file) => file,
        };
        let mut data = vec![0; len];
        match file.read_exact_at(&mut data, offset) {
            Ok(()) => Ok(data.into()),
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => {
                Err("it got shorter while it was being sent".into())
            }
            Err(e) => Err(unreadable(e)),
        }
    }

    fn piece(&self, offset: u64, size: u64) -> Result<Cow<'_, [u8]>, String> {
        self.read(offset, (size - offset).min(CHUNK as u64) as usize)
    }
}

fn whole(connection: &Connection, address: &str, name: &str, data: &[u8]) -> Result<String, Error> {
    let put = TerminalPut {
        terminal: address.to_owned(),
        name: name.to_owned(),
        data: base64::engine::general_purpose::STANDARD.encode(data),
        ..Default::default()
    };
    connection
        .call_timeout(put, Some(WHOLE_FILE))
        .wait()
        .map(|r| r.path)
}

fn in_pieces(
    connection: &Connection,
    terminal: &str,
    name: &str,
    data: &[u8],
    mut progress: impl FnMut(u64),
) -> Result<String, Error> {
    let transfer = herdr_shared::fresh_id("");
    connection
        .call(TerminalPutBegin {
            terminal: terminal.to_owned(),
            name: name.to_owned(),
            bytes: data.len() as u64,
            transfer: transfer.clone(),
            ..Default::default()
        })
        .wait()?;
    let sent = (|| {
        let mut offset = 0;
        for piece in data.chunks(CHUNK) {
            let got = connection
                .call_timeout(
                    TerminalPutChunk {
                        transfer: transfer.clone(),
                        offset,
                        data: base64::engine::general_purpose::STANDARD.encode(piece),
                        ..Default::default()
                    },
                    Some(PIECE),
                )
                .wait()?;
            offset = got.bytes;
            progress(offset);
        }
        connection
            .call(TerminalPutFinish {
                transfer: transfer.clone(),
                ..Default::default()
            })
            .wait()
            .map(|r| r.path)
    })();
    if sent.is_err() {
        drop(connection.call(TerminalPutAbort {
            transfer,
            ..Default::default()
        }));
    }
    sent
}

/// For a file over what herdr-core puts beside a terminal: its first piece is put there, and a
/// program on the terminal's machine adds the others to it.
fn appended(
    connection: &Connection,
    address: &str,
    name: &str,
    body: &Body,
    size: u64,
    mut progress: impl FnMut(u64),
) -> Result<String, String> {
    let first = body.piece(0, size)?;
    let path = whole(connection, address, name, &first).map_err(|error| why(&error))?;
    let run = |argv: &[&str]| MachineExec {
        argv: argv.iter().map(|arg| (*arg).to_owned()).collect(),
        on: herdr_shared::machine_of(address).map(str::to_owned),
        ..Default::default()
    };
    let sent = (|| {
        let mut offset = first.len() as u64;
        progress(offset);
        while offset < size {
            let piece = body.piece(offset, size)?;
            offset += piece.len() as u64;
            let mut append = run(&["/bin/sh", "-c", APPEND, "sh", &path]);
            append.set_input(&piece);
            let ran = connection
                .call_timeout(append, Some(PIECE))
                .wait()
                .map_err(|e| why(&e))?;
            if !ran.succeeded() {
                let said = ran.stderr_text();
                return Err(match said.trim() {
                    "" => "its machine couldn't write it".into(),
                    said => said.to_owned(),
                });
            }
            if ran.stdout_text().trim().parse() != Ok(offset) {
                return Err("something else changed it while it was being sent".to_owned());
            }
            progress(offset);
        }
        Ok(())
    })();
    match sent {
        Ok(()) => Ok(path),
        Err(why) => {
            drop(connection.call(run(&["/bin/rm", "-f", "--", &path])));
            Err(why)
        }
    }
}

fn why(error: &Error) -> String {
    match error {
        Error::Rpc(e) if !e.message.is_empty() => e.message.clone(),
        Error::Lost | Error::Closed => "the connection to herdr-core dropped".into(),
        Error::Timeout { .. } => "herdr-core didn't answer in time".into(),
        other => other.to_string(),
    }
}
