use std::ops::Range;

use model::Action;
use pulldown_cmark::{Event, Parser, Tag};

use super::reader::Part;
use super::{State, Takes};

const DOUBLE_CLICK: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hyperlink,
    Found,
    Terminal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    pub range: Range<usize>,
    pub target: String,
    pub kind: Kind,
}

fn found(text: &str, range: Range<usize>, kind: Kind) -> Linked {
    Linked {
        target: text[range.clone()].to_owned(),
        range,
        kind,
    }
}

fn add(links: &mut Vec<Linked>, link: Linked) {
    let clear = |l: &Linked| l.range.end <= link.range.start || link.range.end <= l.range.start;
    if links.iter().all(clear) {
        links.push(link);
    }
}

fn hyperlinks(text: &str) -> Vec<Linked> {
    let mut links: Vec<Linked> = Parser::new(text)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::Link { dest_url, .. }) => Some(Linked {
                range,
                target: dest_url.into_string(),
                kind: Kind::Hyperlink,
            }),
            _ => None,
        })
        .collect();
    for range in terminal::links::all(text) {
        if model::links::device_opens(&text[range.clone()]) {
            add(&mut links, found(text, range, Kind::Hyperlink));
        }
    }
    links
}

fn words(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        while let Some(c) = text[at..].chars().next() {
            if let Some(word) = terminal::links::word(text, at) {
                at = word.end;
                return Some(word);
            }
            at += c.len_utf8();
        }
        None
    })
}

impl State {
    pub fn question_links(&self, text: &str, source: &str) -> Vec<Linked> {
        let mut links = hyperlinks(text);
        if self.cmd_held {
            for word in words(text) {
                if let Some(target) = self.terminal_named(&text[word.clone()], source) {
                    let kind = Kind::Terminal;
                    let range = word;
                    add(
                        &mut links,
                        Linked {
                            range,
                            target,
                            kind,
                        },
                    );
                }
            }
            for range in terminal::links::all(text) {
                add(&mut links, found(text, range, Kind::Found));
            }
        }
        links
    }

    fn context_link_at(&self, at: (f32, f32), cmd: bool) -> Option<(String, Part, Linked)> {
        let laid = self.reader_laid.borrow();
        let [left, top, w, h] = laid.viewport?;
        if !(left..left + w).contains(&at.0) || !(top..top + h).contains(&at.1) {
            return None;
        }
        let (_, page) = self.reader_page()?;
        let source = self.model.questions().shown()?.address.clone();
        let style = self.face(self.scale).style();
        let (part, byte) = page.byte_under(&self.reader_spots(&laid.spots), style, at)?;
        if part == Part::Question {
            return None;
        }
        let text = page.text_of(part);
        let named = terminal::links::word(&text, byte)
            .filter(|_| cmd)
            .and_then(|range| {
                Some(Linked {
                    target: self.terminal_named(&text[range.clone()], &source)?,
                    range,
                    kind: Kind::Terminal,
                })
            });
        let link = named.or_else(|| {
            let range = terminal::links::find(&text, byte)?;
            Some(found(&text, range, Kind::Found))
        })?;
        Some((source, part, link))
    }

    pub fn hovered_context_link(&self) -> Option<(Part, Range<usize>)> {
        let at = self.reader_pointer.filter(|_| self.cmd_held)?;
        let (_, part, link) = self.context_link_at(at, true)?;
        Some((part, link.range))
    }

    pub fn reader_pointed(&mut self, at: Option<(f32, f32)>, tx: &mut rune::Tx) {
        self.reader_pointer = at;
        if !self.cmd_held {
            tx.live_only();
        }
    }

    pub fn reader_press(&mut self, tx: &mut rune::Tx) {
        if self.reader_tap() {
            return;
        }
        let Some(p) = tx.press_point() else {
            return;
        };
        let at = (p.window_x, p.window_y);
        if let Some((source, _, link)) = self.context_link_at(at, tx.mods().cmd) {
            self.open_question_link(&source, &link, tx);
        }
    }

    pub fn open_markdown_link(&mut self, source: &str, url: &str, tx: &mut rune::Tx) {
        let link = Linked {
            range: 0..0,
            target: url.to_owned(),
            kind: Kind::Hyperlink,
        };
        self.open_question_link(source, &link, tx);
    }

    pub fn open_question_link(&mut self, source: &str, link: &Linked, tx: &mut rune::Tx) {
        if self.reader_tap() || tx.button() != rune::PointerButton::Primary {
            return;
        }
        let mods = tx.mods();
        let plain = !(mods.cmd || mods.shift || mods.alt || mods.ctrl || mods.logo);
        let finger = self.mobile.as_ref().is_some_and(|mobile| mobile.finger);
        let hyperlink = link.kind == Kind::Hyperlink;
        let takes = Takes {
            urls: true,
            paths: true,
        };
        let taken = || {
            takes.link(&terminal::Link {
                target: link.target.clone(),
                hyperlink,
                spans: Vec::new(),
            })
        };
        if !(mods.cmd || plain && (hyperlink || finger) && taken()) {
            return;
        }
        let now = tx.clock();
        let before = self.question_link.replace((now, link.target.clone()));
        if before.is_some_and(|(at, target)| target == link.target && now - at < DOUBLE_CLICK) {
            return;
        }
        let open = match link.kind {
            Kind::Terminal => Action::Peek(link.target.clone()),
            Kind::Hyperlink | Kind::Found => Action::OpenLink {
                address: source.to_owned(),
                link: link.target.clone(),
                click: None,
            },
        };
        self.act(open, tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(text: &str) -> Vec<(&str, String)> {
        hyperlinks(text)
            .into_iter()
            .map(|l| (&text[l.range], l.target))
            .collect()
    }

    #[test]
    fn a_questions_hyperlinks_are_its_markdown_links_and_web_addresses() {
        assert_eq!(
            targets("Build [the mockup](https://a.dev/m) or https://b.dev/n, see src/a.rs"),
            [
                ("[the mockup](https://a.dev/m)", "https://a.dev/m".into()),
                ("https://b.dev/n", "https://b.dev/n".into()),
            ]
        );
        assert_eq!(
            targets("Use [the notes](docs/notes.md:4)?"),
            [("[the notes](docs/notes.md:4)", "docs/notes.md:4".into())]
        );
        assert!(targets("Merge #21?").is_empty());
    }

    #[test]
    fn words_are_what_a_terminals_address_can_be() {
        let text = "ask t12, devbox/t3.";
        let words: Vec<&str> = words(text).map(|r| &text[r]).collect();
        assert_eq!(words, ["ask", "t12", "devbox/t3"]);
    }
}
