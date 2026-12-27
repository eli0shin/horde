use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use herdr_client::{AttachStream, StreamControl, StreamItem};
use herdr_proto::CloseReason;
use herdr_proto::frame::WINDOW;

const TURN_BYTES: usize = 1 << 20;

const PAINT_ENDS: [&[u8]; 2] = [b"\x1b[?9001l", b"\x1b[?9001h"];

const PAINT_QUIET: Duration = Duration::from_secs(1);

const PAINT_MOST: usize = 4 << 20;

struct Flow {
    control: StreamControl,
    owed: Mutex<Owed>,
}

#[derive(Default)]
struct Owed {
    held: bool,
    received: usize,
    parsed: usize,
}

impl Flow {
    fn owed(&self) -> MutexGuard<'_, Owed> {
        self.owed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hold(&self) {
        self.owed().held = true;
    }

    fn release(&self) -> bool {
        let mut owed = self.owed();
        if owed.received >= WINDOW {
            return false;
        }
        owed.held = false;
        self.pay(&mut owed);
        true
    }

    fn received(&self, bytes: usize) {
        self.owed().received += bytes;
    }

    fn parsed(&self, bytes: usize) {
        let mut owed = self.owed();
        owed.parsed += bytes;
        if !owed.held {
            self.pay(&mut owed);
        }
    }

    fn pay(&self, owed: &mut Owed) {
        let bytes = std::mem::take(&mut owed.parsed);
        owed.received -= bytes;
        self.control.credit(bytes);
    }
}

struct Paint {
    bytes: Vec<u8>,
    heard: Instant,
}

impl Paint {
    fn new() -> Paint {
        Paint {
            bytes: Vec::new(),
            heard: Instant::now(),
        }
    }

    fn push(&mut self, bytes: &[u8]) -> bool {
        let from = self.bytes.len().saturating_sub(PAINT_ENDS[0].len() - 1);
        self.bytes.extend_from_slice(bytes);
        self.heard = Instant::now();
        self.bytes.len() >= PAINT_MOST
            || self.bytes[from..]
                .windows(PAINT_ENDS[0].len())
                .any(|w| PAINT_ENDS.contains(&w))
    }

    fn overdue(&self) -> bool {
        !self.bytes.is_empty() && self.heard.elapsed() >= PAINT_QUIET
    }
}

pub(super) enum Pull {
    Idle,
    More,
    Ended(Option<CloseReason>),
}

pub(super) struct Source {
    stream: AttachStream,
    flow: Arc<Flow>,
    paint: Option<Paint>,
}

impl Source {
    pub(super) fn new(stream: AttachStream, repaints: bool) -> Source {
        Source {
            flow: Arc::new(Flow {
                control: stream.control(),
                owed: Mutex::default(),
            }),
            stream,
            paint: repaints.then(Paint::new),
        }
    }

    pub(super) fn control(&self) -> StreamControl {
        self.flow.control.clone()
    }

    pub(super) fn hold(&self) {
        self.flow.hold();
    }

    pub(super) fn release(&self) -> bool {
        self.flow.release()
    }

    pub(super) fn pull(&mut self, writer: Option<&terminal::Writer>) -> Pull {
        let mut moved = 0;
        while moved < TURN_BYTES {
            let reason = match self.stream.try_recv() {
                Some(StreamItem::Data(bytes)) => {
                    moved += bytes.len();
                    self.flow.received(bytes.len());
                    if let Some(writer) = writer {
                        self.write(bytes, writer);
                    }
                    continue;
                }
                Some(StreamItem::Resize { .. }) => continue,
                Some(StreamItem::Closed(reason)) => Some(reason),
                Some(StreamItem::Lost) => None,
                None => {
                    if self.paint.as_ref().is_some_and(Paint::overdue) {
                        self.show_paint(writer);
                    }
                    return Pull::Idle;
                }
            };
            self.show_paint(writer);
            return Pull::Ended(reason);
        }
        Pull::More
    }

    fn write(&mut self, bytes: Vec<u8>, writer: &terminal::Writer) {
        let n = bytes.len();
        if let Some(paint) = &mut self.paint {
            let whole = paint.push(&bytes);
            self.flow.parsed(n);
            if whole {
                self.show_paint(Some(writer));
            }
            return;
        }
        let flow = self.flow.clone();
        writer.write_then(bytes, Box::new(move || flow.parsed(n)));
    }

    fn show_paint(&mut self, writer: Option<&terminal::Writer>) {
        if let Some(paint) = self.paint.take()
            && let Some(writer) = writer
            && !paint.bytes.is_empty()
        {
            writer.repaint(paint.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paint_is_whole_at_its_last_mode_however_it_was_cut() {
        for end in PAINT_ENDS {
            let whole = [b"\x18history\r\nscreen", end].concat();
            for cut in 0..whole.len() {
                let mut paint = Paint::new();
                assert!(!paint.push(&whole[..cut]), "cut at {cut}");
                assert!(paint.push(&whole[cut..]), "cut at {cut}");
                assert_eq!(paint.bytes, whole);
            }
        }
    }

    #[test]
    fn a_paint_without_an_end_shows_once_its_stream_is_quiet() {
        let mut paint = Paint::new();
        paint.heard -= PAINT_QUIET;
        assert!(!paint.overdue(), "nothing to show");
        assert!(!paint.push(b"half a screen"));
        assert!(!paint.overdue());
        paint.heard -= PAINT_QUIET;
        assert!(paint.overdue());
    }
}
