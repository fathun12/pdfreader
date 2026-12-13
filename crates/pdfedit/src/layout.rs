use crate::mark::script_scale;
use crate::model::{ListKind, Span, TextAlign};

pub(crate) struct Glyph {
    pub gid: u16,
    pub ch: char,
    /// Indeks huruf di `content`.
    pub at: usize,
    /// Lebar glyph dalam em.
    pub em: f32,
    /// Lebar di halaman (point), termasuk jarak huruf dan skala.
    pub adv: f32,
    pub size: f32,
    pub span: usize,
}

pub(crate) struct Line {
    pub glyphs: Vec<Glyph>,
    /// Spasi di ujung baris: tidak ditulis, tetapi dilewati caret.
    pub tail: Vec<Glyph>,
    /// Butir atau nomor daftar, di tepi kiri kotak.
    pub marker: Vec<Glyph>,
    /// Indeks huruf pertama baris ini.
    pub start: usize,
    /// Nomor paragraf, mulai 0.
    pub para: usize,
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
    pub paragraph_spacing: f32,
    pub list: ListKind,
}

pub(crate) fn rise(lines: &[Line], base: f32) -> f32 {
    let size = lines
        .first()
        .map_or(0.0, |l| l.glyphs.iter().map(|g| g.size).fold(0.0, f32::max));
    (if size > 0.0 { size } else { base }) * 0.9
}

struct Row {
    start: usize,
    para: usize,
    glyphs: Vec<Glyph>,
}

/// Satu-satunya tata letak teks: dipakai penulis, caret, dan pratinjau.
/// `measure(potongan, huruf)` memberi glyph dan lebarnya dalam em; kegagalan mengembalikan hurufnya.
pub(crate) fn layout(
    content: &str,
    spans: &[Span],
    flow: &Flow,
    mut measure: impl FnMut(usize, char) -> Option<(u16, f32)>,
) -> Result<Vec<Line>, char> {
    let base = spans.first().map_or(12.0, |s| s.style.font_size);
    let hang = if flow.list == ListKind::None {
        0.0
    } else {
        base * 1.8
    };
    let width = (flow.width - hang).max(1.0);
    let mut glyph = |ch: char, at: usize, span: usize| -> Result<Glyph, char> {
        let (gid, em) = measure(span, ch).ok_or(ch)?;
        let style = spans.get(span).map(|s| &s.style);
        let size = style.map_or(12.0, |s| s.font_size);
        let adv = style.map_or(em * size, |s| {
            (em * size * script_scale(s.script) + s.char_spacing) * s.horizontal_scale / 100.0
        });
        Ok(Glyph {
            gid,
            ch,
            at,
            em,
            adv,
            size,
            span,
        })
    };
    let last = spans.len().saturating_sub(1);
    let owners = spans
        .iter()
        .enumerate()
        .flat_map(|(i, s)| std::iter::repeat_n(i, s.len))
        .chain(std::iter::repeat(last));
    let mut rows: Vec<Row> = Vec::new();
    let mut row: Vec<Glyph> = Vec::new();
    let (mut start, mut para, mut used) = (0, 0, 0.0_f32);
    for (at, (ch, span)) in content.chars().zip(owners).enumerate() {
        if ch == '\n' {
            let glyphs = std::mem::take(&mut row);
            rows.push(Row {
                start,
                para,
                glyphs,
            });
            (start, para, used) = (at + 1, para + 1, 0.0);
            continue;
        }
        let next = glyph(ch, at, span)?;
        let limit = width - if rows.is_empty() { flow.indent } else { 0.0 };
        if used + next.adv > limit && ch != ' ' && !row.is_empty() {
            let rest = match row.iter().rposition(|g| g.ch == ' ') {
                Some(space) => row.split_off(space + 1),
                None => Vec::new(),
            };
            let from = rest.first().map_or(at, |g| g.at);
            let glyphs = std::mem::replace(&mut row, rest);
            rows.push(Row {
                start,
                para,
                glyphs,
            });
            start = from;
            used = row.iter().map(|g| g.adv).sum();
        }
        used += next.adv;
        row.push(next);
    }
    rows.push(Row {
        start,
        para,
        glyphs: row,
    });
    finish(rows, flow, (width, hang, base), &mut glyph)
}

/// `size` = lebar isi, ruang daftar, ukuran dasar.
fn finish(
    rows: Vec<Row>,
    flow: &Flow,
    (width, hang, base): (f32, f32, f32),
    glyph: &mut impl FnMut(char, usize, usize) -> Result<Glyph, char>,
) -> Result<Vec<Line>, char> {
    let paras: Vec<usize> = rows.iter().map(|r| r.para).collect();
    let mut lines = Vec::with_capacity(rows.len());
    let mut number = 0;
    for (i, row) in rows.into_iter().enumerate() {
        let Row {
            start,
            para,
            mut glyphs,
        } = row;
        let opens = i == 0 || paras[i - 1] != para;
        let closes = paras.get(i + 1) != Some(&para);
        let keep = glyphs
            .iter()
            .rposition(|g| g.ch != ' ')
            .map_or(0, |p| p + 1);
        let tail = glyphs.split_off(keep);
        let indent = if i == 0 { flow.indent } else { 0.0 };
        let room = width - indent;
        let natural: f32 = glyphs.iter().map(|g| g.adv).sum();
        if flow.align == TextAlign::Justify && !closes {
            let gaps = glyphs.iter().filter(|g| g.ch == ' ').count();
            if gaps > 0 && natural < room {
                let extra = (room - natural) / gaps as f32;
                for g in glyphs.iter_mut().filter(|g| g.ch == ' ') {
                    g.adv += extra;
                }
            }
        }
        let x = match flow.align {
            TextAlign::Center => (width - natural) / 2.0,
            TextAlign::Right => width - natural,
            _ => indent,
        };
        let mut marker = Vec::new();
        if opens && flow.list != ListKind::None && !(glyphs.is_empty() && tail.is_empty()) {
            number += 1;
            let text = match flow.list {
                ListKind::Number => format!("{number}."),
                _ => "\u{2022}".into(),
            };
            let span = glyphs.first().map_or(0, |g| g.span);
            for ch in text.chars() {
                marker.push(glyph(ch, usize::MAX, span)?);
            }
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
            tail,
            marker,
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
