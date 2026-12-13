use std::ops::Range;

use unicode_bidi::BidiInfo;

use crate::mark::script_scale;
use crate::model::{ListKind, Span, TextAlign};

pub(crate) struct Glyph {
    pub gid: u16,
    pub text: String,
    pub em: f32,
    pub adv: f32,
    pub dx: f32,
    pub dy: f32,
    pub size: f32,
    pub span: usize,
}

pub(crate) struct Cell {
    pub at: usize,
    pub len: usize,
    pub from: f32,
    pub to: f32,
}

pub(crate) struct Line {
    pub glyphs: Vec<Glyph>,
    pub marker: Vec<Glyph>,
    pub cells: Vec<Cell>,
    pub start: usize,
    pub para: usize,
    pub x: f32,
    pub lead: f32,
}

pub(crate) struct Flow {
    pub align: TextAlign,
    pub line_spacing: f32,
    pub width: f32,
    pub indent: f32,
    pub paragraph_spacing: f32,
    pub list: ListKind,
}

pub(crate) struct Shaped {
    pub gid: u16,
    pub em: f32,
    pub adv: f32,
    pub dx: f32,
    pub dy: f32,
    pub at: usize,
}

struct Unit {
    at: usize,
    len: usize,
    level: u8,
    adv: f32,
    space: bool,
    glyphs: Vec<Glyph>,
}

struct Row {
    start: usize,
    para: usize,
    units: Vec<Unit>,
}

struct Seg<'a> {
    chars: &'a [char],
    levels: &'a [u8],
    base: usize,
    span: usize,
    rtl: bool,
}

pub(crate) fn rise(lines: &[Line], base: f32) -> f32 {
    let size = lines
        .first()
        .map_or(0.0, |l| l.glyphs.iter().map(|g| g.size).fold(0.0, f32::max));
    (if size > 0.0 { size } else { base }) * 0.9
}

fn clusters(seg: &Seg, shaped: Vec<Shaped>, spans: &[Span]) -> Vec<Unit> {
    let style = spans.get(seg.span).map(|s| &s.style);
    let size = style.map_or(12.0, |s| s.font_size);
    let (rise, spacing, scale) = style.map_or((1.0, 0.0, 100.0), |s| {
        (script_scale(s.script), s.char_spacing, s.horizontal_scale)
    });
    let em = size * rise;
    let mut groups: Vec<(usize, Vec<Shaped>)> = Vec::new();
    for glyph in shaped {
        match groups.last_mut() {
            Some((at, list)) if *at == glyph.at => list.push(glyph),
            _ => groups.push((glyph.at, vec![glyph])),
        }
    }
    if seg.rtl {
        groups.reverse();
    }
    if let Some(first) = groups.first_mut() {
        first.0 = 0;
    }
    let ends: Vec<usize> = groups
        .iter()
        .skip(1)
        .map(|g| g.0)
        .chain(std::iter::once(seg.chars.len()))
        .collect();
    groups
        .into_iter()
        .zip(ends)
        .map(|((at, list), end)| {
            let room = seg.chars.len().saturating_sub(at);
            let len = if room == 0 {
                0
            } else {
                end.saturating_sub(at).clamp(1, room)
            };
            let text = seg.chars.get(at..at + len).unwrap_or(&[]);
            let order: Vec<usize> = if seg.rtl {
                (0..list.len()).rev().collect()
            } else {
                (0..list.len()).collect()
            };
            let paired = list.len() == text.len();
            let mut texts = vec![String::new(); list.len()];
            for (logical, &visual) in order.iter().enumerate() {
                if paired {
                    texts[visual] = text[logical].to_string();
                } else if logical == 0 {
                    texts[visual] = text.iter().collect();
                }
            }
            let space = len == 1 && text.first() == Some(&' ');
            let glyphs: Vec<Glyph> = list
                .into_iter()
                .zip(texts)
                .map(|(s, shown)| {
                    let spaced = if seg.rtl || s.adv <= 0.0 {
                        0.0
                    } else {
                        spacing
                    };
                    Glyph {
                        gid: s.gid,
                        text: shown,
                        em: s.em,
                        adv: (s.adv * em + spaced) * scale / 100.0,
                        dx: s.dx * em * scale / 100.0,
                        dy: s.dy * em,
                        size,
                        span: seg.span,
                    }
                })
                .collect();
            let adv: f32 = glyphs.iter().map(|g| g.adv).sum();
            Unit {
                at: seg.base + at,
                len,
                level: seg.levels.get(at).copied().unwrap_or(0),
                adv,
                space,
                glyphs,
            }
        })
        .collect()
}

fn units<F>(
    chars: &[char],
    owners: &[usize],
    levels: &[u8],
    range: Range<usize>,
    spans: &[Span],
    shape: &mut F,
) -> Result<Vec<Unit>, char>
where
    F: FnMut(usize, &str, bool) -> Result<Vec<Shaped>, char>,
{
    let mut out = Vec::new();
    let mut i = range.start;
    while i < range.end {
        let span = owners[i];
        let rtl = levels[i] % 2 == 1;
        let mut j = i + 1;
        while j < range.end && owners[j] == span && (levels[j] % 2 == 1) == rtl {
            j += 1;
        }
        let run: String = chars[i..j].iter().collect();
        let seg = Seg {
            chars: &chars[i..j],
            levels: &levels[i..j],
            base: i,
            span,
            rtl,
        };
        out.extend(clusters(&seg, shape(span, &run, rtl)?, spans));
        i = j;
    }
    Ok(out)
}

fn wrap(units: Vec<Unit>, width: f32, indent: f32, done: usize) -> Vec<Vec<Unit>> {
    let mut rows = Vec::new();
    let mut row: Vec<Unit> = Vec::new();
    let mut used = 0.0_f32;
    for next in units {
        let limit = width - if done + rows.len() == 0 { indent } else { 0.0 };
        if used + next.adv > limit && !next.space && !row.is_empty() {
            let rest = match row.iter().rposition(|u| u.space) {
                Some(space) => row.split_off(space + 1),
                None => Vec::new(),
            };
            rows.push(std::mem::replace(&mut row, rest));
            used = row.iter().map(|u| u.adv).sum();
        }
        used += next.adv;
        row.push(next);
    }
    rows.push(row);
    rows
}

fn visual(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let top = levels.iter().copied().max().unwrap_or(0);
    let Some(low) = levels.iter().copied().filter(|l| l % 2 == 1).min() else {
        return order;
    };
    for level in (low..=top).rev() {
        let mut i = 0;
        while i < order.len() {
            if levels[order[i]] < level {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < order.len() && levels[order[j]] >= level {
                j += 1;
            }
            order[i..j].reverse();
            i = j;
        }
    }
    order
}

pub(crate) fn layout<F>(
    content: &str,
    spans: &[Span],
    flow: &Flow,
    mut shape: F,
) -> Result<Vec<Line>, char>
where
    F: FnMut(usize, &str, bool) -> Result<Vec<Shaped>, char>,
{
    let chars: Vec<char> = content.chars().collect();
    let base = spans.first().map_or(12.0, |s| s.style.font_size);
    let hang = if flow.list == ListKind::None {
        0.0
    } else {
        base * 1.8
    };
    let width = (flow.width - hang).max(1.0);
    let last = spans.len().saturating_sub(1);
    let owners: Vec<usize> = spans
        .iter()
        .enumerate()
        .flat_map(|(i, s)| std::iter::repeat_n(i, s.len))
        .chain(std::iter::repeat(last))
        .take(chars.len())
        .collect();
    let info = BidiInfo::new(content, None);
    let mut levels = Vec::with_capacity(chars.len());
    let mut byte = 0;
    for c in &chars {
        levels.push(info.levels.get(byte).map_or(0, |l| l.number()));
        byte += c.len_utf8();
    }
    let paragraphs: Vec<bool> = info.paragraphs.iter().map(|p| p.level.is_rtl()).collect();
    let mut rows: Vec<Row> = Vec::new();
    let mut start = 0;
    for (para, text) in content.split('\n').enumerate() {
        let end = start + text.chars().count();
        let found = units(&chars, &owners, &levels, start..end, spans, &mut shape)?;
        for list in wrap(found, width, flow.indent, rows.len()) {
            let at = list.first().map_or(start, |u| u.at);
            rows.push(Row {
                start: at,
                para,
                units: list,
            });
        }
        start = end + 1;
    }
    finish(
        rows,
        flow,
        (width, hang, base),
        (&paragraphs, spans),
        &mut shape,
    )
}

fn finish<F>(
    rows: Vec<Row>,
    flow: &Flow,
    (width, hang, base): (f32, f32, f32),
    (paragraphs, spans): (&[bool], &[Span]),
    shape: &mut F,
) -> Result<Vec<Line>, char>
where
    F: FnMut(usize, &str, bool) -> Result<Vec<Shaped>, char>,
{
    let paras: Vec<usize> = rows.iter().map(|r| r.para).collect();
    let mut lines = Vec::with_capacity(rows.len());
    let mut number = 0;
    for (i, row) in rows.into_iter().enumerate() {
        let Row { start, para, units } = row;
        let opens = i == 0 || paras[i - 1] != para;
        let closes = paras.get(i + 1) != Some(&para);
        let right_to_left = paragraphs.get(para).copied().unwrap_or(false);
        let keep = units.iter().rposition(|u| !u.space).map_or(0, |p| p + 1);
        let mut visible = units;
        let trailing = visible.split_off(keep);
        let indent = if i == 0 { flow.indent } else { 0.0 };
        let room = width - indent;
        let natural: f32 = visible.iter().map(|u| u.adv).sum();
        if flow.align == TextAlign::Justify && !closes {
            let gaps = visible.iter().filter(|u| u.space).count();
            if gaps > 0 && natural < room {
                let extra = (room - natural) / gaps as f32;
                for unit in visible.iter_mut().filter(|u| u.space) {
                    unit.adv += extra;
                    if let Some(g) = unit.glyphs.first_mut() {
                        g.adv += extra;
                    }
                }
            }
        }
        let align = if right_to_left && flow.align == TextAlign::Left {
            TextAlign::Right
        } else {
            flow.align
        };
        let x = match align {
            TextAlign::Center => (width - natural) / 2.0,
            TextAlign::Right => width - natural,
            _ => indent,
        };
        let mut marker = Vec::new();
        if opens && flow.list != ListKind::None && !(visible.is_empty() && trailing.is_empty()) {
            number += 1;
            let text = match flow.list {
                ListKind::Number => format!("{number}."),
                _ => "\u{2022}".into(),
            };
            let span = visible
                .first()
                .and_then(|u| u.glyphs.first())
                .map_or(0, |g| g.span);
            let chars: Vec<char> = text.chars().collect();
            let zeros = vec![0u8; chars.len()];
            let seg = Seg {
                chars: &chars,
                levels: &zeros,
                base: 0,
                span,
                rtl: false,
            };
            for unit in clusters(&seg, shape(span, &text, false)?, spans) {
                marker.extend(unit.glyphs);
            }
        }
        let levels: Vec<u8> = visible.iter().map(|u| u.level).collect();
        let order = visual(&levels);
        let mut slots: Vec<Option<Unit>> = visible.into_iter().map(Some).collect();
        let mut ends = vec![0.0_f32; slots.len()];
        let mut cursor = 0.0_f32;
        let mut glyphs = Vec::new();
        let mut cells = Vec::new();
        for &k in &order {
            let Some(unit) = slots[k].take() else {
                continue;
            };
            let edge = cursor + unit.adv;
            let (from, to) = if unit.level % 2 == 1 {
                (edge, cursor)
            } else {
                (cursor, edge)
            };
            ends[k] = to;
            cells.push(Cell {
                at: unit.at,
                len: unit.len,
                from,
                to,
            });
            cursor = edge;
            glyphs.extend(unit.glyphs);
        }
        let mut cursor = ends.last().copied().unwrap_or(0.0);
        for unit in trailing {
            let edge = if right_to_left {
                cursor - unit.adv
            } else {
                cursor + unit.adv
            };
            cells.push(Cell {
                at: unit.at,
                len: unit.len,
                from: cursor,
                to: edge,
            });
            cursor = edge;
        }
        let size = glyphs.iter().map(|g| g.size).fold(0.0, f32::max);
        let size = if size > 0.0 { size } else { base };
        let gap = if opens { flow.paragraph_spacing } else { 0.0 };
        let lead = if i == 0 {
            0.0
        } else {
            flow.line_spacing * size + gap
        };
        lines.push(Line {
            glyphs,
            marker,
            cells,
            start,
            para,
            x: x.max(0.0) + hang,
            lead,
        });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FontStatus, TextStyle};

    fn spans(len: usize) -> Vec<Span> {
        vec![Span {
            len,
            style: TextStyle::new("X", 10.0),
            font: FontStatus::Installed,
        }]
    }

    fn flow(align: TextAlign) -> Flow {
        Flow {
            align,
            line_spacing: 1.5,
            width: 50.0,
            indent: 0.0,
            paragraph_spacing: 0.0,
            list: ListKind::None,
        }
    }

    fn shape(_: usize, run: &str, rtl: bool) -> Result<Vec<Shaped>, char> {
        let mut out = Vec::new();
        for (at, ch) in run.chars().enumerate() {
            if ch == 'z' {
                return Err(ch);
            }
            out.push(Shaped {
                gid: ch as u16,
                em: 0.5,
                adv: 0.5,
                dx: 0.0,
                dy: 0.0,
                at,
            });
        }
        if rtl {
            out.reverse();
        }
        Ok(out)
    }

    fn text(line: &Line) -> String {
        line.glyphs.iter().map(|g| g.text.as_str()).collect()
    }

    #[test]
    fn wraps_at_spaces_and_centers() {
        let left =
            layout("aaaa bbbb cccc", &spans(14), &flow(TextAlign::Left), shape).expect("layout");
        let rows: Vec<String> = left.iter().map(text).collect();
        assert_eq!(rows, ["aaaa bbbb", "cccc"]);
        assert_eq!(left[1].lead, 15.0);
        let center = layout(
            "aaaa bbbb cccc",
            &spans(14),
            &flow(TextAlign::Center),
            shape,
        )
        .expect("layout");
        assert_eq!(center[1].x, 15.0);
    }

    #[test]
    fn missing_glyph_is_reported() {
        let out = layout("abz", &spans(3), &flow(TextAlign::Left), shape);
        assert_eq!(out.err(), Some('z'));
    }

    #[test]
    fn arabic_runs_right_to_left() {
        let lines = layout(
            "\u{0627}\u{0628}\u{062C}",
            &spans(3),
            &flow(TextAlign::Left),
            shape,
        )
        .expect("layout");
        let line = &lines[0];
        assert_eq!(text(line), "\u{062C}\u{0628}\u{0627}");
        assert_eq!(line.x, 35.0);
        let first = line.cells.iter().find(|c| c.at == 0).expect("cell");
        assert_eq!((first.from, first.to), (15.0, 10.0));
    }

    #[test]
    fn visual_order_keeps_numbers_left_to_right() {
        assert_eq!(visual(&[0, 1, 1, 0]), [0, 2, 1, 3]);
        assert_eq!(visual(&[1, 1, 2, 2, 1]), [4, 2, 3, 1, 0]);
    }
}
