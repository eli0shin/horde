use std::borrow::Cow;
use std::ops::Range;
use std::time::Duration;

use model::chat::conversation::Status;
use model::chat::{self, Attached, Chat, Event, How, Item, Key, Known, Outgoing, Picture};
use rune::text::TextHighlight;
use rune::{
    Color, Cx, El, GrowthSpec, ScrollSpec, Span, Spring, TextEdit, TextStyle, auto_grow, col, el,
    icon, memo, row, text, text_input,
};
use rune_kit::markdown::{Highlight, Markdown, MarkdownStyle, Rendered};

use crate::State;
use crate::chats::Known as Saved;
use crate::mobile::view::swipes;
use crate::mobile::{Edit, Ends, Handle};
use crate::state::chat::{self as shown, Block, Row, THUMB, block_key, blocks, row_key};
use crate::state::pane_key;
use crate::view::icons::{
    ARROW_UP, CHAT, CHEVRON_DOWN, CHEVRON_RIGHT, CLOSE, FILE, PLUS, TERMINAL,
};
use crate::view::sidebar::{LIVE_TITLE, hex};
use crate::view::spinner;
use crate::view::terminal::look::color;
use crate::view::wheel::{self, Axis};

const PAD: f32 = 14.0;
const GAP: f32 = 14.0;
const ESTIMATE: f32 = 96.0;
const CARD: f32 = 46.0;
const ROUND: f32 = 34.0;
const CARD_EDGE: f32 = 10.0;
const CARD_BOTTOM: f32 = 12.0;
/// The widest the messages, one of his and the message box get on a desktop.
const COLUMN: f32 = 740.0;
const BUBBLE: f32 = 590.0;
const BOX: f32 = 764.0;
const PI_CODE: &str = "#A798D7";
const OUTPUT: &str = "#9DA3AB";
const TOOL_TEXT: &str = "#D4D4D4";
const ADDED: &str = "#68B78D";
const REMOVED: &str = "#E58A7A";
const PART_ON: &str = "#505052";
const CHIP: &str = "#3A3D3E";
const STOP: &str = "#F44747";
/// The most lines the message box grows to.
const LINES: usize = 6;

/// A message's text and how far apart its lines are.
fn sizes(s: &State) -> (f32, f32) {
    match s.mobile() {
        Some(_) => (15.0, 21.0),
        None => (15.5, 23.0),
    }
}

/// What a mouse can select, across messages too. A finger has its own way.
fn selectable(s: &State, el: El) -> El {
    match s.mobile() {
        Some(_) => el,
        None => el.selectable(true).selection_color(selection_color(s).0),
    }
}

const TOUCH_START: &str = "chat-touch-start";
const TOUCH_END: &str = "chat-touch-end";

fn id(key: &Key) -> String {
    key.session.replace('/', ":")
}

/// How the keys of the message boxes start.
pub const MESSAGE: &str = "chat-message-";

pub fn field_key(key: &Key) -> String {
    format!("{MESSAGE}{}", id(key))
}

pub fn scroll_key(key: &Key) -> String {
    format!("chat-scroll-{}", id(key))
}

/// What a row is drawn with, besides the state.
#[derive(Clone)]
struct Around {
    key: Key,
    pane: Option<String>,
    /// The terminal it's the chat of, unless it's only what was saved.
    source: Option<String>,
    /// How wide the messages are, and the room beside them.
    width: f32,
    pad: f32,
    mono: TextStyle,
}

/// The chat in a pane, or what was saved of it while no machine has connected.
pub fn view(
    s: &State,
    pane: Option<&str>,
    source: Option<&str>,
    key: &Key,
    (w, h): (f32, f32),
    cx: &Cx<State>,
) -> El {
    let c = &s.chrome;
    let name = pane.map_or_else(|| "chat-away".to_owned(), pane_key);
    let desktop = s.mobile().is_none();
    let most = if desktop { COLUMN } else { f32::MAX };
    let width = (w - 2.0 * PAD).min(most);
    let around = Around {
        key: key.clone(),
        pane: pane.map(str::to_owned),
        source: source.map(str::to_owned),
        width,
        pad: (w - width) / 2.0,
        mono: s.face(cx.env().scale).style(),
    };
    let chat = s.model.chat(key).filter(|chat| chat.loaded());
    let body = match chat {
        Some(chat) if !empty(chat) => talk(s, chat, around, h, cx),
        Some(chat) => nothing(s, chat),
        None => el().grow(1.0).w_full(),
    };
    let up = s.chats.up.contains(key) && chat.is_some();
    let here = pane.map(str::to_owned);
    let (long, tapped) = (key.clone(), here.clone());
    let talk = col()
        .key("chat-talk")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_background_press_tx(move |s: &mut State, tx| s.chat_pressed(tapped.as_deref(), tx))
        .child(body);
    let talk = match desktop {
        true => talk,
        false => talk
            .on_secondary_press_local(move |s: &mut State, p, tx| s.chat_long_press(&long, p, tx)),
    };
    let chat = col()
        .key(name)
        .size(w, h)
        .fill(c.canvas)
        .focusable(true)
        .no_focus_ring()
        .child(talk)
        .child(message_box(s, pane, key, w, up))
        .children(selection(s, key, w, cx));
    if !desktop {
        return chat;
    }
    let (menu, dropped, key) = (here.clone(), here, key.clone());
    chat.preserve_focus_on_press(true)
        .on_secondary_press(move |s: &mut State, _, tx| s.chat_menu(menu.as_deref(), tx))
        .on_drop_files(move |s: &mut State, paths, tx| {
            s.chat_dropped(dropped.as_deref(), &key, paths, tx)
        })
}

/// How far chats go on below the shell: only a terminal's last line has to stay clear of the screen's
/// corners.
pub fn reach(s: &State, cx: &Cx<State>) -> f32 {
    match s.only_chats() {
        true => crate::mobile::view::under(s, cx),
        false => 0.0,
    }
}

fn empty(chat: &Chat) -> bool {
    let said = !chat.conversation().entries().is_empty() || !chat.outgoing().is_empty();
    let quiet = |s: &Status| s.working.is_none() && s.error.is_none();
    !said && chat.status().is_none_or(quiet)
}

fn nothing(s: &State, chat: &Chat) -> El {
    let words = match (chat.conversation().started(), s.reconnecting()) {
        (true, _) => "Nothing said yet",
        (false, true) => "This session isn't on this device yet",
        (false, false) => "Loading the messages…",
    };
    swipes(s, col().key("chat-nothing"))
        .w_full()
        .grow(1.0)
        .center()
        .child(quiet(s, words).key("chat-note"))
}

fn quiet(s: &State, words: impl Into<String>) -> El {
    text(words.into())
        .font(s.chat_font(14.0, 400.0))
        .color(s.chrome.muted)
}

fn talk(s: &State, chat: &Chat, around: Around, h: f32, cx: &Cx<State>) -> El {
    let scroll = s.chat_scroll(around.pane.as_deref(), &around.key);
    let room = cx
        .layout_size(&scroll)
        .map_or(h - CARD - CARD_BOTTOM, |[_, h]| h);
    let count = shown::rows(chat);
    let (named, seen, moved) = (around.key.clone(), around.key.clone(), around.key.clone());
    let (pane, dragged) = (around.pane.clone(), around.key.clone());
    let rows = col()
        .key("chat-rows")
        .w_full()
        .growth(GrowthSpec {
            spring: Spring::NONE,
            ..GrowthSpec::default()
        })
        .virtual_rows(
            count,
            ESTIMATE,
            move |s: &State, i| {
                let row = s.model.chat(&named).and_then(|chat| shown::row(chat, i));
                Cow::Owned(row.map_or_else(|| format!("chat-none-{i}"), |row| row_key(&row)))
            },
            move |s: &State, i| build(s, &around, i).unwrap_or_else(el),
        )
        .on_visible_rows(move |s: &mut State, rows| s.chat_seen(&seen, rows));
    let rows = match s.mobile() {
        Some(_) => rows,
        None => rows
            .selection_group(true)
            .on_selection_change(move |s: &mut State, change, tx| {
                s.chat_dragged(pane.as_deref(), &dragged, change, tx)
            }),
    };
    let talk = col()
        .key(scroll.clone())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .on_at_bottom_if(move |s: &mut State, at| s.chat_scrolled(&moved, at))
        .child(
            col()
                .key("chat-column")
                .w_full()
                .min_h(room)
                .justify_end()
                .pt(6.0)
                .pb(10.0)
                .child(rows),
        );
    wheel::notches_at_once(talk, scroll, Axis::Y, s)
}

fn build(s: &State, around: &Around, i: usize) -> Option<El> {
    let chat = s.model.chat(&around.key)?;
    let row = shown::row(chat, i)?;
    let name = row_key(&row);
    let body = match &row {
        Row::Hole(_) => hole(s),
        Row::Item(item) => self::item(s, around, chat, item, i, &row),
        Row::Live(piece) => {
            let part = Words::new(s, around, chat, i, &row);
            markdown(s, around, &piece.text, part, Look::Live)
        }
        Row::Now => match now(s, around, chat) {
            Some(now) => now,
            None => return Some(col().key(name).w_full()),
        },
        Row::Outgoing(message) => {
            let part = Words::new(s, around, chat, i, &row);
            outgoing(s, around, message, part)
        }
    };
    let row = col().key(name).w_full().px(around.pad).pb(GAP).child(body);
    Some(if wide(&row_text(chat, i)) {
        row
    } else {
        swipes(s, row)
    })
}

fn row_text(chat: &Chat, i: usize) -> String {
    match shown::row(chat, i) {
        Some(Row::Live(piece)) => piece.text.clone(),
        Some(Row::Item(item)) => match item.known() {
            Some(Known::Pi { text, .. } | Known::You { text, .. }) => text.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// Whether something in a message may scroll sideways.
fn wide(text: &str) -> bool {
    text.lines().map(str::trim_start).any(|line| {
        ["|", "```", "~~~", "$$"]
            .iter()
            .any(|m| line.starts_with(m))
    })
}

fn hole(s: &State) -> El {
    let words = match s.reconnecting() || s.chat_away().is_some() {
        true => "Older messages aren't on this device",
        false => "Loading older messages…",
    };
    row()
        .w_full()
        .justify_center()
        .child(quiet(s, words).key("chat-older"))
}

fn item(s: &State, around: &Around, chat: &Chat, item: &Item, i: usize, row: &Row<'_>) -> El {
    let name = row_key(row);
    let part = || Words::new(s, around, chat, i, row);
    let open = |id: &str| Event::Full(around.key.clone(), id.to_owned());
    match item.known() {
        Some(Known::You {
            text,
            whole,
            skill,
            pictures,
            ..
        }) => {
            let full = shown::whole(chat, &item.id);
            let words = full.map_or(text, |full| &full.text);
            let said = (!words.is_empty())
                .then(|| bubble(s, around, markdown(s, around, words, part(), Look::You)));
            let skill = skill
                .as_ref()
                .map(|name| quiet(s, format!("/{name}")).key("chat-skill"));
            let rest = (whole.is_some() && full.is_none()).then(|| {
                let words = opening(chat, &item.id, "Show all of it");
                link(s, &name, "chat-rest", words, open(&item.id))
            });
            col()
                .w_full()
                .items_end()
                .gap(6.0)
                .children(tiles(s, around, pictures).map(|t| t.justify_end()))
                .children(skill)
                .children(said)
                .children(rest)
        }
        Some(Known::Pi { text, .. }) => markdown(s, around, text, part(), Look::Pi),
        Some(Known::Group(group)) => {
            let opened = chat.group(&item.id);
            let away = opened.is_some_and(|g| g.loading())
                && (s.reconnecting() || around.source.is_none());
            let mut words = group.summary();
            if away {
                words.push_str(" · not on this device");
            }
            let toggle = Event::Group(around.key.clone(), item.id.clone());
            let rows = opened
                .filter(|_| !away)
                .map(|opened| self::opened(s, around, chat, item, opened, i, row));
            col()
                .w_full()
                .child(fold(
                    s,
                    &name,
                    "chat-group",
                    words,
                    opened.is_some(),
                    toggle,
                ))
                .children(rows)
                .children(tiles(s, around, &group.pictures).map(|t| t.pt(GAP)))
        }
        Some(Known::Compacted { .. }) => {
            let whole = chat.whole(&item.id);
            let words = "The conversation was compacted here".to_owned();
            let open = open(&item.id);
            let summary = whole.map(|_| self::rest(s, around, chat, &item.id, part().plain(0)));
            col()
                .w_full()
                .child(fold(
                    s,
                    &name,
                    "chat-compacted",
                    words,
                    whole.is_some(),
                    open,
                ))
                .children(summary)
        }
        Some(Known::Line { text: line, more }) => {
            let words = text(line.clone())
                .key(format!("chat-x-{}", item.id))
                .font(s.chat_font(14.0, 400.0))
                .color(s.chrome.muted)
                .wrap()
                .w_full()
                .text_highlights(part().plain(0));
            let words = selectable(s, words);
            let whole = chat.whole(&item.id);
            let more = (*more == 1).then(|| {
                let words = if whole.is_some() {
                    "Show less"
                } else {
                    "Show more"
                };
                link(s, &name, "chat-more", words.to_owned(), open(&item.id))
            });
            col()
                .w_full()
                .child(words)
                .children(whole.map(|_| self::rest(s, around, chat, &item.id, part().plain(1))))
                .children(more)
        }
        None => match around.source.clone() {
            Some(source) => pressed(
                quiet(s, "Open the terminal to see this").key("chat-unknown"),
                move |s, tx| s.show_chat(&source, false, tx),
            ),
            None => quiet(s, "Open the terminal to see this").key("chat-unknown"),
        },
    }
}

fn opening(chat: &Chat, id: &str, else_: &str) -> String {
    match chat.whole(id) {
        Some(whole) if whole.gone => "It can't be opened any more".into(),
        Some(_) => "Loading…".into(),
        None => else_.into(),
    }
}

/// All of a line, or of what was compacted, once it's here.
fn rest(s: &State, around: &Around, chat: &Chat, id: &str, marks: Vec<TextHighlight>) -> El {
    let Some(full) = shown::whole(chat, id) else {
        return quiet(s, opening(chat, id, "")).key("chat-note");
    };
    let words = full.output.as_ref().unwrap_or(&full.text);
    boxed(s).child(
        el().w_full()
            .px(12.0)
            .pb(8.0)
            .child(output(s, around, id, words, false, marks)),
    )
}

fn boxed(s: &State) -> El {
    col()
        .key("chat-box")
        .w_full()
        .mt(4.0)
        .radius(8.0)
        .border(1.0, s.chrome.border.alpha(0.45))
        .clip_rounded(8.0)
}

fn output(
    s: &State,
    around: &Around,
    id: &str,
    words: &str,
    diff: bool,
    marks: Vec<TextHighlight>,
) -> El {
    let font = TextStyle {
        size: 12.0,
        line_height: 17.0,
        ..around.mono
    };
    let mut spans = Vec::new();
    if diff {
        let mut at = 0;
        for line in words.split_inclusive('\n') {
            let tint = match line.as_bytes().first() {
                Some(b'+') => Some(ADDED),
                Some(b'-') => Some(REMOVED),
                _ => None,
            };
            spans.extend(tint.map(|tint| Span::new(at, at + line.len()).color(hex(tint))));
            at += line.len();
        }
    }
    let words = text(words.to_owned())
        .key(format!("chat-o-{id}"))
        .font(font)
        .color(hex(OUTPUT))
        .spans(spans)
        .wrap()
        .w_full()
        .mt(5.0)
        .text_highlights(marks);
    selectable(s, words)
}

fn opened(
    s: &State,
    around: &Around,
    chat: &Chat,
    item: &Item,
    opened: &chat::Opened,
    i: usize,
    place: &Row<'_>,
) -> El {
    if opened.gone {
        return quiet(s, "It can't be opened any more").key("chat-note");
    }
    if opened.loading() {
        return quiet(s, "Loading…").key("chat-note");
    }
    let name = row_key(place);
    let texts = Words::new(s, around, chat, i, place);
    let mut block = 0;
    let rows = opened.rows.iter().enumerate().map(|(n, row)| {
        let whole = shown::told_whole(chat, row);
        let (line, tool) = shown::headline(&whole);
        let has_output = whole.output.as_ref().is_some_and(|o| !o.is_empty());
        let first = (!line.is_empty()).then(|| {
            block += 1;
            block - 1
        });
        let second = has_output.then(|| {
            block += 1;
            block - 1
        });
        let bold = Span::new(0, tool).weight(700.0).color(hex(LIVE_TITLE));
        let call = row.kind == chat::Row::CALL;
        let head = first.map(|n| {
            let head = text(line)
                .key(format!("chat-x-{}", row.id))
                .font(TextStyle {
                    size: 13.0,
                    line_height: 19.0,
                    ..around.mono
                })
                .color(hex(match row.kind.as_str() {
                    "t" => PI_CODE,
                    "f" => REMOVED,
                    "h" => OUTPUT,
                    _ => TOOL_TEXT,
                }))
                .spans((tool > 0).then_some(bold).into_iter().collect::<Vec<_>>())
                .wrap()
                .w_full()
                .text_highlights(texts.plain(n));
            selectable(s, head)
        });
        let out = second.map(|n| {
            let words = whole.output.as_deref().unwrap_or_default();
            output(s, around, &row.id, words, row.diff == 1, texts.plain(n))
        });
        let state = match (row.running, row.failed) {
            (1.., _) => Some("Running…"),
            (_, 1..) if call => Some("Failed"),
            _ => None,
        };
        let rest = (row.cut() && shown::whole(chat, &row.id).is_none()).then(|| {
            let words = opening(chat, &row.id, "Show all of it");
            let open = Event::Full(around.key.clone(), row.id.clone());
            link(s, &name, "chat-rest", words, open)
        });
        let line = s.chrome.border.alpha(0.25);
        col()
            .key(format!("chat-row-{}", row.id))
            .w_full()
            .px(12.0)
            .py(8.0)
            .border_sides([if n == 0 { 0.0 } else { 1.0 }, 0.0, 0.0, 0.0], line)
            .children(head)
            .children(out)
            .children(state.map(|words| {
                quiet(s, words)
                    .key("chat-state")
                    .font(s.chat_font(12.0, 400.0))
                    .pt(4.0)
            }))
            .children(rest)
            .children(tiles(s, around, &row.pictures).map(|t| t.pt(8.0)))
    });
    let rows: Vec<El> = rows.collect();
    let more = opened.more.then(|| {
        let more = Event::More(around.key.clone(), item.id.clone());
        el().w_full()
            .px(12.0)
            .child(link(s, &name, "chat-more", "Show more".into(), more))
    });
    boxed(s).children(rows).children(more)
}

fn pressed(el: El, f: impl Fn(&mut State, &mut rune::Tx) + 'static) -> El {
    el.focusable(false)
        .preserve_focus_on_press(true)
        .on_press_tx(move |s: &mut State, tx| f(s, tx))
}

fn link(s: &State, row_name: &str, key: &str, words: String, event: Event) -> El {
    let row_name = row_name.to_owned();
    let words = quiet(s, words).color(s.chrome.accent);
    let button = row().key(key).h(28.0).items_center().child(words);
    pressed(button, move |s, tx| {
        s.chat_opens(&row_name, event.clone(), tx)
    })
}

fn fold(s: &State, row_name: &str, key: &str, words: String, open: bool, event: Event) -> El {
    let row_name = row_name.to_owned();
    let chevron = if open { &CHEVRON_DOWN } else { &CHEVRON_RIGHT };
    let button = row()
        .key(key)
        .w_fit()
        .h(28.0)
        .gap(6.0)
        .items_center()
        .label(words.clone())
        .child(quiet(s, words))
        .child(icon(chevron, 13.0).color(s.chrome.muted));
    pressed(button, move |s, tx| {
        s.chat_opens(&row_name, event.clone(), tx)
    })
}

fn bubble(s: &State, around: &Around, body: El) -> El {
    let most = match s.mobile() {
        Some(_) => f32::MAX,
        None => BUBBLE,
    };
    col()
        .key("chat-bubble")
        .max_w((around.width * 0.84).clamp(80.0, most))
        .radius(16.0)
        .px(13.0)
        .py(9.0)
        .fill(s.chrome.raised)
        .child(body)
}

fn tiles(s: &State, around: &Around, pictures: &[Picture]) -> Option<El> {
    if pictures.is_empty() {
        return None;
    }
    let tiles = pictures.iter().map(|picture| {
        let (w, h) = s.chat_tile(picture);
        let tile = el()
            .key(format!("chat-picture-{}", picture.id))
            .size(w, h)
            .label("Picture");
        let tile = match s.chat_image(&around.key, picture) {
            Some(image) => tile.pixels(image.pixels()),
            None => tile.radius(4.0).fill(s.chrome.raised),
        };
        let open = Event::File(around.key.clone(), picture.id.clone());
        pressed(tile, move |s, tx| s.chat_does(open.clone(), tx))
    });
    let tiles = row()
        .key("chat-pictures")
        .w_full()
        .flex_wrap()
        .gap(12.0)
        .children(tiles);
    Some(tiles)
}

/// As "1m 48s".
fn worked(seconds: u64) -> String {
    let time = Duration::from_secs(seconds).as_secs();
    let (h, m, s) = (time / 3600, time / 60 % 60, time % 60);
    match (h, m) {
        (0, 0) => format!("{s}s"),
        (0, _) => format!("{m}m {s}s"),
        _ => format!("{h}h {m}m"),
    }
}

fn now(s: &State, around: &Around, chat: &Chat) -> Option<El> {
    if let (None, crate::state::Status::Down(why)) = (s.mobile(), &s.status) {
        let words = quiet(s, format!("herdr-core unavailable: {why}"));
        return Some(words.key("chat-error").wrap().w_full());
    }
    if let Some(source) = &around.source
        && let Some(asked) = s.chat_asks(source)
    {
        return Some(asks(s, source, asked));
    }
    if let Some(seconds) = s.chat_works(&around.key) {
        let words = format!("Working {}", worked(seconds));
        let words = quiet(s, words).key("chat-working");
        let ring = spinner::ring(s, "chat-ring", 12.0);
        return Some(row().gap(8.0).items_center().child(ring).child(words));
    }
    let error = chat.status()?.error.as_ref()?;
    let words = quiet(s, format!("Pi stopped: {error}"));
    Some(words.key("chat-error").wrap().w_full())
}

fn asks(s: &State, source: &str, asked: &str) -> El {
    // A dialog's title, of which herdr-core has the first line.
    let words = match asked.trim().trim_end_matches(':') {
        "" => "Pi is asking something in its terminal".to_owned(),
        asked => format!("Pi asks in its terminal: {asked}"),
    };
    let button = row()
        .key("chat-to-terminal")
        .h(36.0)
        .gap(7.0)
        .items_center()
        .child(icon(&TERMINAL, 14.0).color(s.chrome.accent))
        .child(quiet(s, "Open the terminal").color(s.chrome.accent));
    let source = source.to_owned();
    col()
        .w_full()
        .child(
            quiet(s, words)
                .key("chat-asks")
                .color(s.chrome.blocked)
                .wrap()
                .w_full(),
        )
        .child(row().child(pressed(button, move |s, tx| {
            s.show_chat(&source, false, tx)
        })))
}

fn round(key: &str, label: &str) -> El {
    el().key(key.to_owned())
        .size(ROUND, ROUND)
        .radius(ROUND / 2.0)
        .center()
        .label(label.to_owned())
}

/// Send, or Stop while Pi works and nothing is written.
fn go(s: &State, key: &Key, written: bool) -> El {
    let c = &s.chrome;
    let key = key.clone();
    if !written && s.chat_works(&key).is_some() {
        let stopping = s.model.chat(&key).is_some_and(Chat::stopping);
        let red = hex(STOP);
        let square = el().size(12.0, 12.0).radius(2.5).fill(red);
        let button = round("chat-stop", "Stop")
            .fill(red.alpha(0.2))
            .opacity(if stopping { 0.5 } else { 1.0 })
            .child(square);
        return pressed(button, move |s, tx| s.chat_stop(&key, tx));
    }
    let fill = if written { c.foreground } else { c.border };
    let button = round("chat-send", "Send")
        .fill(fill)
        .child(icon(&ARROW_UP, 18.0).color(c.canvas));
    pressed(button, move |s, tx| s.chat_send(&key, tx))
}

/// The files that go with the message, each with a way to take it out.
fn chips(s: &State, key: &Key, files: &[Attached]) -> Option<El> {
    let c = &s.chrome;
    let chip = |file: &Attached| {
        let picture = match s.chat_thumb(&file.id) {
            Some(image) => {
                let (w, h) = THUMB;
                el().size(w, h)
                    .radius(3.0)
                    .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
            }
            None => el()
                .size(22.0, 24.0)
                .center()
                .child(icon(&FILE, 14.0).color(c.foreground)),
        };
        let (key, id) = (key.clone(), file.id.clone());
        let out = el()
            .key("chat-file-out")
            .size(26.0, 30.0)
            .center()
            .label(format!("Remove {}", file.name))
            .child(icon(&CLOSE, 12.0).color(c.muted));
        let out = pressed(out, move |s, tx| {
            s.chat_does(Event::Detach(key.clone(), id.clone()), tx)
        });
        row()
            .key(format!("chat-file-{}", file.id))
            .h(30.0)
            .min_w(0.0)
            .pl(4.0)
            .gap(7.0)
            .items_center()
            .radius(6.0)
            .fill(hex(CHIP))
            .child(picture)
            .child(
                text(file.name.clone())
                    .key("name")
                    .font(s.ui_font(12.0, 400.0))
                    .color(c.foreground)
                    .min_w(0.0)
                    .max_w(170.0)
                    .truncate(),
            )
            .child(out)
    };
    (!files.is_empty()).then(|| {
        row()
            .key("chat-files")
            .w_full()
            .flex_wrap()
            .gap(6.0)
            .px(5.0)
            .pt(5.0)
            .pb(3.0)
            .children(files.iter().map(chip))
    })
}

fn message_box(s: &State, pane: Option<&str>, key: &Key, w: f32, up: bool) -> El {
    let c = &s.chrome;
    let here = s.chat_box_in(pane, key);
    let newest = (up && here).then(|| {
        let key = key.clone();
        let button = el()
            .key("chat-newest")
            .pin(None, Some(-46.0), Some(0.0), None)
            .size(36.0, 36.0)
            .radius(18.0)
            .fill(c.raised)
            .border(1.0, c.border)
            .center()
            .label("Newest message")
            .child(icon(&CHEVRON_DOWN, 18.0).color(c.foreground));
        pressed(button, move |s, tx| s.chat_to_newest(&key, tx))
    });
    let draft = s.model.draft(key);
    let none = TextEdit::default();
    let (size, line_height) = sizes(s);
    let font = TextStyle {
        line_height,
        ..s.chat_font(size, 400.0)
    };
    let (edited, wrote, focused) = (key.clone(), key.clone(), key.clone());
    let place = pane.map(str::to_owned);
    let field = text_input(s.chat_box(key).unwrap_or(&none), font)
        .key(field_key(key))
        .label("Message Pi")
        .placeholder("Message Pi", c.muted)
        .color(c.foreground)
        .caret(c.accent, c.accent.alpha(0.4))
        .wrap_anywhere()
        .w_full()
        .on_edit(rune::edit_access(move |s: &mut State| {
            s.chat_edit_box(&edited)
        }))
        .on_input_change(move |s: &mut State, _| s.chat_wrote(&wrote))
        .on_focus_change(move |s: &mut State, gained, tx| {
            s.chat_box_focus(place.as_deref(), &focused, gained, tx)
        });
    let (said, ink) = match draft.text.is_empty() {
        true => ("Message Pi", c.muted),
        false => (draft.text.as_str(), c.foreground),
    };
    let to = pane.map(str::to_owned);
    // One text can't be edited in two places.
    let elsewhere = text(said.to_owned())
        .key("chat-message-elsewhere")
        .font(font)
        .color(ink)
        .truncate()
        .w_full()
        .on_press_tx(move |s: &mut State, tx| s.chat_pressed(to.as_deref(), tx));
    let words = el()
        .key("chat-message")
        .grow(1.0)
        .min_w(0.0)
        .px(3.0)
        .pt(6.0)
        .pb(7.0)
        .child(match here {
            true => auto_grow(field, 1, LINES),
            false => elsewhere,
        });
    let adds = key.clone();
    let add = round("chat-attach", "Attach").child(icon(&PLUS, 20.0).color(c.foreground));
    let line = row()
        .w_full()
        .items_end()
        .gap(5.0)
        .child(pressed(add, move |s, tx| s.chat_share(&adds, tx)))
        .child(words)
        .child(go(s, key, !draft.is_empty()));
    let card = col()
        .key("chat-box-card")
        .w_full()
        .min_h(CARD)
        .px(5.0)
        .py(6.0)
        .radius(20.0)
        .fill(c.raised)
        .border(1.0, c.border)
        .children(chips(s, key, &draft.files))
        .child(line);
    let (edge, bottom) = match s.mobile() {
        Some(_) => (CARD_EDGE, CARD_BOTTOM),
        None => (((w - BOX) / 2.0).max(CARD_EDGE), CARD_BOTTOM + 2.0),
    };
    swipes(s, el().key("chat-card"))
        .w_full()
        .px(edge)
        .pb(bottom)
        .child(el().w_full().child(card).children(newest))
}

/// A message of his that isn't in the conversation yet.
fn outgoing(s: &State, around: &Around, message: &Outgoing, part: Words) -> El {
    let name = format!("chat-sent-{}", message.id);
    let said = (!message.text.trim().is_empty()).then(|| {
        let words = markdown(s, around, &message.text, part, Look::You);
        bubble(s, around, words)
    });
    let note = |words: String| {
        quiet(s, words)
            .key("chat-note")
            .font(s.chat_font(12.0, 400.0))
            .truncate()
    };
    let files = message.files.iter().map(|file| {
        row()
            .key(format!("chat-sent-{}", file.id))
            .min_w(0.0)
            .gap(6.0)
            .items_center()
            .child(icon(&FILE, 13.0).color(s.chrome.muted))
            .child(note(file.name.clone()).min_w(0.0))
    });
    let (key, id) = (around.key.clone(), message.id.clone());
    let button = |which: &str, words: &str, act: Act| {
        let words = quiet(s, words)
            .font(s.chat_font(13.0, 500.0))
            .color(s.chrome.accent);
        let button = row()
            .key(which.to_owned())
            .h(30.0)
            .items_center()
            .child(words);
        pressed(button, move |s, tx| act(s, tx))
    };
    let (state, buttons): (Option<String>, Vec<El>) = match &message.how {
        How::Waiting => (Some("waiting to send".into()), Vec::new()),
        How::Sending(since) => {
            let slow = s.chat_slow(*since);
            (slow.then(|| "waiting to send".into()), Vec::new())
        }
        How::Uploading(file) => {
            let named = message.files.iter().find(|f| f.id == *file);
            let named = named.map_or("a file", |f| f.name.as_str());
            let far = s.chat_progress(file);
            let far = far.map_or(String::new(), |far| format!(", {far}"));
            let stop: Act = Box::new(move |s, tx| s.chat_take_back(&key, &id, &key, tx));
            (
                Some(format!("sending {named}{far}")),
                vec![button("chat-sent-stop", "Stop", stop)],
            )
        }
        How::Queued => (Some("waiting for Pi".into()), Vec::new()),
        How::Held => (None, Vec::new()),
        How::Elsewhere {
            from,
            closed,
            tried,
        } => {
            let with = |act: fn(&mut State, &Key, &str, &Key, &mut rune::Tx)| -> Act {
                let (from, key, id) = (from.clone(), key.clone(), id.clone());
                Box::new(move |s, tx| act(s, &from, &id, &key, tx))
            };
            let here = with(|s, from, id, to, tx| {
                let (key, id, to) = (from.clone(), id.to_owned(), to.clone());
                s.chat_does(Event::SendHere { key, id, to }, tx)
            });
            let edit = with(|s, from, id, to, tx| s.chat_take_back(from, id, to, tx));
            let drop = with(|s, from, id, _, tx| {
                s.chat_does(Event::Forget(from.clone(), id.to_owned()), tx)
            });
            let sent = match tried {
                true => "may not have been sent",
                false => "not sent",
            };
            let why = match closed {
                true => "its session closed",
                false => "another session was here",
            };
            let mut buttons = vec![
                button("chat-sent-here", "Send it here", here),
                button("chat-sent-edit", "Edit", edit),
                button("chat-sent-drop", "Delete", drop),
            ];
            // It goes in once: if Pi has it, a copy would be a second.
            buttons.drain(..if *tried { 2 } else { 0 });
            (Some(format!("{sent}: {why}")), buttons)
        }
    };
    let buttons =
        (!buttons.is_empty()).then(|| row().key(name).gap(16.0).justify_end().children(buttons));
    let words = col()
        .w_full()
        .items_end()
        .gap(4.0)
        .opacity(0.7)
        .children(files)
        .children(said)
        .children(state.map(note));
    col().w_full().items_end().child(words).children(buttons)
}

type Act = Box<dyn Fn(&mut State, &mut rune::Tx)>;

/// A stretch of a text to draw differently, or only to find on screen by its key.
struct Mark {
    range: Range<usize>,
    bg: Color,
    fg: Option<Color>,
    key: Option<String>,
}

impl Mark {
    fn find(range: Range<usize>, key: impl Into<String>) -> Mark {
        Mark {
            range,
            bg: Color::TRANSPARENT,
            fg: None,
            key: Some(key.into()),
        }
    }
}

/// A row's texts, with what's selected of them.
struct Words {
    name: String,
    texts: Vec<Block>,
    taken: Vec<(usize, Range<usize>)>,
    ends: [Option<(usize, usize)>; 2],
    marks: (Color, Option<Color>),
}

fn selection_color(s: &State) -> (Color, Option<Color>) {
    match s.look.selection_background {
        Some(bg) => (color(bg), s.look.selection_foreground.map(color)),
        None => (s.chrome.accent.alpha(0.4), None),
    }
}

impl Words {
    fn new(s: &State, around: &Around, chat: &Chat, i: usize, row: &Row<'_>) -> Words {
        let name = row_key(row);
        let texts = blocks(chat, row);
        let selected = s.chat_selected(&around.key);
        let taken = selected.as_ref().map(|all| all.of(i, &texts));
        let touch = s.chat_touch(&around.key);
        let end = |spot: &shown::Spot| (spot.row == name).then_some((spot.block, spot.byte));
        let ends = [
            touch.and_then(|t| end(&t.start)),
            touch.and_then(|t| end(&t.end)),
        ];
        Words {
            name,
            texts,
            taken: taken.unwrap_or_default(),
            ends,
            marks: selection_color(s),
        }
    }

    fn marked(&self, block: usize) -> Vec<Mark> {
        let Some(text) = self.texts.get(block).map(|b| b.text.as_str()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if !text.is_empty() {
            out.push(Mark::find(0..text.len(), block_key(&self.name, block)));
        }
        let (bg, fg) = self.marks;
        let taken = self.taken.iter().filter(|(n, _)| *n == block);
        out.extend(taken.map(|(_, range)| Mark {
            range: range.clone(),
            bg,
            fg,
            key: None,
        }));
        let here = |end: Option<(usize, usize)>| {
            let (_, at) = end.filter(|(n, at)| *n == block && text.is_char_boundary(*at))?;
            Some(at)
        };
        let [start, end] = self.ends.map(here);
        let first = start.map(|at| Mark::find(at..shown::next(text, at), TOUCH_START));
        let last = end.map(|at| Mark::find(shown::before(text, at)..at, TOUCH_END));
        let ends = first.into_iter().chain(last);
        out.extend(ends.filter(|mark| !mark.range.is_empty()));
        out
    }

    fn plain(&self, block: usize) -> Vec<TextHighlight> {
        let drawn = |mark: Mark| {
            let mut drawn = TextHighlight::new(mark.range, mark.bg)
                .radius(0.0)
                .pad(0.0)
                .vpad(0.0);
            if let Some(fg) = mark.fg {
                drawn = drawn.color(fg);
            }
            match mark.key {
                Some(key) => drawn.key(key),
                None => drawn,
            }
        };
        self.marked(block).into_iter().map(drawn).collect()
    }

    fn markdown(&self, source: &str) -> Vec<(Vec<Range<usize>>, Highlight)> {
        let rendered = Rendered::new(source);
        let mut out = Vec::new();
        for block in 0..self.texts.len() {
            for mark in self.marked(block) {
                let ranges = rendered.source_ranges(source, block, mark.range);
                if ranges.is_empty() {
                    continue;
                }
                let mut drawn = Highlight::new().bg(mark.bg).radius(0.0).pad(0.0).vpad(0.0);
                if let Some(fg) = mark.fg {
                    drawn = drawn.fg(fg);
                }
                if let Some(key) = mark.key {
                    drawn = drawn.key(key);
                }
                out.push((ranges, drawn));
            }
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    You,
    Pi,
    Live,
}

/// With the block that says more is coming, where it can't end up in code.
fn growing(source: &str) -> Option<String> {
    let last = source.lines().last()?.trim();
    let fences = source.lines().filter(|l| l.trim_start().starts_with("```"));
    let plain = !last.is_empty()
        && !["|", "```", "~~~", "$$"]
            .iter()
            .any(|m| last.starts_with(m));
    (plain && fences.count() % 2 == 0).then(|| format!("{} ▌", source.trim_end()))
}

fn markdown(s: &State, around: &Around, source: &str, words: Words, look: Look) -> El {
    let marks = words.markdown(source);
    let version = (
        source.to_owned(),
        look,
        around.source.clone(),
        s.chats.looks,
        (words.taken.clone(), words.ends),
        (around.width.to_bits(), around.mono.size.to_bits()),
    );
    let from = around.source.clone();
    let pane = around.pane.as_deref().unwrap_or_default();
    let id = format!(
        "chat-markdown-{pane}-{}-{}",
        self::id(&around.key),
        words.name
    );
    memo(id, version, || {
        let drawn = match look {
            Look::Live => growing(source).unwrap_or_else(|| source.to_owned()),
            _ => source.to_owned(),
        };
        Markdown::new(drawn)
            .link_menu(false)
            .hard_breaks(look == Look::You)
            .wrap_anywhere(true)
            .scroll_wide(true)
            .selectable(s.mobile().is_none())
            .on_link_tx(move |s: &mut State, url, tx| s.chat_link(from.as_deref(), url, tx))
            .highlights(marks)
            .render(&style(s, around))
            // One with the other messages.
            .selection_group(false)
    })
}

fn style(s: &State, around: &Around) -> MarkdownStyle {
    let c = &s.chrome;
    let font = |size: f32, line: f32, weight: f32| TextStyle {
        line_height: line,
        ..s.chat_font(size, weight)
    };
    let (size, line) = sizes(s);
    let code = TextStyle {
        size: 13.0,
        line_height: 19.0,
        ..around.mono
    };
    MarkdownStyle::neutral(true)
        .text(c.foreground)
        .muted(c.muted)
        .link(c.accent)
        .body_font(font(size, line, 400.0))
        .heading_font(1, font(18.0, 24.0, 700.0))
        .heading_font(2, font(16.0, 22.0, 700.0))
        .heading_font(3, font(size, line, 700.0))
        .strong_weight(700.0)
        .strong_color(hex(LIVE_TITLE))
        .inline_code_font(0.9, around.mono.weight)
        .inline_code_bg(Color::TRANSPARENT)
        .inline_code_pad(0.0)
        .inline_code_text(hex(PI_CODE))
        .code_block_font(code)
        .code_block(c.raised.alpha(0.5), c.border.alpha(0.45))
        .code_block_radius(8.0)
        .code_block_padding(12.0, 8.0)
        .plain_code_text(hex(TOOL_TEXT))
        .paragraph_margin(0.0, 10.0)
        .heading_margin(1, 14.0, 8.0)
        .heading_margin(2, 14.0, 8.0)
        .heading_margin(3, 10.0, 6.0)
        .list(16.0, 4.0)
        .list_margin(4.0, 10.0)
        .code_margin(4.0, 10.0)
        .table_margin(4.0, 10.0)
        .rule(c.border)
        .quote_rule(c.border)
        .selection(selection_color(s).0)
}

fn selection(s: &State, key: &Key, w: f32, cx: &Cx<State>) -> Option<El> {
    let touch = s.chat_touch(key)?;
    let selected = s.chat_selected(key)?;
    let talk = cx.window_layout("chat-talk")?;
    let seen = s.chat_rows_seen(key);
    let at = |name: &str| {
        cx.window_layout(name)
            .map(|r| (r[0] - talk[0], r[1] - talk[1], r[2], r[3]))
    };
    let away = |above: bool| match above {
        true => (0.0, -200.0),
        false => (w, talk[3] + 200.0),
    };
    let found = (at(TOUCH_START), at(TOUCH_END));
    let height = found.0.or(found.1).map_or(21.0, |r| r.3);
    let start = found
        .0
        .map_or_else(|| away(selected.starts_before(seen.start)), |r| (r.0, r.1));
    let end = found.1.map_or_else(
        || away(!selected.ends_after(seen.end.saturating_sub(1))),
        |r| (r.0 + r.2, r.1),
    );
    let ends = Ends { start, end, height };
    let tip = move |which| {
        let (x, y) = match which {
            Handle::Start => (start.0 + 1.0, start.1),
            Handle::End => (end.0 - 1.0, end.1),
        };
        (x + talk[0], y + talk[1] + height / 2.0)
    };
    let (dragged, edited) = (key.clone(), key.clone());
    let layer = crate::mobile::view::edit_layer(
        s,
        Some(ends),
        touch.held(),
        w,
        move |s: &mut State, which, d, tx| s.chat_handle_drag(&dragged, which, tip(which), d, tx),
        &[
            ("mobile-edit-copy", "Copy", Edit::Copy),
            ("mobile-edit-all", "Select All", Edit::SelectAll),
        ],
        move |s: &mut State, edit, tx| s.chat_edit(&edited, edit, tx),
    );
    Some(
        el().key("chat-selection")
            .absolute(0.0, 0.0)
            .size(w, talk[3])
            .clip_soft(0.0)
            .child(layer),
    )
}

/// The two-part switch, for the terminal in use when it can be read as a chat.
pub fn switch(s: &State) -> Option<El> {
    const PART: (f32, f32) = (32.0, 25.0);
    const ROOM: f32 = 2.0;
    let pane = s.model.focused_pane()?;
    let address = s.model.world().address_of(&pane)?;
    s.model.chat_offered(address)?;
    let chat = s.chat_in(&pane).is_some();
    let c = &s.chrome;
    let part = |key: &str, label: &str, glyph, on: bool, to_chat: bool| {
        let address = address.to_owned();
        let face = el()
            .size(PART.0, PART.1)
            .radius(6.0)
            .center()
            .fill(if on { hex(PART_ON) } else { Color::TRANSPARENT })
            .child(icon(glyph, 15.0).color(if on { hex(LIVE_TITLE) } else { c.muted }));
        let button = el()
            .key(key.to_owned())
            .h_full()
            .center()
            .label(label.to_owned())
            .child(face);
        pressed(button, move |s, tx| s.show_chat(&address, to_chat, tx))
    };
    let back = el()
        .key("chat-switch-back")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(7.0)
        .fill(c.raised);
    Some(
        row()
            .key("chat-switch")
            .h(super::tabs::PILL)
            .px(ROOM)
            .items_center()
            .child(back)
            .child(part("chat-switch-chat", "Chat", &CHAT, chat, true))
            .child(part(
                "chat-switch-terminal",
                "Terminal",
                &TERMINAL,
                !chat,
                false,
            )),
    )
}

/// The saved sessions, in the Agents list while no machine has connected.
pub fn away(s: &State) -> Vec<El> {
    let c = &s.chrome;
    let on = s.chat_away().map(|k| &k.key);
    let row = |known: &Saved| {
        let on = on == Some(&known.key);
        let known = known.clone();
        let accent = if on { c.working } else { Color::TRANSPARENT };
        let name = text(known.name.clone())
            .key("title")
            .font(s.ui_font(14.5, 400.0))
            .color(if on { hex(LIVE_TITLE) } else { c.foreground })
            .truncate();
        el().key(format!("chat-saved-{}", id(&known.key)))
            .w_full()
            .h(38.0)
            .px(8.0)
            .center()
            .radius(8.0)
            .border(1.0, accent.alpha(if on { 0.45 } else { 0.0 }))
            .fill(accent.alpha(if on { 0.07 } else { 0.0 }))
            .on_press_tx(move |s: &mut State, tx| s.read_chat_away(&known, tx))
            .child(name.w_full())
    };
    s.chats_away().iter().map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_pi_has_worked_reads_as_pi_writes_it() {
        assert_eq!(worked(8), "8s");
        assert_eq!(worked(108), "1m 48s");
        assert_eq!(worked(3600 + 62), "1h 1m");
    }

    #[test]
    fn what_scrolls_sideways_keeps_a_sideways_finger() {
        assert!(wide("Look:\n\n```sh\nls\n```"));
        assert!(wide("| a | b |"));
        assert!(!wide("Use `a | b` here."));
    }

    #[test]
    fn a_growing_reply_ends_with_a_cursor_outside_code() {
        assert_eq!(growing("It now shows").unwrap(), "It now shows ▌");
        assert_eq!(growing("So:\n```sh\nls -l"), None);
        assert_eq!(growing("```sh\nls\n```"), None);
        assert_eq!(growing(""), None);
    }
}
