use model::agents::duration;
use model::questions::{Asking, Context, Key, Leaving};
use model::{Action, PopupAction};
use rune::{
    Color, Cx, El, ScrollSpec, TextStyle, auto_grow, col, el, hairline, row, text, text_input,
};
use rune_kit::markdown::{Markdown, MarkdownStyle};

use crate::State;
use crate::view::overlay::{self, Place};
use crate::view::sidebar::{a, hex, program_pic};
use crate::view::terminal::font::Face;
use crate::view::wheel::{self, Axis};

pub const PLACE: Place = Place::Top {
    offset: 40.0,
    width: 880.0,
    height: 0.9,
};

pub fn place(s: &State, cx: &Cx<State>) -> (Place, f32) {
    if s.ios().is_none() {
        return (PLACE, 0.0);
    }
    let [top, right, _, left] = cx.safe_area();
    let below = crate::ios::view::below(s, cx);
    let (vw, vh) = s.view_size();
    let place = Place::Fill {
        x: left,
        y: top,
        width: (vw - left - right).max(200.0),
        height: (vh - top - below).max(120.0),
    };
    let key_bar = if crate::ios::view::bar_shown(s) {
        below
    } else {
        0.0
    };
    (place, key_bar)
}

pub const ROWS: &str = "question-rows";
pub const CONTEXT: &str = "question-context";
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
        .child(reader(s, &face));
    match s.ios() {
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
        .max_h(match s.ios() {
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
}

fn reader(s: &State, face: &Face) -> El {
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
    let body = match questions.context(&asking.key) {
        Context::Text(context) => Markdown::new(context)
            .render(&markdown_style(s, face))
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
    let line = asking.question.clone();
    let end = line.len();
    let question = match withdrawn {
        Some(_) => text(line).color(c.dim).strike(0, end, Some(c.dim)),
        None => text(line).color(c.blocked),
    }
    .key("question")
    .font(terminal)
    .wrap()
    .w_full()
    .px(18.0)
    .pt(8.0);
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
    let hints: Vec<El> = if withdrawn.is_some() {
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
            hint("esc", "close, keeps the draft"),
        ]
    };
    col()
        .key("reader")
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
        .child(question)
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
}
