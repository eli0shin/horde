//! What Horde and Hordex, a keyboard, tell each other: `docs/hordex-protocol.md`.

use herdr_frontend::State;
use herdr_frontend::mobile::Thumbs;
use rune::Runtime;

const START: char = '\u{10FFFD}';
const END: char = '\u{10FFFC}';
const VERSION: i32 = 1;
const LAST_DRAG: i32 = 9999;
const FURTHEST: i32 = 999_999;

/// The content type of Horde's text box, by which Hordex knows it. `prompt` is Pi's prompt or the box
/// for an answer, which Hordex treats the same.
pub fn content_type(prompt: bool, selects: bool) -> Option<&'static str> {
    match (prompt, selects) {
        (true, true) => Some("com.eli0shin.horde.prompt.selection"),
        (true, false) => Some("com.eli0shin.horde.prompt"),
        (false, true) => Some("com.eli0shin.horde.selection"),
        (false, false) => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Typed(String),
    /// In the screen's points.
    Thumbs(Thumbs),
}

/// What the keyboard inserted, in order, or `None` if it's all typed text. iOS can join messages to
/// each other and to letters. Nothing of a message is ever typed, even one that's cut short or that
/// this version can't read.
pub fn heard(text: &str) -> Option<Vec<Said>> {
    if !text.contains([START, END]) {
        return None;
    }
    let mut said = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find([START, END]) {
        let (before, marked) = rest.split_at(at);
        let Some(message) = marked.strip_prefix(START) else {
            // The end of a message whose start is missing.
            rest = &marked[END.len_utf8()..];
            continue;
        };
        if !before.is_empty() {
            said.push(Said::Typed(before.to_owned()));
        }
        let Some(to) = message.find([START, END]) else {
            return Some(said);
        };
        let (message, after) = message.split_at(to);
        rest = match after.strip_prefix(END) {
            Some(after) => {
                said.extend(read(message).map(Said::Thumbs));
                after
            }
            None => after,
        };
    }
    if !rest.is_empty() {
        said.push(Said::Typed(rest.to_owned()));
    }
    Some(said)
}

fn read(message: &str) -> Option<Thumbs> {
    let number = |field: &str| -> Option<i32> {
        let digits = field.strip_prefix('-').unwrap_or(field);
        let plain = digits.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| field.parse().ok()).flatten()
    };
    let fields: Vec<i32> = message.split(';').map(number).collect::<Option<_>>()?;
    let [VERSION, drag, thumbs, distances @ ..] = &fields[..] else {
        return None;
    };
    let [start_x, start_y, end_x, end_y] = <[i32; 4]>::try_from(distances).ok()?;
    let fits = (0..=LAST_DRAG).contains(drag)
        && (0..=3).contains(thumbs)
        && distances.iter().all(|distance| distance.abs() <= FURTHEST);
    let points = |tenths: i32| tenths as f32 / 10.0;
    fits.then(|| Thumbs {
        drag: *drag as u16,
        down: *thumbs != 0,
        start: (points(start_x), points(start_y)),
        end: (points(end_x), points(end_y)),
    })
}

pub fn thumbs(rt: &mut Runtime<State>, said: Thumbs) {
    let zoom = rt.zoom();
    let zoomed = |(x, y): (f32, f32)| (x / zoom, y / zoom);
    let said = Thumbs {
        start: zoomed(said.start),
        end: zoomed(said.end),
        ..said
    };
    rt.update(|s, tx| s.mobile_thumbs(said, tx));
}

/// Whether Hordex is to move the terminal's selection, and not one in its own text. A drag is over
/// once it isn't, as when the keyboard goes.
pub fn selects(rt: &mut Runtime<State>, keyboard: bool) -> bool {
    let selects = keyboard && rt.state.mobile_selects(rt.presented_focus_key());
    if !selects && dragging(rt) {
        rt.update(|s, _| s.mobile_end_thumbs());
    }
    selects
}

pub fn dragging(rt: &Runtime<State>) -> bool {
    rt.state
        .mobile()
        .is_some_and(|mobile| mobile.thumbs.is_some())
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Examples {
        version: i32,
        names: Vec<Name>,
        messages: Vec<Message>,
    }

    #[derive(Deserialize)]
    struct Name {
        name: String,
        prompt: bool,
        selection: bool,
    }

    #[derive(Deserialize)]
    struct Message {
        what: String,
        drag: u16,
        thumbs: u8,
        start: [i32; 2],
        end: [i32; 2],
        text: String,
    }

    impl Message {
        fn thumbs(&self) -> Said {
            let points = |[x, y]: [i32; 2]| (x as f32 / 10.0, y as f32 / 10.0);
            Said::Thumbs(Thumbs {
                drag: self.drag,
                down: self.thumbs != 0,
                start: points(self.start),
                end: points(self.end),
            })
        }
    }

    /// The same file is in Hordex, whose tests write what these read.
    fn examples() -> Examples {
        serde_json::from_str(include_str!("hordex-protocol-v1.json")).expect("the examples")
    }

    fn typed(text: &str) -> Said {
        Said::Typed(text.to_owned())
    }

    #[test]
    fn every_shared_example_is_read() {
        let examples = examples();
        assert_eq!(examples.version, VERSION);
        assert!(!examples.messages.is_empty());
        for example in &examples.messages {
            let heard = heard(&example.text);
            assert_eq!(heard, Some(vec![example.thumbs()]), "{}", example.what);
        }
        for example in &examples.names {
            assert_eq!(
                content_type(example.prompt, example.selection),
                Some(example.name.as_str())
            );
        }
        assert_eq!(content_type(false, false), None);
    }

    #[test]
    fn joined_messages_are_heard_in_order_and_the_letters_around_them_are_typed() {
        let messages = examples().messages;
        let (a, b) = (&messages[0], &messages[1]);
        let joined = format!("x{}{}yz{}é", a.text, b.text, a.text);
        let said = vec![
            typed("x"),
            a.thumbs(),
            b.thumbs(),
            typed("yz"),
            a.thumbs(),
            typed("é"),
        ];
        assert_eq!(heard(&joined), Some(said));
        assert_eq!(heard("plain text; 1;2"), None);
        assert_eq!(heard(""), None);
    }

    #[test]
    fn nothing_of_a_message_that_cant_be_read_is_typed() {
        for bad in [
            "",
            "2;1;3;0;0;0;0",
            "1;1;3;0;0;0",
            "1;1;3;0;0;0;0;0",
            "1;1;4;0;0;0;0",
            "1;10000;3;0;0;0;0",
            "1;-1;3;0;0;0;0",
            "1;1;3;0;0;0;1000000",
            "1;1;3;0;0;0;99999999999",
            "1;1;3;0;0;0;+5",
            "1;1;3;0;0;0;-",
            "1;1;3;0;0;0;0.5",
            "1;1;3; 0;0;0;0",
            "hello",
        ] {
            let text = format!("a{START}{bad}{END}b");
            assert_eq!(heard(&text), Some(vec![typed("a"), typed("b")]), "{bad:?}");
        }
    }

    #[test]
    fn nothing_of_a_message_cut_short_is_typed() {
        let whole = &examples().messages[1];
        let (text, said) = (&whole.text, whole.thumbs());
        assert_eq!(heard(&format!("a{START}1;48")), Some(vec![typed("a")]));
        assert_eq!(heard(&format!("21;3;0{END}b")), Some(vec![typed("b")]));
        assert_eq!(heard(&format!("{START}1;48{text}")), Some(vec![said]));
    }
}
