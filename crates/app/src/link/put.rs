use std::borrow::Cow;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use herdr_client::{Connection, Error};
use herdr_proto::ErrorKind;
use herdr_proto::methods::{MachineExec, TerminalPut};

use super::{News, Opened, PutFailed, Upload};

const PIECE: usize = 256 << 10;

const PIECE_TIMEOUT: Duration = Duration::from_secs(120);

const APPEND: &str = r#"cat >> "$1" && wc -c < "$1""#;

pub fn send(
    connection: &Connection,
    id: u64,
    address: &str,
    uploads: &[Upload],
    stop: &AtomicBool,
    mut report: impl FnMut(News),
) {
    let files: Vec<Result<(&Upload, String, u64), PutFailed>> = uploads
        .iter()
        .map(|upload| check(upload).map(|(name, size)| (upload, name, size)))
        .collect();
    let total = files.iter().flatten().map(|(_, _, size)| size).sum();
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
        if stop.load(Ordering::Relaxed) {
            continue;
        }
        let landed = Body::of(upload).map_err(Failed::from).and_then(|body| {
            land(connection, address, &name, &body, size, stop, |n| {
                report(News::Sending {
                    id,
                    sent: sent + n,
                    total,
                })
            })
        });
        sent += size;
        match landed {
            Ok(Some(path)) => paths.push(path),
            Ok(None) => {}
            Err(_) if stop.load(Ordering::Relaxed) => {}
            Err(Failed { why, lost }) => failed.push(PutFailed { name, why, lost }),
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
            lost: false,
        });
    };
    let size = match upload {
        Upload::File(path) => size_of(std::fs::metadata(path)),
        Upload::Bytes { data, .. } => Ok(data.len() as u64),
        Upload::Open { file, .. } => size_of(file.metadata()),
    };
    match size {
        Ok(size) => Ok((name, size)),
        Err(why) => Err(PutFailed {
            name,
            why,
            lost: false,
        }),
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

    fn piece(&self, offset: u64, size: u64) -> Result<Cow<'_, [u8]>, String> {
        let len = (size - offset).min(PIECE as u64) as usize;
        let file: &File = match self {
            Body::Memory(data) => return Ok(data[offset as usize..][..len].into()),
            Body::Path(file) => file,
            Body::Open(file) => file,
        };
        let mut data = vec![0; len];
        match file.read_exact_at(&mut data, offset) {
            Ok(()) => Ok(data.into()),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                Err("it got shorter while it was being sent".into())
            }
            Err(e) => Err(unreadable(e)),
        }
    }
}

/// herdr-core's own pieces take 8 MB at most, and it drops them when the last one never comes, so a
/// program on the terminal's machine adds them here.
fn land(
    connection: &Connection,
    address: &str,
    name: &str,
    body: &Body,
    size: u64,
    stop: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<Option<String>, Failed> {
    let first = body.piece(0, size)?;
    let put = TerminalPut {
        terminal: address.to_owned(),
        name: name.to_owned(),
        data: base64::engine::general_purpose::STANDARD.encode(&first),
        ..Default::default()
    };
    let path = connection
        .call_timeout(put, Some(PIECE_TIMEOUT))
        .wait()
        .map_err(|e| Failed::by(&e))?
        .path;
    let run = |argv: &[&str]| MachineExec {
        argv: argv.iter().map(|arg| (*arg).to_owned()).collect(),
        on: herdr_shared::machine_of(address).map(str::to_owned),
        timeout: Some(PIECE_TIMEOUT.as_secs_f64()),
        ..Default::default()
    };
    let add = |piece: &[u8], so_far: u64| {
        let mut append = run(&["/bin/sh", "-c", APPEND, "sh", &path]);
        append.set_input(piece);
        let ran = connection
            .call_timeout(append, Some(PIECE_TIMEOUT))
            .wait()
            .map_err(|e| Failed::by(&e))?;
        let said = ran.stderr_text();
        match (ran.succeeded(), said.trim()) {
            (true, _) if ran.stdout_text().trim().parse() == Ok(so_far) => Ok(()),
            (true, _) => Err("something else changed it while it was being sent"
                .to_owned()
                .into()),
            (false, "") => Err("its machine couldn't write it".to_owned().into()),
            (false, said) => Err(said.to_owned().into()),
        }
    };
    let mut offset = first.len() as u64;
    progress(offset);
    while offset < size {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let added = body
            .piece(offset, size)
            .map_err(Failed::from)
            .and_then(|piece| {
                let so_far = offset + piece.len() as u64;
                add(&piece, so_far).map(|()| so_far)
            });
        match added {
            Ok(so_far) => offset = so_far,
            Err(_) if stop.load(Ordering::Relaxed) => return Ok(None),
            Err(why) => {
                drop(connection.call(run(&["/bin/rm", "-f", "--", &path])));
                return Err(why);
            }
        }
        progress(offset);
    }
    Ok(Some(path))
}

struct Failed {
    why: String,
    lost: bool,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed { why, lost: false }
    }
}

impl Failed {
    fn by(error: &Error) -> Failed {
        let lost = match error {
            Error::Rpc(e) => matches!(
                e.kind,
                ErrorKind::Unavailable | ErrorKind::Unreachable | ErrorKind::Busy
            ),
            Error::Lost | Error::Closed | Error::Timeout { .. } => true,
            _ => false,
        };
        Failed {
            why: why(error),
            lost,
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
