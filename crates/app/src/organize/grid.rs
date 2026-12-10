use std::ops::Range;

use engine::PageSize;

pub const BOX_W: f32 = 150.0;
pub const BOX_H: f32 = 200.0;
pub const LABEL: f32 = 30.0;
const GAP: f32 = 18.0;
const SIDE: f32 = 28.0;
// Ruang di atas untuk toolbar melayang.
const TOP: f32 = 76.0;
const COL: f32 = BOX_W + GAP;
const ROW: f32 = BOX_H + LABEL + GAP;

/// Tata letak grid di koordinat konten, dihitung dari lebar area.
#[derive(Clone, Copy)]
pub struct Grid {
    cols: usize,
    left: f32,
}

/// Tempat sisip hasil seretan: celah tujuan dan garis penanda (x, y, tinggi).
#[derive(Clone, Copy)]
pub struct Slot {
    pub gap: usize,
    pub caret: (f32, f32, f32),
}

impl Grid {
    pub fn new(width: f32) -> Self {
        let cols = ((width - 2.0 * SIDE + GAP) / COL).floor().max(1.0) as usize;
        let used = cols as f32 * COL - GAP;
        Self {
            cols,
            left: ((width - used) / 2.0).max(0.0),
        }
    }

    pub fn height(&self, count: usize) -> f32 {
        let rows = count.div_ceil(self.cols).max(1);
        TOP + rows as f32 * ROW - GAP + SIDE
    }

    pub fn pos(&self, index: usize) -> (f32, f32) {
        let (row, col) = (index / self.cols, index % self.cols);
        (self.left + col as f32 * COL, TOP + row as f32 * ROW)
    }

    /// Indeks yang terlihat ditambah satu baris cadangan di atas dan bawah.
    pub fn visible(&self, top: f32, height: f32, count: usize) -> Range<usize> {
        let row = |y: f32| ((y - TOP) / ROW).floor().max(0.0) as usize;
        let first = row(top).saturating_sub(1);
        let last = row(top + height) + 2;
        (first * self.cols).min(count)..(last * self.cols).min(count)
    }

    pub fn cell_at(&self, x: f32, y: f32, count: usize) -> Option<usize> {
        let (fx, fy) = (x - self.left, y - TOP);
        if fx < 0.0 || fy < 0.0 {
            return None;
        }
        let (col, row) = ((fx / COL) as usize, (fy / ROW) as usize);
        let inside = fx - col as f32 * COL <= BOX_W && fy - row as f32 * ROW <= BOX_H + LABEL;
        let index = row * self.cols + col;
        (col < self.cols && inside && index < count).then_some(index)
    }

    pub fn slot_at(&self, x: f32, y: f32, count: usize) -> Option<Slot> {
        let last = count.checked_sub(1)?;
        let col = (((x - self.left) / COL).floor().max(0.0) as usize).min(self.cols - 1);
        let row = ((y - TOP) / ROW).floor().max(0.0) as usize;
        let index = (row * self.cols + col).min(last);
        let (cx, cy) = self.pos(index);
        let after = x > cx + BOX_W / 2.0;
        let edge = if after {
            cx + BOX_W + GAP / 2.0
        } else {
            cx - GAP / 2.0
        };
        Some(Slot {
            gap: index + usize::from(after),
            caret: (edge, cy, BOX_H),
        })
    }
}

/// Posisi dan ukuran halaman di dalam kotak sel: (x, y, lebar, tinggi).
pub fn fit((w, h): PageSize) -> (f32, f32, f32, f32) {
    let scale = (BOX_W / w.max(1.0)).min(BOX_H / h.max(1.0));
    let (pw, ph) = (w * scale, h * scale);
    ((BOX_W - pw) / 2.0, (BOX_H - ph) / 2.0, pw, ph)
}
