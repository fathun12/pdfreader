//! Teks halaman PDF (huruf per huruf) menjadi baris dan sel untuk konverter.

use convert::{is_rtl, Cell, Line, Page};
use engine::{Glyph, PageText};

// Jarak antar huruf (dalam tinggi baris) yang dianggap pemisah sel.
const CELL_GAP: f32 = 1.0;

pub fn page(text: &PageText, (width, height): (f32, f32)) -> Page {
    let lines = text
        .lines
        .iter()
        .filter_map(|range| text.glyphs.get(range.clone()).and_then(line))
        .collect();
    Page {
        width,
        height,
        lines,
    }
}

fn line(glyphs: &[Glyph]) -> Option<Line> {
    let text: String = glyphs.iter().map(|g| g.ch).collect();
    let text = text.trim().to_string();
    if text.is_empty() {
        return None;
    }
    let rtl = is_rtl(&text);
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for glyph in glyphs {
        let [x, y, w, h] = glyph.rect;
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x + w),
            bounds[3].max(y + h),
        ];
    }
    let rect = [
        bounds[0],
        bounds[1],
        bounds[2] - bounds[0],
        bounds[3] - bounds[1],
    ];
    Some(Line {
        cells: cells(glyphs, rtl, rect[3]),
        text,
        rtl,
        rect,
    })
}

// Spasi tidak dihitung: yang diukur jarak antar huruf bukan-spasi.
fn cells(glyphs: &[Glyph], rtl: bool, height: f32) -> Vec<Cell> {
    let limit = height * CELL_GAP;
    let mut out = Vec::new();
    let mut text = String::new();
    let mut x = f32::MAX;
    let mut edge: Option<f32> = None;
    for glyph in glyphs {
        let [gx, _, gw, _] = glyph.rect;
        if !glyph.ch.is_whitespace() {
            if let Some(prev) = edge {
                let gap = if rtl { prev - (gx + gw) } else { gx - prev };
                if gap > limit {
                    flush(&mut out, &mut text, x);
                    x = f32::MAX;
                }
            }
            x = x.min(gx);
            edge = Some(if rtl { gx } else { gx + gw });
        }
        text.push(glyph.ch);
    }
    flush(&mut out, &mut text, x);
    out
}

fn flush(out: &mut Vec<Cell>, text: &mut String, x: f32) {
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        out.push(Cell {
            text: trimmed.to_string(),
            x,
        });
    }
    text.clear();
}
