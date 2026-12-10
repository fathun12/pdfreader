use engine::{Glyph, PageText};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Caret {
    pub page: usize,
    pub index: usize,
}

#[derive(Default)]
pub struct Selection {
    anchor: Option<Caret>,
    focus: Option<Caret>,
}

impl Selection {
    pub fn start(&mut self, caret: Option<Caret>) {
        self.anchor = caret;
        self.focus = caret;
    }

    /// True bila ujung seleksi berpindah.
    pub fn extend(&mut self, caret: Caret) -> bool {
        if self.anchor.is_none() || self.focus == Some(caret) {
            return false;
        }
        self.focus = Some(caret);
        true
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn focus(&self) -> Option<Caret> {
        self.focus
    }

    /// Awal dan akhir (urut baca), keduanya termasuk. Kosong bila hanya satu titik.
    pub fn range(&self) -> Option<(Caret, Caret)> {
        let (a, f) = (self.anchor?, self.focus?);
        if a == f {
            return None;
        }
        Some(if a <= f { (a, f) } else { (f, a) })
    }
}

/// Karakter terdekat dari titik (x, y) dalam point halaman, asal kiri-atas.
pub fn hit(text: &PageText, x: f32, y: f32) -> Option<usize> {
    let line = text
        .lines
        .iter()
        .map(|l| (gap_y(&text.glyphs[l.clone()], y), l))
        .min_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    text.glyphs[line.clone()]
        .iter()
        .enumerate()
        .min_by(|a, b| gap_x(&a.1.rect, x).total_cmp(&gap_x(&b.1.rect, x)))
        .map(|(i, _)| line.start + i)
}

fn gap_y(glyphs: &[Glyph], y: f32) -> f32 {
    let (top, bottom) = glyphs.iter().fold((f32::MAX, f32::MIN), |(t, b), g| {
        (t.min(g.rect[1]), b.max(g.rect[1] + g.rect[3]))
    });
    distance(y, top, bottom)
}

fn gap_x(rect: &[f32; 4], x: f32) -> f32 {
    distance(x, rect[0], rect[0] + rect[2])
}

fn distance(v: f32, low: f32, high: f32) -> f32 {
    if v < low {
        low - v
    } else if v > high {
        v - high
    } else {
        0.0
    }
}

/// Rentang karakter terpilih (from, to) di satu halaman, termasuk kedua ujung.
pub fn bounds(page: usize, start: Caret, end: Caret, len: usize) -> Option<(usize, usize)> {
    if page < start.page || page > end.page {
        return None;
    }
    let last = len.checked_sub(1)?;
    let from = if page == start.page { start.index } else { 0 };
    let to = if page == end.page { end.index } else { last }.min(last);
    (from <= to).then_some((from, to))
}

/// Satu kotak [x, y, lebar, tinggi] per baris, dalam point halaman.
pub fn line_rects(text: &PageText, from: usize, to: usize) -> Vec<[f32; 4]> {
    text.lines
        .iter()
        .filter_map(|line| {
            let (lo, hi) = (line.start.max(from), (line.end - 1).min(to));
            (lo <= hi).then(|| union(&text.glyphs[lo..=hi]))
        })
        .collect()
}

fn union(glyphs: &[Glyph]) -> [f32; 4] {
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for g in glyphs {
        let [x, y, w, h] = g.rect;
        r = [r[0].min(x), r[1].min(y), r[2].max(x + w), r[3].max(y + h)];
    }
    [r[0], r[1], r[2] - r[0], r[3] - r[1]]
}

/// Teks terpilih, satu string per baris.
pub fn lines_text(text: &PageText, from: usize, to: usize) -> Vec<String> {
    text.lines
        .iter()
        .filter_map(|line| {
            let (lo, hi) = (line.start.max(from), (line.end - 1).min(to));
            (lo <= hi).then(|| {
                let s: String = text.glyphs[lo..=hi].iter().map(|g| g.ch).collect();
                s.trim_end().to_string()
            })
        })
        .collect()
}
