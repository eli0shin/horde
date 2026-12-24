use std::ops::Range;
use std::rc::Rc;

use model::agents::duration;
use model::copy_mode::{Buffer, Vim};
use model::questions::{Asking, Context, Key, Leaving};
use model::{Action, PopupAction};
use rune::text::TextHighlight;
use rune::{
    Color, Cx, El, ScrollSpec, TextStyle, auto_grow, col, el, hairline, row, text, text_input,
};
use rune_kit::markdown::{Highlight, Markdown, MarkdownStyle};

use crate::State;
use crate::mobile::{Edit, Handle};
use crate::state::reader::{Laid, Part, Spot};
use crate::view::overlay::{self, Place};
use crate::view::sidebar::{a, hex, program_pic};
use crate::view::terminal::font::Face;
use crate::view::terminal::look::color;
use crate::view::wheel::{self, Axis};

const OFFSET: f32 = 40.0;
const WIDTH: f32 = 1056.0;

pub fn place(s: &State, cx: &Cx<State>) -> (Place, f32) {
    if s.mobile().is_none() {
        let (_, vh) = s.view_size();
        let place = Place::Top {
            offset: OFFSET,
            width: WIDTH,
            height: (vh - 2.0 * OFFSET).max(120.0),
        };
        return (place, 0.0);
    }
    let [top, right, _, left] = cx.safe_area();
    let below = crate::mobile::view::below(s, cx);
    let (vw, vh) = s.view_size();
    let place = Place::Fill {
        x: left,
        y: top,
        width: (vw - left - right).max(200.0),
        height: (vh - top - below).max(120.0),
    };
    let key_bar = if crate::mobile::view::bar_shown(s) {
        below
    } else {
        0.0
    };
    (place, key_bar)
}

pub const ROWS: &str = "question-rows";
pub const CONTEXT: &str = "question-context";
pub const COPY_CURSOR: &str = "question-copy-cursor";
const LIST_H: f32 = 230.0;
const TOUCH_ROWS: usize = 2;
const GROUP_PT: f32 = 10.0;
const GROUP_PB: f32 = 6.0;
const GROUP_PIC: f32 = 16.0;
const WITHDRAWN: &str = "#E58A7A";
const PI_CODE: &str = "#A798D7";
const PI_CODE_BLOCK: &str = "#68B78D";

pub fn row_key(key: &Key) -> String {
    let machine = key.machine.as_deref().unwrap_or("");
    format!("qr-{machine}-{}-{}", key.store, key.id).replace('/', ":")
}

fn age(asked_ms: u64) -> String {
    duration(crate::state::wall_ms().saturating_sub(asked_ms))
}

pub fn view(s: &State, cx: &Cx<State>) -> El {
    let questions = s.model.questions();
    let listed = questions.listed();
    let face = s.face(cx.env().scale);
    let title = overlay::title(
        s,
        "questions-title",
        "Questions",
        Some(overlay::note(s, format!("{} open · Esc", listed.len())).key("questions-count")),
    );
    let body = col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .child(el().w_full().px(18.0).pt(16.0).pb(6.0).child(title))
        .child(list(s, &listed, face.style(), cx))
        .child(hairline(s.chrome.border).mt(6.0))
        .child(reader(s, &face, cx));
    match s.mobile() {
        Some(_) => body
            .on_press(|_: &mut State| {})
            .preserve_focus_on_press(true),
        None => body,
    }
}

fn list(s: &State, listed: &[&Asking], terminal: TextStyle, cx: &Cx<State>) -> El {
    let c = &s.chrome;
    let questions = s.model.questions();
    let selected = questions
        .shown()
        .filter(|_| questions.held().is_none())
        .map(|a| a.key.clone());
    let name_font = s.ui_font(12.0, 400.0);
    let group_h = name_font.line_height.max(GROUP_PIC) + GROUP_PT + GROUP_PB;
    let row_h = terminal.line_height.max(22.0) + 16.0;
    let mut places: Vec<El> = Vec::new();
    let mut group: Option<&str> = None;
    let mut touch_h = 0.0;
    for (i, asking) in listed.iter().enumerate() {
        let touch = i < TOUCH_ROWS;
        if touch {
            touch_h += row_h;
        }
        if group != Some(asking.address.as_str()) {
            group = Some(asking.address.as_str());
            if touch {
                touch_h += group_h;
            }
            places.push(
                row()
                    .key(format!("qg-{}", asking.address.replace('/', ":")))
                    .w_full()
                    .px(14.0)
                    .pt(GROUP_PT)
                    .pb(GROUP_PB)
                    .gap(8.0)
                    .items_center()
                    .children(program_pic(s, &asking.address, GROUP_PIC, cx))
                    .child(
                        text(asking.name.clone())
                            .key("name")
                            .font(name_font)
                            .color(c.dim)
                            .min_w(0.0)
                            .truncate(),
                    ),
            );
        }
        let on = selected.as_ref() == Some(&asking.key);
        let draft = questions.has_draft(&asking.key).then(|| {
            text("draft")
                .key("draft")
                .font(s.ui_font(11.5, 400.0))
                .color(c.blocked)
        });
        let target = asking.key.clone();
        places.push(
            row()
                .key(row_key(&asking.key))
                .h(row_h)
                .mx(6.0)
                .px(12.0)
                .gap(10.0)
                .items_center()
                .radius(6.0)
                .fill(if on { c.hover } else { Color::TRANSPARENT })
                .hover(Color::WHITE.alpha(0.04))
                .cursor(rune::Cursor::Pointer)
                .on_press_tx(move |s: &mut State, tx| {
                    s.act(Action::OpenQuestion(target.clone()), tx)
                })
                .child(el().size(8.0, 8.0).radius(4.0).fill(c.blocked))
                .child(
                    text(asking.question.clone())
                        .key("question")
                        .font(terminal)
                        .color(c.foreground)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .children(draft)
                .child(
                    text(age(asking.asked_ms))
                        .key("age")
                        .font(s.ui_font(11.5, 400.0))
                        .color(c.dim),
                ),
        );
    }
    let rows = col()
        .key(ROWS)
        .w_full()
        .max_h(match s.mobile() {
            Some(_) => touch_h,
            None => LIST_H,
        })
        .scroll(ScrollSpec::default())
        .children(places);
    wheel::notches_at_once(rows, ROWS, Axis::Y, s)
}

fn markdown_style(s: &State, face: &Face) -> MarkdownStyle {
    let c = &s.chrome;
    let terminal = face.style();
    let (cell_w, line) = face.cell_pt();
    let bold = TextStyle {
        weight: 700.0,
        ..terminal
    };
    MarkdownStyle::neutral(true)
        .text(c.foreground)
        .muted(c.dim)
        .link(c.accent)
        .body_font(terminal)
        .heading_font(1, bold)
        .heading_font(2, bold)
        .heading_font(3, bold)
        .strong_weight(bold.weight)
        .strong_color(hex(crate::view::sidebar::LIVE_TITLE))
        .inline_code_font(1.0, terminal.weight)
        .inline_code_bg(Color::TRANSPARENT)
        .inline_code_pad(0.0)
        .inline_code_text(hex(PI_CODE))
        .code_block_font(terminal)
        .code_block(Color::TRANSPARENT, Color::TRANSPARENT)
        .code_block_padding(2.0 * cell_w, 0.0)
        .plain_code_text(hex(PI_CODE_BLOCK))
        .paragraph_margin(0.0, line)
        .code_margin(0.0, line)
        .rule(c.border)
        .quote_rule(c.border)
        .selection(selection(s).0)
}

fn selection(s: &State) -> (Color, Option<Color>) {
    match s.look.selection_background {
        Some(bg) => (color(bg), s.look.selection_foreground.map(color)),
        None => (s.chrome.foreground, Some(s.chrome.popover)),
    }
}

fn cursor(s: &State) -> (Color, Color) {
    (
        s.look.cursor.map_or(s.chrome.foreground, color),
        s.look.cursor_text.map_or(s.chrome.popover, color),
    )
}

#[derive(Default)]
struct Marks {
    context: Vec<(Vec<Range<usize>>, Highlight)>,
    question: Vec<TextHighlight>,
    spots: Vec<Part>,
}

const TOUCH_START: &str = "question-touch-start";
const TOUCH_END: &str = "question-touch-end";

fn spot_key(part: Part) -> String {
    match part {
        Part::Context(block) => format!("question-spot-{block}"),
        Part::Question => "question-spot-q".into(),
    }
}

fn marks(s: &State) -> Marks {
    let mut marks = Marks::default();
    let copying = s
        .model
        .mode()
        .popup()
        .and_then(|p| p.copying())
        .and(s.reader_copy.as_ref());
    let touch = s.reader_touch();
    let Some((key, page)) = s.reader_page() else {
        return marks;
    };
    let mut mark = |part: Part,
                    bytes: Range<usize>,
                    (bg, fg): (Color, Option<Color>),
                    key: Option<String>| match part {
        Part::Context(block) => {
            let source = page.source(block, bytes);
            if source.is_empty() {
                return;
            }
            let mut mark = Highlight::new().bg(bg).radius(0.0).pad(0.0).vpad(0.0);
            if let Some(fg) = fg {
                mark = mark.fg(fg);
            }
            if let Some(key) = key {
                mark = mark.key(key);
            }
            marks.context.push((source, mark));
        }
        Part::Question => {
            let mut mark = TextHighlight::new(bytes, bg).radius(0.0).pad(0.0).vpad(0.0);
            if let Some(fg) = fg {
                mark = mark.color(fg);
            }
            if let Some(key) = key {
                mark = mark.key(key);
            }
            marks.question.push(mark);
        }
    };
    let none = (Color::TRANSPARENT, None);
    for (part, bytes) in page.parts() {
        mark(part, bytes, none, Some(spot_key(part)));
    }
    if let Some(copying) = copying.filter(|c| c.key == key) {
        let session = &copying.session;
        if let Some(range) = session.selection(page.cols()) {
            for (part, bytes) in page.spans(range) {
                mark(part, bytes, selection(s), None);
            }
        }
        if let Some((part, bytes)) = page.cell(session.cursor) {
            let (bg, fg) = cursor(s);
            mark(part, bytes, (bg, Some(fg)), Some(COPY_CURSOR.into()));
        }
    }
    if let Some(touch) = touch {
        let range = touch.range();
        for (part, bytes) in page.spans(range) {
            mark(part, bytes, selection(s), None);
        }
        for (at, key) in [(range.start, TOUCH_START), (range.end, TOUCH_END)] {
            if let Some((part, bytes)) = page.cell(at) {
                mark(part, bytes, none, Some(key.into()));
            }
        }
    }
    marks.spots = page.parts().into_iter().map(|(part, _)| part).collect();
    marks
}

fn touch_layer(s: &State, spots: &Rc<Vec<Spot>>, cx: &Cx<State>) -> Option<El> {
    s.reader_touch()?;
    let reader = cx.window_layout("reader")?;
    let at = |key: &str| {
        cx.window_layout(key)
            .map(|r| [r[0] - reader[0], r[1] - reader[1], r[2], r[3]])
    };
    let ends = match (at(TOUCH_START), at(TOUCH_END)) {
        (Some(a), Some(b)) => Some(crate::mobile::Ends {
            start: (a[0], a[1]),
            end: (b[0] + b[2], b[1]),
            height: b[3],
        }),
        _ => None,
    };
    let tips = ends.map(|e| {
        let mid = e.height / 2.0;
        (
            (e.start.0 + reader[0] + 1.0, e.start.1 + reader[1] + mid),
            (e.end.0 + reader[0] - 1.0, e.end.1 + reader[1] + mid),
        )
    });
    let spots = spots.clone();
    let drag = move |s: &mut State, which: Handle, d: &rune::Drag, _: &mut rune::Tx| {
        let Some((start, end)) = tips else {
            return;
        };
        let tip = if which == Handle::Start { start } else { end };
        s.reader_handle_drag(&spots, which, tip, d);
    };
    let edit = |s: &mut State, edit, tx: &mut rune::Tx| s.reader_edit(edit, tx);
    Some(crate::mobile::view::edit_layer(
        s,
        ends,
        reader[2],
        drag,
        &[
            ("mobile-edit-copy", "Copy", Edit::Copy),
            ("mobile-edit-all", "Select All", Edit::SelectAll),
        ],
        edit,
    ))
}

fn copy_hints(s: &State, vim: &Vim) -> Vec<El> {
    let c = &s.chrome;
    let small = s.ui_font(11.5, 400.0);
    let visual = vim.visual();
    let message = s.reader_copy.as_ref().and_then(|r| r.message.clone());
    let (middle, ink) = match (vim.prompt(), message) {
        (Some(prompt), _) => {
            let slash = if prompt.backward { '?' } else { '/' };
            (format!("{slash}{}\u{258f}", prompt.query), c.foreground)
        }
        (None, Some(message)) => (message, c.blocked),
        (None, None) => (crate::view::copy::hint(visual).to_owned(), c.dim),
    };
    let typed = (!vim.typed().is_empty()).then(|| {
        text(vim.typed().to_owned())
            .key("copy-typed")
            .font(s.ui_font(11.5, 600.0))
            .color(c.foreground)
    });
    let mut hints = vec![
        text(crate::view::copy::mode_name(visual))
            .key("copy-mode-name")
            .font(s.ui_font(11.5, 600.0))
            .color(if visual.is_some() {
                c.working
            } else {
                c.accent
            }),
        text(middle).key("copy-hint").font(small).color(ink),
    ];
    hints.extend(typed);
    hints
}

fn reader(s: &State, face: &Face, cx: &Cx<State>) -> El {
    let c = &s.chrome;
    let terminal = face.style();
    let questions = s.model.questions();
    let note = |words: String| text(words).font(terminal).color(c.dim);
    let Some(asking) = questions.shown() else {
        return note("No questions are waiting on you.".into())
            .key("questions-empty")
            .padding(18.0);
    };
    let withdrawn = match questions.held().map(|h| &h.leaving) {
        Some(Leaving::Withdrawn(reason)) => Some(reason.clone()),
        _ => None,
    };
    let small = s.ui_font(11.5, 400.0);
    let meta = if withdrawn.is_some() {
        asking.name.clone()
    } else {
        format!("{} · {}", asking.name, age(asking.asked_ms))
    };
    let copying = s.model.mode().popup().and_then(|p| p.copying());
    let mobile = s.mobile().is_some();
    let marks = marks(s);
    let spots: Rc<Vec<Spot>> = Rc::new(
        marks
            .spots
            .iter()
            .filter_map(|&part| {
                let rect = cx.layout(&spot_key(part))?;
                Some(Spot { part, rect })
            })
            .collect(),
    );
    let laid = Laid {
        viewport: cx.layout(CONTEXT),
        spots: spots.to_vec(),
    };
    if *s.reader_laid.borrow() != laid {
        *s.reader_laid.borrow_mut() = laid;
    }
    let body = match questions.context(&asking.key) {
        Context::Text(context) => Markdown::new(context)
            .selectable(true)
            .highlights(marks.context)
            .render(&markdown_style(s, face))
            .selection_group(false)
            .key("context"),
        Context::Loading => note("Loading the context…".into()).key("context-loading"),
        Context::Missing(why) => note(format!("No context: {why}")).key("context-missing"),
    };
    let context = col()
        .key(CONTEXT)
        .w_full()
        .min_h(0.0)
        .shrink()
        .px(18.0)
        .pt(12.0)
        .pb(4.0)
        .scroll(ScrollSpec::default())
        .opacity(if withdrawn.is_some() { 0.55 } else { 1.0 })
        .child(body);
    let context = wheel::notches_at_once(context, CONTEXT, Axis::Y, s);
    let question = withdrawn.as_ref().map(|_| {
        let line = asking.question.clone();
        let end = line.len();
        text(line)
            .key("withdrawn-question")
            .font(terminal)
            .color(c.dim)
            .strike(0, end, Some(c.dim))
            .selectable(true)
            .selection_color(selection(s).0)
            .text_highlights(marks.question)
            .wrap()
            .w_full()
            .px(18.0)
            .pt(8.0)
    });
    let reason = withdrawn.as_ref().map(|why| {
        text(format!("Withdrawn: {why}"))
            .key("withdrawn")
            .font(terminal)
            .color(hex(WITHDRAWN))
            .wrap()
            .w_full()
            .px(14.0)
            .pt(8.0)
    });
    let field = text_input(&s.answer, terminal)
        .key(overlay::FIELD)
        .label("Answer")
        .placeholder("Answer…", c.dim)
        .color(hex(crate::view::sidebar::LIVE_TITLE))
        .w_full()
        .read_only(withdrawn.is_some())
        .on_edit(|s: &mut State| &mut s.answer)
        .on_input_change(|s: &mut State, tx| {
            let text = s.answer.text.clone();
            s.act(Action::Popup(PopupAction::Query(text)), tx);
        });
    let field = el()
        .key("answer")
        .grow(1.0)
        .min_w(0.0)
        .px(10.0)
        .py(8.0)
        .radius(8.0)
        .border(
            1.0,
            if withdrawn.is_some() {
                a(c.border, 0xB3)
            } else {
                c.input
            },
        )
        .opacity(if withdrawn.is_some() { 0.7 } else { 1.0 })
        .child(auto_grow(field, 1, 8));
    let field = row().w_full().px(14.0).pt(8.0).child(field);
    let hint = |keys: &str, what: &str| {
        row()
            .gap(4.0)
            .child(text(keys.to_owned()).font(small).color(c.foreground))
            .child(text(what.to_owned()).font(small).color(c.dim))
    };
    let hints: Vec<El> = if let Some(vim) = copying {
        copy_hints(s, vim)
    } else if withdrawn.is_some() {
        let more = !questions.listed().is_empty();
        let mut hints = vec![text("your draft wasn't sent").font(small).color(c.dim)];
        if more {
            hints.push(hint("ctrl-j", "next question"));
        }
        hints.push(hint("esc", "close"));
        hints
    } else {
        vec![
            hint("enter", "send"),
            hint("shift-enter", "new line"),
            hint("ctrl-j/ctrl-k", "question"),
            hint("ctrl-u/ctrl-d", "scroll"),
            hint("ctrl-x", "clear"),
            hint("esc", "close, keeps the draft"),
        ]
    };
    let touch = if mobile {
        touch_layer(s, &spots, cx)
    } else {
        None
    };
    let reader = col()
        .key("reader")
        .selection_group(true)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut State| s.reader_tap())
        .on_selection_change(|s: &mut State, change, tx| s.reader_selected(change, tx));
    let reader = if mobile {
        let spots = spots.clone();
        reader.on_secondary_press_local(move |s: &mut State, p, tx| {
            s.reader_long_press(&spots, p, tx)
        })
    } else {
        reader
    };
    reader
        .w_full()
        .min_h(0.0)
        .shrink()
        .child(
            text(meta)
                .key("meta")
                .font(small)
                .color(c.dim)
                .px(18.0)
                .pt(10.0),
        )
        .child(context)
        .children(question)
        .children(reason)
        .child(field)
        .child(
            row()
                .key("hints")
                .w_full()
                .px(16.0)
                .pt(8.0)
                .pb(12.0)
                .gap(14.0)
                .flex_wrap()
                .children(hints),
        )
        .children(touch)
}
