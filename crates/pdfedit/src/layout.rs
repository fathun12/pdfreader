use crate::model::{Span, TextAlign};

pub(crate) struct Glyph {
    pub gid: u16,
    pub ch: char,
    /// Indeks huruf di `content`.
    pub at: usize,
    /// Lebar glyph dalam em.
    pub em: f32,
    /// Lebar di halaman (point), termasuk jarak huruf.
    pub adv: f32,
    pub size: f32,
    pub span: usize,
}

pub(crate) struct Line {
    pub glyphs: Vec<Glyph>,
    /// Spasi di ujung baris: tidak ditulis, tetapi dilewati caret.
    pub tail: Vec<Glyph>,
    /// Indeks huruf pertama baris ini.
    pub start: usize,
    /// Jarak dari tepi kiri kotak.
    pub x: f32,
    /// Jarak garis dasar dari baris sebelumnya; 0 untuk baris pertama.
    pub lead: f32,
}

pub(crate) struct Flow {
    pub align: TextAlign,
    pub line_spacing: f32,
    pub width: f32,
    /// Menjorok baris pertama.
    pub indent: f32,
}

/// Satu-satunya tata letak teks: dipakai penulis, caret, dan pratinjau.
/// `measure(potongan, huruf)` memberi glyph dan lebarnya dalam em; kegagalan mengembalikan hurufnya.
pub(crate) fn layout(
    content: &str,
    spans: &[Span],
    flow: &Flow,
    mut measure: impl FnMut(usize, char) -> Option<(u16, f32)>,
) -> Result<Vec<Line>, char> {
    let last = spans.len().saturating_sub(1);
    let owners = spans
        .iter()
        .enumerate()
        .flat_map(|(i, s)| std::iter::repeat_n(i, s.len))
        .chain(std::iter::repeat(last));
    let mut rows: Vec<(usize, Vec<Glyph>)> = Vec::new();
    let mut row: Vec<Glyph> = Vec::new();
    let mut start = 0;
    let mut used = 0.0_f32;
    for (at, (ch, span)) in content.chars().zip(owners).enumerate() {
        if ch == '\n' {
            rows.push((start, std::mem::take(&mut row)));
            start = at + 1;
            used = 0.0;
            continue;
        }
        let (gid, em) = measure(span, ch).ok_or(ch)?;
        let style = spans.get(span).map(|s| &s.style);
        let size = style.map_or(12.0, |s| s.font_size);
        let adv = em * size + style.map_or(0.0, |s| s.char_spacing);
        let limit = flow.width - if rows.is_empty() { flow.indent } else { 0.0 };
        if used + adv > limit && ch != ' ' && !row.is_empty() {
            let rest = match row.iter().rposition(|g| g.ch == ' ') {
                Some(space) => row.split_off(space + 1),
                None => Vec::new(),
            };
            let next = rest.first().map_or(at, |g| g.at);
            rows.push((start, std::mem::replace(&mut row, rest)));
            start = next;
            used = row.iter().map(|g| g.adv).sum();
        }
        used += adv;
        row.push(Glyph {
            gid,
            ch,
            at,
            em,
            adv,
            size,
            span,
        });
    }
    rows.push((start, row));
    Ok(finish(
        rows,
        flow,
        spans.first().map_or(12.0, |s| s.style.font_size),
    ))
}

fn finish(rows: Vec<(usize, Vec<Glyph>)>, flow: &Flow, base: f32) -> Vec<Line> {
    let count = rows.len();
    let mut lines = Vec::with_capacity(count);
    for (i, (start, mut glyphs)) in rows.into_iter().enumerate() {
        let keep = glyphs
            .iter()
            .rposition(|g| g.ch != ' ')
            .map_or(0, |p| p + 1);
        let tail = glyphs.split_off(keep);
        let room = flow.width - if i == 0 { flow.indent } else { 0.0 };
        let natural: f32 = glyphs.iter().map(|g| g.adv).sum();
        if flow.align == TextAlign::Justify && i + 1 < count {
            let gaps = glyphs.iter().filter(|g| g.ch == ' ').count();
            if gaps > 0 && natural < room {
                let extra = (room - natural) / gaps as f32;
                for g in glyphs.iter_mut().filter(|g| g.ch == ' ') {
                    g.adv += extra;
                }
            }
        }
        let x = match flow.align {
            TextAlign::Center => (flow.width - natural) / 2.0,
            TextAlign::Right => flow.width - natural,
            _ if i == 0 => flow.indent,
            _ => 0.0,
        };
        let size = glyphs.iter().map(|g| g.size).fold(0.0, f32::max);
        let size = if size > 0.0 { size } else { base };
        let lead = if i == 0 {
            0.0
        } else {
            flow.line_spacing * size
        };
        lines.push(Line {
            glyphs,
            tail,
            start,
            x: x.max(0.0),
            lead,
        });
    }
    lines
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
        }
    }

    fn measure(_: usize, ch: char) -> Option<(u16, f32)> {
        (ch != 'z').then_some((ch as u16, 0.5))
    }

    fn text(line: &Line) -> String {
        line.glyphs.iter().map(|g| g.ch).collect()
    }

    #[test]
    fn wraps_at_spaces_and_centers() {
        let left = layout(
            "aaaa bbbb cccc",
            &spans(14),
            &flow(TextAlign::Left),
            measure,
        )
        .expect("layout");
        let rows: Vec<String> = left.iter().map(text).collect();
        assert_eq!(rows, ["aaaa bbbb", "cccc"]);
        assert_eq!(left[1].lead, 15.0);
        let center = layout(
            "aaaa bbbb cccc",
            &spans(14),
            &flow(TextAlign::Center),
            measure,
        )
        .expect("layout");
        assert_eq!(center[1].x, 15.0);
    }

    #[test]
    fn missing_glyph_is_reported() {
        let out = layout("abz", &spans(3), &flow(TextAlign::Left), measure);
        assert_eq!(out.err(), Some('z'));
    }
}
