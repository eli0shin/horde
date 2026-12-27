use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use herdr_client::{AttachStream, StreamControl, StreamItem};
use herdr_proto::CloseReason;
use herdr_proto::frame::WINDOW;

const TURN_BYTES: usize = 1 << 20;

const PAINT_ENDS: [&[u8]; 2] = [b"\x1b[?9001l", b"\x1b[?9001h"];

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

#[derive(Default)]
struct Paint {
    bytes: Vec<u8>,
}

impl Paint {
    fn push(&mut self, bytes: &[u8]) -> bool {
        let from = self.bytes.len().saturating_sub(PAINT_ENDS[0].len() - 1);
        self.bytes.extend_from_slice(bytes);
        self.bytes.len() >= PAINT_MOST
            || self.bytes[from..]
                .windows(PAINT_ENDS[0].len())
                .any(|w| PAINT_ENDS.contains(&w))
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
            paint: repaints.then(Paint::default),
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
            match self.stream.try_recv() {
                Some(StreamItem::Data(bytes)) => {
                    moved += bytes.len();
                    self.flow.received(bytes.len());
                    if let Some(writer) = writer {
                        self.write(bytes, writer);
                    }
                }
                Some(StreamItem::Resize { .. }) => {}
                Some(StreamItem::Closed(reason)) => {
                    self.show_paint(writer);
                    return Pull::Ended(Some(reason));
                }
                Some(StreamItem::Lost) => return Pull::Ended(None),
                None => return Pull::Idle,
            }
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
                let mut paint = Paint::default();
                assert!(!paint.push(&whole[..cut]), "cut at {cut}");
                assert!(paint.push(&whole[cut..]), "cut at {cut}");
                assert_eq!(paint.bytes, whole);
            }
        }
    }
}
