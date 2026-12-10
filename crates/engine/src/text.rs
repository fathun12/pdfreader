use std::ops::Range;

use pdfium_render::prelude::{PdfPage, PdfPageRenderRotation, PdfRect};

use crate::error::Error;

pub struct Glyph {
    pub ch: char,
    /// x, y, lebar, tinggi dalam point, asal kiri-atas halaman yang tampil.
    pub rect: [f32; 4],
}

pub struct PageText {
    pub glyphs: Vec<Glyph>,
    /// Rentang indeks `glyphs` per baris.
    pub lines: Vec<Range<usize>>,
}

pub(crate) fn read(page: &PdfPage) -> Result<PageText, Error> {
    let text = page.text()?;
    let chars = text.chars();
    let map = Mapper::new(page);
    let mut glyphs: Vec<Glyph> = Vec::new();
    let mut lines = Vec::new();
    let mut start = 0;
    for c in chars.iter() {
        let Some(ch) = c.unicode_char() else { continue };
        if ch == '\r' || ch == '\n' {
            close(&mut lines, start, glyphs.len());
            start = glyphs.len();
            continue;
        }
        if ch.is_control() {
            continue;
        }
        let Ok(bounds) = c.loose_bounds() else {
            continue;
        };
        let rect = map.rect(&bounds);
        if glyphs.len() > start && jumps(&glyphs[glyphs.len() - 1].rect, &rect) {
            close(&mut lines, start, glyphs.len());
            start = glyphs.len();
        }
        glyphs.push(Glyph { ch, rect });
    }
    close(&mut lines, start, glyphs.len());
    Ok(PageText { glyphs, lines })
}

fn close(lines: &mut Vec<Range<usize>>, start: usize, end: usize) {
    if end > start {
        lines.push(start..end);
    }
}

// Baris baru bila pusat vertikal bergeser lebih dari setengah tinggi karakter.
fn jumps(prev: &[f32; 4], next: &[f32; 4]) -> bool {
    let center = |r: &[f32; 4]| r[1] + r[3] / 2.0;
    (center(prev) - center(next)).abs() > prev[3].max(next[3]) / 2.0
}

/// Mengubah koordinat pdfium (asal kiri-bawah, sebelum rotasi) ke halaman yang tampil.
struct Mapper {
    rotation: PdfPageRenderRotation,
    w: f32,
    h: f32,
}

impl Mapper {
    fn new(page: &PdfPage) -> Self {
        let rotation = page.rotation().unwrap_or(PdfPageRenderRotation::None);
        let (w, h) = (page.width().value, page.height().value);
        match rotation {
            PdfPageRenderRotation::Degrees90 | PdfPageRenderRotation::Degrees270 => Self {
                rotation,
                w: h,
                h: w,
            },
            _ => Self { rotation, w, h },
        }
    }

    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        match self.rotation {
            PdfPageRenderRotation::None => (x, self.h - y),
            PdfPageRenderRotation::Degrees90 => (y, x),
            PdfPageRenderRotation::Degrees180 => (self.w - x, y),
            PdfPageRenderRotation::Degrees270 => (self.h - y, self.w - x),
        }
    }

    fn rect(&self, b: &PdfRect) -> [f32; 4] {
        let (x1, y1) = self.point(b.left().value, b.bottom().value);
        let (x2, y2) = self.point(b.right().value, b.top().value);
        [x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()]
    }
}
