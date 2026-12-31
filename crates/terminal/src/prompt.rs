use base64::Engine;
use base64::engine::general_purpose::STANDARD;

const START: &[u8] = b"\x1b]7173;";
const REPAINT: &[u8] = b"\x1b[!p";
const LONGEST: usize = 8192;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;

/// What a program said of its own prompt box, in `OSC 7173`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub pid: i32,
    pub focus: bool,
    pub ack: u32,
    pub raw: bool,
    pub before: String,
    pub after: String,
    /// The lines above the cursor's, up to and with the line break before it. Empty from a program
    /// that doesn't send them.
    pub above: String,
    /// What follows the cursor's line, from the line break after it.
    pub below: String,
}

impl Prompt {
    pub fn question(n: u32) -> Vec<u8> {
        format!("\x1b]7173;?{n}\x1b\\").into_bytes()
    }

    fn read(body: &[u8]) -> Option<Prompt> {
        let mut prompt = Prompt::default();
        for field in std::str::from_utf8(body).ok()?.split(':') {
            let (name, value) = field.split_once('=')?;
            match name {
                "pid" => prompt.pid = value.parse().ok()?,
                "focus" => prompt.focus = value == "1",
                "ack" => prompt.ack = value.parse().ok()?,
                "raw" => prompt.raw = value == "1",
                "before" => prompt.before = text(value)?,
                "after" => prompt.after = text(value)?,
                "above" => prompt.above = text(value)?,
                "below" => prompt.below = text(value)?,
                _ => {}
            }
        }
        (prompt.pid > 0).then_some(prompt)
    }
}

fn text(base64: &str) -> Option<String> {
    let bytes = STANDARD.decode(base64).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Default)]
pub(crate) struct Scanner {
    held: Vec<u8>,
}

impl Scanner {
    /// `heard` gets `None` for a repaint, which leaves the program's last message out.
    pub(crate) fn read(&mut self, mut bytes: &[u8], mut heard: impl FnMut(Option<Prompt>)) {
        loop {
            if self.held.is_empty() {
                let Some(at) = bytes.iter().position(|&b| b == ESC) else {
                    return;
                };
                bytes = &bytes[at..];
            }
            let Some((&b, rest)) = bytes.split_first() else {
                return;
            };
            bytes = rest;
            self.take(b, &mut heard);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }

    fn take(&mut self, b: u8, heard: &mut impl FnMut(Option<Prompt>)) {
        if b == ESC && !self.held.is_empty() && !self.held.starts_with(START) {
            self.held.clear();
        }
        let escaped = self.held.last() == Some(&ESC);
        self.held.push(b);
        if self.held == REPAINT {
            self.held.clear();
            heard(None);
        } else if let Some(body) = self.held.strip_prefix(START) {
            let end = match b {
                BEL => Some(body.len() - 1),
                b'\\' if escaped => Some(body.len() - 2),
                _ => None,
            };
            if let Some(end) = end {
                let prompt = Prompt::read(&body[..end]);
                self.held.clear();
                if prompt.is_some() {
                    heard(prompt);
                }
            } else if escaped {
                self.held.clear();
                self.take(ESC, heard);
                self.take(b, heard);
            } else if matches!(b, CAN | SUB) || self.held.len() > LONGEST {
                self.held.clear();
            }
        } else if !START.starts_with(&self.held) && !REPAINT.starts_with(&self.held) {
            self.held.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(scanner: &mut Scanner, bytes: &[u8]) -> Vec<Option<Prompt>> {
        let mut all = Vec::new();
        scanner.read(bytes, |prompt| all.push(prompt));
        all
    }

    fn message(before: &str) -> Vec<u8> {
        let before = STANDARD.encode(before);
        format!("\x1b]7173;pid=42:focus=1:ack=7:raw=1:before={before}:after=IQ==\x1b\\")
            .into_bytes()
    }

    fn prompt(before: &str) -> Option<Prompt> {
        Some(Prompt {
            pid: 42,
            focus: true,
            ack: 7,
            raw: true,
            before: before.into(),
            after: "!".into(),
            ..Prompt::default()
        })
    }

    #[test]
    fn the_lines_around_the_cursors_are_read_from_a_program_that_sends_them() {
        let mut stream = message("hi");
        stream.truncate(stream.len() - 2);
        let (above, below) = (STANDARD.encode("one\n\n"), STANDARD.encode("\nfour"));
        stream.extend(format!(":above={above}:later=1:below={below}\x07").into_bytes());
        let whole = Prompt {
            above: "one\n\n".into(),
            below: "\nfour".into(),
            ..prompt("hi").unwrap()
        };
        assert_eq!(heard(&mut Scanner::default(), &stream), [Some(whole)]);
    }

    #[test]
    fn a_message_is_read_wherever_the_stream_splits_it() {
        let stream = [b"a\x1b[1mb\x1b".as_slice(), &message("héllo 🎉"), b"c"].concat();
        for split in 0..stream.len() {
            let mut scanner = Scanner::default();
            let mut all = heard(&mut scanner, &stream[..split]);
            all.extend(heard(&mut scanner, &stream[split..]));
            assert_eq!(all, [prompt("héllo 🎉")], "split at {split}");
        }
    }

    #[test]
    fn a_bell_ends_a_message_too() {
        let mut stream = message("hi");
        stream.truncate(stream.len() - 2);
        stream.push(BEL);
        assert_eq!(heard(&mut Scanner::default(), &stream), [prompt("hi")]);
    }

    #[test]
    fn a_repaint_forgets_and_the_messages_after_it_count() {
        let stream = [message("old"), b"\x1b[!p\x1b[2J".to_vec(), message("new")].concat();
        assert_eq!(
            heard(&mut Scanner::default(), &stream),
            [prompt("old"), None, prompt("new")]
        );
    }

    #[test]
    fn a_message_cut_off_by_another_sequence_is_dropped() {
        let cut = &message("cut")[..20];
        let mut stream = cut.to_vec();
        stream.extend(b"\x1b[!p");
        stream.extend(cut);
        stream.extend(message("whole"));
        assert_eq!(
            heard(&mut Scanner::default(), &stream),
            [None, prompt("whole")]
        );
    }

    #[test]
    fn what_isnt_a_message_is_ignored() {
        let mut scanner = Scanner::default();
        for junk in [
            Prompt::question(3).as_slice(),
            b"\x1b]7173;\x07",
            b"\x1b]7173;pid=x:focus=1\x07",
            b"\x1b]7173;pid=1:before=%%\x07",
            b"\x1b]717;pid=1\x07",
            &[START, &[b'a'; 2 * LONGEST], b"\x1b\\"].concat(),
        ] {
            assert_eq!(heard(&mut scanner, junk), []);
        }
        assert_eq!(heard(&mut scanner, &message("hi")), [prompt("hi")]);
    }
}
