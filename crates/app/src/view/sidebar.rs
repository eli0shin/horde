use model::agents::{AgentRow, Branch, Fold, Header, List, Row, Sort, SubRow, Tree, duration};
use model::mode::{ListPopup, PopupState};
use model::{Action, AppCommand, Mode, Popup, PopupAction};
use rune::{Align, Color, Cursor, Cx, El, Icon, Side, col, el, icon, row, text};

use crate::State;
use crate::config::theme::{Chrome, Rgba};
use crate::view::icons::{
    ASK, CHECK, CHEVRON_DOWN, CHEVRON_RIGHT, CLOCK, GIT_PULL_REQUEST, LAYERS, MONITOR,
};
use crate::view::shell::{program_icon, top_bar};
use crate::view::spinner;
use crate::view::top_bar::TopBar;
use crate::view::wheel::{self, Axis};
use herdr_shared::Displayed;

pub(crate) const LIVE_TITLE: &str = "#F2F2F2";
const CHIP: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 0x0d as f32 / 255.0,
};
pub const SORT_MENU: (f32, f32) = (200.0, 140.0);
const EDGE: f32 = 6.0;
const ROW_PAD: f32 = 8.0;
const ICON_SLOT: f32 = 16.0;
const STEP: f32 = 21.0;
const LINE: f32 = 1.5;
const LINE_GAP: f32 = 4.0;
const AGENT_PAD: f32 = 4.0;
const LINE1: f32 = 22.0;
const LINE2: f32 = 19.0;
const AGENT_ARM: f32 = AGENT_PAD + LINE1 / 2.0;
const SUB_ARM: f32 = 12.0;

pub(crate) fn a(c: Color, a: u8) -> Color {
    c.alpha(f32::from(a) / 255.0)
}

pub(crate) fn hex(value: &str) -> Color {
    Rgba::parse(value).map_or(Color::WHITE, Rgba::color)
}

pub(crate) fn tone(c: &Chrome, status: Displayed) -> Color {
    match status {
        Displayed::Working => c.working,
        Displayed::Blocked => c.blocked,
        Displayed::Done => c.done,
        Displayed::Idle => c.idle,
    }
}

pub(crate) fn key(prefix: &str, id: &str) -> String {
    format!("{prefix}-{}", id.replace('/', ":"))
}

pub fn view(s: &State, width: f32, cx: &Cx<State>) -> El {
    let c = &s.chrome;
    let list = &s.list;
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .fill(c.chrome)
        .clip_soft(0.0)
        .child(brand(s, top_bar(s, cx)))
        .child(agents(s, list, cx))
        .children(update(s))
        .child(edge())
}

fn brand(s: &State, bar: TopBar) -> El {
    let c = &s.chrome;
    let hidden = s.shared.hidden_machines().len();
    let sort = s.shared.sort();
    let machines = row()
        .key("ag-machines")
        .gap(4.0)
        .items_center()
        .help(if hidden > 0 {
            format!(
                "Agents hidden on {hidden} machine{} (Ctrl+G, /)",
                if hidden == 1 { "" } else { "s" }
            )
        } else {
            "Filter agents by machine (Ctrl+G, /)".into()
        })
        .on_press_tx(|s: &mut State, tx| s.act(Action::Open(Popup::AgentMachines), tx))
        .child(glyph(
            &MONITOR,
            14.0,
            if hidden > 0 { c.working } else { c.dim },
        ))
        .children((hidden > 0).then(|| {
            text(format!("{hidden} hidden"))
                .key("ag-machines-hidden")
                .font(s.ui_font(11.0, 400.0))
                .color(c.working)
        }));
    let sorter = row()
        .key("ag-sort")
        .gap(4.0)
        .items_center()
        .help(format!("Sort agents: {}", sort.label()))
        .on_press_tx(|s: &mut State, tx| s.act(Action::Open(Popup::SortMenu), tx))
        .child(glyph(sort_icon(sort), 14.0, c.dim));
    if s.mobile().is_some() {
        return crate::mobile::view::sidebar_header(s, bar, machines, sorter);
    }
    row()
        .key("brand")
        .w_full()
        .h(bar.height)
        .pt(bar.top)
        .pb(bar.bottom)
        .pl(16.0)
        .pr(14.0)
        .gap(10.0)
        .items_center()
        .window_drag()
        .child(
            text("Agents")
                .key("brand-title")
                .font(s.ui_font(11.5, 500.0))
                .color(c.dim)
                .grow(1.0),
        )
        .child(machines)
        .child(sorter)
}

fn sort_icon(sort: Sort) -> &'static Icon {
    match sort {
        Sort::Priority => &CLOCK,
        Sort::Grouped => &LAYERS,
    }
}

pub(crate) fn glyph(glyph: &'static Icon, size: f32, color: Color) -> El {
    icon(glyph, size).color(color)
}

fn agents(s: &State, list: &List, cx: &Cx<State>) -> El {
    let c = &s.chrome;
    let jumping = matches!(s.model.mode(), Mode::Popup(PopupState::Jump(_)));
    let waiting = waiting(s);
    let top = waiting.is_none();
    let rows: Vec<El> = list
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let stem = list
                .rows
                .get(i + 1)
                .is_some_and(|next| depth(next) > depth(r));
            match r {
                Row::Header(h) => header(s, h, h.first && top),
                Row::Agent(a) => agent(s, list, a, stem, jumping, cx),
                Row::Sub(k) => sub(s, k, stem, cx),
            }
        })
        .collect();
    let saved = super::chat::away(s);
    let empty = list.empty.filter(|_| saved.is_empty()).map(|why| {
        text(why.message())
            .key("agents-empty")
            .font(s.ui_font(12.0, 400.0))
            .color(c.dim)
            .w_full()
            .wrap()
            .px(ROW_PAD)
            .pt(4.0)
            .pb(16.0)
    });
    col()
        .key("agents")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(wheel::notches_at_once(
            col()
                .key("ag-list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(8.0)
                .scroll(rune::ScrollSpec::default())
                .children(waiting)
                .children(empty)
                .children(saved)
                .children(rows),
            "ag-list",
            Axis::Y,
            s,
        ))
}

fn header(s: &State, h: &Header, first: bool) -> El {
    let c = &s.chrome;
    let font = s.ui_font(11.0, 500.0);
    row()
        .key(key("hdr", &h.id))
        .w_full()
        .px(8.0)
        .pt(if first { 0.0 } else { 8.0 })
        .h(if first { 20.0 } else { 30.0 })
        .gap(6.0)
        .items_center()
        .child(
            text(h.label.clone())
                .key("label")
                .font(font)
                .color(h.status.map_or(c.dim, |st| tone(c, st)))
                .truncate(),
        )
        .children(
            h.count
                .map(|n| text(n.to_string()).key("count").font(font).color(c.dim)),
        )
}

fn mark(s: &State, status: Option<Displayed>, compact: bool) -> El {
    let c = &s.chrome;
    match status {
        Some(Displayed::Working) => spinner::ring(s, "spinner", 12.0).mx(1.0),
        Some(Displayed::Blocked) if compact => el()
            .key("needs-you")
            .size(14.0, 14.0)
            .radius(4.0)
            .fill(a(c.blocked, 0x26))
            .center()
            .child(text("!").font(s.ui_font(10.5, 700.0)).color(c.blocked)),
        Some(Displayed::Blocked) => row()
            .key("needs-you")
            .px(6.0)
            .h(18.0)
            .radius(5.0)
            .fill(a(c.blocked, 0x26))
            .items_center()
            .child(
                text("Needs you")
                    .font(s.ui_font(10.5, 600.0))
                    .color(c.blocked),
            ),
        Some(Displayed::Idle) => el()
            .key("idle")
            .size(7.0, 7.0)
            .mx(3.0)
            .radius(4.0)
            .border(1.5, c.idle),
        Some(Displayed::Done) => el()
            .key("done")
            .size(7.0, 7.0)
            .mx(3.0)
            .radius(4.0)
            .fill(c.done),
        None => el().key("none").size(7.0, 7.0).mx(3.0),
    }
}

pub(crate) fn program_pic(s: &State, address: &str, size: f32, cx: &Cx<State>) -> Option<El> {
    let record = s.model.world().terminal(address)?;
    let program = s.config.programs.of_terminal(record);
    program_icon(s, &program, size, s.chrome.foreground, cx)
}

fn agent_lines(r: &AgentRow) -> &'static [Tree] {
    match r.line {
        Some(Branch::Middle) => &[Tree::Middle],
        Some(Branch::Last) => &[Tree::Last],
        None => &[],
    }
}

fn depth(r: &Row) -> usize {
    match r {
        Row::Header(_) => 0,
        Row::Agent(a) => agent_lines(a).len(),
        Row::Sub(k) => k.lines.len(),
    }
}

fn indent(depth: usize) -> f32 {
    ROW_PAD + STEP * depth as f32
}

fn guides(c: &Chrome, lines: &[Tree], stem: Option<f32>, arm: f32) -> Vec<El> {
    let left = |k: usize| indent(k) + (ICON_SLOT - LINE) / 2.0;
    let rule = |k: usize, top: f32| {
        el().pin(Some(left(k)), Some(top), None, Some(-1.0))
            .w(LINE)
            .border_sides([0.0, 0.0, 0.0, LINE], c.dim)
    };
    let mut out = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        if matches!(line, Tree::Pipe | Tree::Middle) {
            out.push(rule(k, -1.0).key(format!("trunk-{k}")));
        }
        if matches!(line, Tree::Middle | Tree::Last) {
            out.push(
                el().key("elbow")
                    .pin(Some(left(k)), Some(-1.0), None, None)
                    .w(STEP - (ICON_SLOT - LINE) / 2.0 - LINE_GAP)
                    .h(1.0 + arm + LINE / 2.0)
                    .border_sides([0.0, 0.0, LINE, LINE], c.dim)
                    .corners([0.0, 0.0, 0.0, 6.0]),
            );
        }
    }
    if let Some(top) = stem {
        out.push(rule(lines.len(), top).key("stem"));
    }
    out
}

fn fold_control(s: &State, address: &str, fold: &Fold) -> El {
    let c = &s.chrome;
    let color = if fold.open {
        c.dim
    } else {
        fold.top.map_or(c.dim, |t| tone(c, t))
    };
    let target = address.to_owned();
    row()
        .key("fold")
        .h(18.0)
        .px(3.0)
        .gap(3.0)
        .items_center()
        .radius(4.0)
        .cursor(Cursor::Pointer)
        .hover_fill(c.hover)
        .on_press_tx(move |s: &mut State, tx| s.fold(&target, tx))
        .child(glyph(
            if fold.open {
                &CHEVRON_DOWN
            } else {
                &CHEVRON_RIGHT
            },
            11.0,
            color,
        ))
        .children((!fold.open).then(|| {
            text(fold.count.to_string())
                .font(s.ui_font(11.0, 400.0))
                .color(color)
        }))
}

pub(crate) fn chip(key: &str) -> El {
    row()
        .key(key)
        .h(17.0)
        .px(5.0)
        .gap(4.0)
        .items_center()
        .radius(4.0)
        .fill(CHIP)
}

fn questions_chip(s: &State, count: usize) -> El {
    let c = &s.chrome;
    chip("questions").fill(a(c.blocked, 0x1F)).child(
        text(format!("? {count}"))
            .font(s.ui_font(11.5, 600.0))
            .color(c.blocked),
    )
}

fn card(c: &Chrome, depth: usize, outline: Color) -> El {
    row()
        .w_full()
        .pl(indent(depth))
        .pr(ROW_PAD)
        .py(AGENT_PAD)
        .radius(8.0)
        .border(1.0, outline)
        .border_layout()
        .hover_fill(c.hover)
        .cursor(Cursor::Pointer)
}

fn card_edge(color: Color) -> El {
    el().key("edge")
        .pin(Some(0.0), Some(8.0), None, Some(8.0))
        .w(2.5)
        .radius(2.0)
        .fill(color)
}

fn waiting(s: &State) -> Option<El> {
    let c = &s.chrome;
    let questions = s.model.questions();
    let longest = questions.longest_waiting()?;
    let words: Vec<&str> = longest.question.split_whitespace().collect();
    let waited = crate::state::wall_ms().saturating_sub(longest.asked_ms);
    let line1 = row()
        .key("line1")
        .w_full()
        .h(LINE1)
        .gap(9.0)
        .items_center()
        .child(glyph(&ASK, ICON_SLOT, c.blocked).key("icon"))
        .child(
            text("Questions")
                .key("title")
                .font(s.ui_font(14.5, 400.0))
                .color(hex(LIVE_TITLE))
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    let line2 = row()
        .key("line2")
        .w_full()
        .h(LINE2)
        .gap(6.0)
        .items_center()
        .child(
            text(words.join(" "))
                .key("longest-waiting")
                .font(s.ui_font(12.5, 400.0))
                .color(c.muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(questions_chip(s, questions.listed().len()))
        .child(
            text(duration(waited))
                .key("ago")
                .font(s.ui_font(12.5, 400.0))
                .color(a(c.dim, 0xD9)),
        );
    Some(
        card(c, 0, Color::TRANSPARENT)
            .key("waiting-questions")
            .on_press_tx(|s: &mut State, tx| s.act(Action::Open(Popup::Questions), tx))
            .child(card_edge(c.blocked))
            .child(
                col()
                    .key("body")
                    .grow(1.0)
                    .min_w(0.0)
                    .child(line1)
                    .child(line2),
            ),
    )
}

fn agent(s: &State, list: &List, r: &AgentRow, stem: bool, jumping: bool, cx: &Cx<State>) -> El {
    let c = &s.chrome;
    let live = r.status != Displayed::Idle;
    let own = live.then(|| tone(c, r.status));
    let quiet = a(c.dim, 0xD9);
    let small = |size: f32| s.ui_font(size, 400.0);
    let pic = program_pic(s, &r.address, 16.0, cx).map(|pic| {
        let wrap = el().key("icon").child(pic);
        if r.fold.is_some() {
            let target = r.address.clone();
            wrap.on_press_tx(move |s: &mut State, tx| s.fold(&target, tx))
        } else {
            wrap
        }
    });
    let label = text(r.label.clone())
        .key("jump")
        .w(if list.wide_labels { 18.0 } else { 11.0 })
        .align(Align::End)
        .font(s.ui_font(12.0, if jumping { 600.0 } else { 400.0 }))
        .color(if jumping { c.working } else { a(c.dim, 0xB3) });
    let line1 = row()
        .key("line1")
        .w_full()
        .h(LINE1)
        .gap(9.0)
        .items_center()
        .children(pic)
        .child(
            text(r.title.clone())
                .key("title")
                .font(s.ui_font(14.5, 400.0))
                .color(if live || r.focused {
                    hex(LIVE_TITLE)
                } else {
                    a(c.foreground, 0xE6)
                })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .children(r.fold.as_ref().map(|f| fold_control(s, &r.address, f)))
        .child(mark(s, Some(r.status), r.compact))
        .child(label);
    let space = r.space.as_ref().map(|name| {
        let color = r
            .space_color
            .as_deref()
            .and_then(Rgba::parse)
            .map_or(c.dim, Rgba::color);
        text(name.clone())
            .key("space")
            .font(small(12.5))
            .color(color)
            .min_w(0.0)
            .truncate()
    });
    let ticket = r.ticket.as_ref().map(|t| {
        let lead = if r.space.is_some() { " · " } else { "" };
        text(format!("{lead}{t}"))
            .key("ticket")
            .font(small(12.5))
            .color(c.dim)
            .min_w(0.0)
            .truncate()
    });
    let questions = (r.questions > 0).then(|| {
        let target = r.address.clone();
        questions_chip(s, r.questions)
            .cursor(Cursor::Pointer)
            .on_press_tx(move |s: &mut State, tx| {
                s.act(Action::OpenQuestionsOf(target.clone()), tx)
            })
    });
    let workers = match r.workers {
        _ if r.chief => Some("chief of staff".to_owned()),
        0 if r.orchestrator => Some("orchestrator".to_owned()),
        0 => None,
        1 => Some("1 worker".to_owned()),
        n => Some(format!("{n} workers")),
    }
    .map(|label| chip("workers").child(text(label).font(small(11.5)).color(a(c.foreground, 0xC0))));
    let prs = r.prs.as_ref().map(|p| {
        let font = if p.paused {
            small(11.5).italic()
        } else {
            small(11.5)
        };
        chip("prs")
            .max_w(150.0)
            .help(p.tooltip.clone())
            .child(glyph(&GIT_PULL_REQUEST, 11.0, a(c.foreground, 0xB3)))
            .child(
                text(p.first.clone())
                    .font(font)
                    .color(a(c.foreground, 0xB3))
                    .min_w(0.0)
                    .truncate(),
            )
            .children((p.more > 0).then(|| text(format!("+{}", p.more)).font(font).color(c.dim)))
    });
    let machine = r.machine.as_ref().map(|m| {
        text(m.clone())
            .key("machine")
            .font(small(11.5))
            .color(quiet)
    });
    let ago = r.ago.as_ref().map(|t| {
        text(t.clone())
            .key("ago")
            .font(small(12.5))
            .color(own.unwrap_or(quiet))
    });
    let line2 = row()
        .key("line2")
        .w_full()
        .h(LINE2)
        .gap(6.0)
        .items_center()
        .child(
            row()
                .key("where")
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .children(space)
                .children(ticket),
        )
        .children(questions)
        .children(workers)
        .children(prs)
        .children(machine)
        .children(ago);
    let body = col()
        .key("body")
        .grow(1.0)
        .min_w(0.0)
        .child(line1)
        .child(line2);
    let edge = r.edge.map(|status| card_edge(tone(c, status)));
    let (outline, wash) = if r.focused {
        (a(c.working, 0x73), a(c.working, 0x12))
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT)
    };
    let stem_top = if r.space.is_none() && r.ticket.is_none() {
        AGENT_ARM + ICON_SLOT / 2.0 + LINE_GAP
    } else {
        AGENT_PAD + LINE1 + LINE2
    };
    let target = r.address.clone();
    card(c, agent_lines(r).len(), outline)
        .key(key("ag", &r.address))
        .fill(wash)
        .on_press_tx(move |s: &mut State, tx| s.act(Action::FocusAgent(target.clone()), tx))
        .children(edge)
        .children(guides(
            c,
            agent_lines(r),
            stem.then_some(stem_top),
            AGENT_ARM,
        ))
        .child(body)
}

fn sub(s: &State, r: &SubRow, stem: bool, cx: &Cx<State>) -> El {
    let c = &s.chrome;
    let pic = el()
        .key("icon")
        .w(ICON_SLOT)
        .h(2.0 * SUB_ARM)
        .mr(8.0)
        .center()
        .children(program_pic(s, &r.address, 14.0, cx));
    let target = r.address.clone();
    row()
        .key(key("sub", &r.address))
        .w_full()
        .pl(indent(r.lines.len()))
        .pr(ROW_PAD)
        .border(1.0, Color::TRANSPARENT)
        .border_layout()
        .radius(8.0)
        .items_center()
        .fill(if r.on { c.raised } else { Color::TRANSPARENT })
        .hover_fill(c.hover)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut State, tx| s.act(Action::Peek(target.clone()), tx))
        .children(guides(
            c,
            &r.lines,
            stem.then_some(SUB_ARM + ICON_SLOT / 2.0 + LINE_GAP),
            SUB_ARM,
        ))
        .child(pic)
        .child(
            text(r.name.clone())
                .key("name")
                .font(s.ui_font(12.5, 400.0))
                .color(if r.on { c.foreground } else { c.muted })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(mark(s, r.status, r.compact))
}

fn update(s: &State) -> Option<El> {
    let notice = s.updates.notice()?;
    let c = &s.chrome;
    let restart = notice.restart.then(|| {
        row()
            .key("update-restart")
            .self_start()
            .px(10.0)
            .py(4.0)
            .radius(4.0)
            .fill(c.raised)
            .hover_fill(c.hover)
            .cursor(Cursor::Pointer)
            .help("Swap in the downloaded version and restart; terminals keep running")
            .on_press_tx(|s: &mut State, tx| s.act(Action::App(AppCommand::Update), tx))
            .child(
                text("Restart to update")
                    .font(s.ui_font(11.5, 500.0))
                    .color(c.foreground),
            )
    });
    Some(
        col()
            .key("update")
            .w_full()
            .px(16.0)
            .pt(10.0)
            .pb(12.0)
            .gap(8.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], c.border)
            .child(
                text(notice.text)
                    .key("update-text")
                    .font(s.ui_font(12.0, 500.0))
                    .color(c.working)
                    .w_full()
                    .truncate(),
            )
            .children(restart),
    )
}

fn edge() -> El {
    el().key("sidebar-edge")
        .pin(None, Some(0.0), Some(0.0), Some(0.0))
        .w(EDGE)
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut State, drag, _tx| s.drag_sidebar(drag))
}

pub fn sort_menu(s: &State, list: &ListPopup) -> El {
    let c = &s.chrome;
    let on = s.shared.sort();
    let rows = Sort::ALL.iter().enumerate().map(|(i, sort)| {
        let sort = *sort;
        row()
            .key(format!("sort-{}", sort.as_str()))
            .w_full()
            .h(31.0)
            .px(8.0)
            .gap(9.0)
            .radius(7.0)
            .items_center()
            .fill(if i == list.cursor {
                c.hover
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(c.hover)
            .on_press_tx(move |s: &mut State, tx| {
                s.set_sort(sort);
                s.act(Action::Popup(PopupAction::Close), tx);
            })
            .child(glyph(sort_icon(sort), 14.0, c.muted))
            .child(
                text(sort.label())
                    .font(s.ui_font(12.8, 400.0))
                    .color(c.foreground)
                    .grow(1.0),
            )
            .children((sort == on).then(|| glyph(&CHECK, 14.0, c.foreground)))
    });
    let menu = col()
        .key("sort-menu")
        .w(SORT_MENU.0)
        .padding(5.0)
        .radius(8.0)
        .fill(c.popover)
        .border(1.0, c.border)
        .anchored("ag-sort", Side::Bottom, Align::End, 6.0)
        .on_press(|_: &mut State| {})
        .child(
            text("Sort agents")
                .key("sort-title")
                .font(s.ui_font(11.0, 400.0))
                .color(c.dim)
                .px(8.0)
                .pt(4.0)
                .pb(6.0),
        )
        .children(rows);
    el().key("sort-scrim")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .on_press_tx(|s: &mut State, tx| s.act(Action::Popup(PopupAction::Close), tx))
        .child(menu)
}
