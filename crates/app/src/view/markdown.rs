use rune::{Color, El, Span, TextStyle, col, el, rich, row, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub marks: Vec<(usize, usize, Mark)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Inline),
    Heading(Inline),
    Item { marker: String, body: Inline },
    Code(String),
}

pub fn blocks(source: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut item: Option<(String, Vec<&str>)> = None;
    let mut code: Option<Vec<&str>> = None;
    let flush =
        |out: &mut Vec<Block>, para: &mut Vec<&str>, item: &mut Option<(String, Vec<&str>)>| {
            if !para.is_empty() {
                out.push(Block::Paragraph(inline(&para.join(" "))));
                para.clear();
            }
            if let Some((marker, lines)) = item.take() {
                out.push(Block::Item {
                    marker,
                    body: inline(&lines.join(" ")),
                });
            }
        };
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(lines) = &mut code {
            if trimmed.starts_with("```") {
                out.push(Block::Code(lines.join("\n")));
                code = None;
            } else {
                lines.push(line);
            }
            continue;
        }
        if trimmed.starts_with("```") {
            flush(&mut out, &mut para, &mut item);
            code = Some(Vec::new());
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut out, &mut para, &mut item);
            continue;
        }
        if let Some(heading) = heading(trimmed) {
            flush(&mut out, &mut para, &mut item);
            out.push(Block::Heading(inline(heading)));
            continue;
        }
        if let Some((marker, body)) = list_item(trimmed) {
            flush(&mut out, &mut para, &mut item);
            item = Some((marker, vec![body]));
            continue;
        }
        match &mut item {
            Some((_, lines)) => lines.push(trimmed),
            None => para.push(trimmed),
        }
    }
    if let Some(lines) = code {
        out.push(Block::Code(lines.join("\n")));
    }
    flush(&mut out, &mut para, &mut item);
    out
}

fn heading(line: &str) -> Option<&str> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    line[hashes..].strip_prefix(' ').map(str::trim)
}

fn list_item(line: &str) -> Option<(String, &str)> {
    for bullet in ["- ", "* ", "+ "] {
        if let Some(body) = line.strip_prefix(bullet) {
            return Some(("•".into(), body.trim()));
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    rest.strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))
        .map(|body| (format!("{}.", &line[..digits]), body.trim()))
}

pub fn inline(source: &str) -> Inline {
    let mut text = String::new();
    let mut marks = Vec::new();
    let mut rest = source;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            push(&mut text, &mut marks, &after[..end], Mark::Code);
            rest = &after[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**").filter(|&e| e > 0)
        {
            push_inline(&mut text, &mut marks, &after[..end], Mark::Bold);
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(close) = after.find("](")
            && let Some(end) = after[close + 2..].find(')')
        {
            push_inline(&mut text, &mut marks, &after[..close], Mark::Link);
            rest = &after[close + 2 + end + 1..];
            continue;
        }
        if let Some(c) = rest.chars().next().filter(|c| *c == '*' || *c == '_')
            && let Some(after) = rest.strip_prefix(c)
            && !after.starts_with([' ', c])
            && let Some(end) = after.find(c).filter(|&e| e > 0)
            && (c == '*' || !text.ends_with(|p: char| p.is_alphanumeric()))
        {
            push_inline(&mut text, &mut marks, &after[..end], Mark::Italic);
            rest = &after[end + 1..];
            continue;
        }
        let c = rest.chars().next().expect("not empty");
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Inline { text, marks }
}

fn push(text: &mut String, marks: &mut Vec<(usize, usize, Mark)>, s: &str, mark: Mark) {
    let start = text.len();
    text.push_str(s);
    marks.push((start, text.len(), mark));
}

fn push_inline(text: &mut String, marks: &mut Vec<(usize, usize, Mark)>, s: &str, mark: Mark) {
    let start = text.len();
    let inner = inline(s);
    marks.extend(
        inner
            .marks
            .into_iter()
            .map(|(a, b, m)| (a + start, b + start, m)),
    );
    text.push_str(&inner.text);
    marks.push((start, text.len(), mark));
}

pub struct Look {
    pub font: TextStyle,
    pub color: Color,
    pub bright: Color,
    pub code: Color,
    pub code_fill: Color,
}

fn spans(body: &Inline, look: &Look) -> Vec<Span> {
    let mut cuts: Vec<usize> = vec![0, body.text.len()];
    for (a, b, _) in &body.marks {
        cuts.extend([*a, *b]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|w| {
            let (start, end) = (w[0], w[1]);
            let on: Vec<Mark> = body
                .marks
                .iter()
                .filter(|(a, b, _)| *a <= start && end <= *b)
                .map(|(_, _, m)| *m)
                .collect();
            if on.is_empty() {
                return None;
            }
            let mut span = Span::new(start, end);
            for mark in on {
                match mark {
                    Mark::Bold => {
                        span.weight = Some(700.0);
                        span.color = Some(look.bright);
                    }
                    Mark::Italic => span.italic = true,
                    Mark::Code => {
                        span.mono = true;
                        span.color = Some(look.code);
                    }
                    Mark::Link => span.underline = Some(look.color),
                }
            }
            Some(span)
        })
        .collect()
}

fn paragraph(body: &Inline, look: &Look, font: TextStyle) -> El {
    rich(body.text.clone(), spans(body, look))
        .font(font)
        .color(look.color)
        .w_full()
        .min_w(0.0)
}

pub fn view(source: &str, look: &Look) -> El {
    let children = blocks(source).into_iter().enumerate().map(|(i, block)| {
        let key = format!("md-{i}");
        match block {
            Block::Paragraph(body) => paragraph(&body, look, look.font).key(key),
            Block::Heading(body) => {
                let font = TextStyle {
                    weight: 700.0,
                    size: look.font.size + 1.0,
                    ..look.font
                };
                paragraph(&body, look, font).color(look.bright).key(key)
            }
            Block::Item { marker, body } => row()
                .key(key)
                .w_full()
                .gap(6.0)
                .child(text(marker).font(look.font).color(look.color).min_w(12.0))
                .child(paragraph(&body, look, look.font).grow(1.0)),
            Block::Code(code) => {
                let end = code.len();
                el().key(key)
                    .w_full()
                    .px(10.0)
                    .py(8.0)
                    .radius(6.0)
                    .fill(look.code_fill)
                    .child(
                        rich(code, vec![Span::new(0, end).mono()])
                            .font(TextStyle {
                                size: look.font.size - 1.0,
                                ..look.font
                            })
                            .color(look.color),
                    )
            }
        }
    });
    col().w_full().gap(8.0).children(children)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(text: &str, marks: &[(usize, usize, Mark)]) -> Block {
        Block::Paragraph(Inline {
            text: text.into(),
            marks: marks.to_vec(),
        })
    }

    #[test]
    fn paragraphs_join_their_lines_and_blank_lines_split_them() {
        assert_eq!(
            blocks("one\ntwo\n\nthree"),
            [para("one two", &[]), para("three", &[])]
        );
    }

    #[test]
    fn bold_italic_code_and_links_keep_their_text_and_mark_it() {
        let got = inline("a **b** *c* `d*e` [f](http://x) snake_case_name");
        assert_eq!(got.text, "a b c d*e f snake_case_name");
        assert_eq!(
            got.marks,
            [
                (2, 3, Mark::Bold),
                (4, 5, Mark::Italic),
                (6, 9, Mark::Code),
                (10, 11, Mark::Link)
            ]
        );
        assert_eq!(inline("2 * 3 * 4").marks, []);
    }

    #[test]
    fn lists_headings_and_fences_are_their_own_blocks() {
        let got = blocks(
            "## What happened\n- first\n  wraps on\n2. second\nafter\n```\nlet x = **1**;\n```",
        );
        let plain = |t: &str| Inline {
            text: t.into(),
            marks: vec![],
        };
        assert_eq!(
            got,
            [
                Block::Heading(plain("What happened")),
                Block::Item {
                    marker: "•".into(),
                    body: plain("first wraps on")
                },
                Block::Item {
                    marker: "2.".into(),
                    body: plain("second after")
                },
                Block::Code("let x = **1**;".into()),
            ]
        );
    }
}
