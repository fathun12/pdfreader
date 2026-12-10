use std::ops::Range;

pub const MARGIN_X: f32 = 80.0;
pub const MARGIN_Y: f32 = 16.0;
pub const MIN_SCALE: f32 = 0.1;
pub const MAX_SCALE: f32 = 500.0 / 75.0;
const GAP: f32 = 12.0;

pub struct Slot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Default)]
pub struct Layout {
    slots: Vec<Slot>,
    total: f32,
    width: f32,
}

/// Lebar dan tinggi terbesar di antara semua halaman, dalam point.
pub fn extent(sizes: &[(f32, f32)]) -> (f32, f32) {
    sizes
        .iter()
        .fold((1.0_f32, 1.0_f32), |(w, h), s| (w.max(s.0), h.max(s.1)))
}

/// Skala fit-width dan fit-page (piksel per point).
pub fn fit_scales(extent: (f32, f32), view_w: f32, view_h: f32) -> (f32, f32) {
    let by_width = (view_w - 2.0 * MARGIN_X) / extent.0;
    let by_height = (view_h - 2.0 * MARGIN_Y) / extent.1;
    (by_width, by_width.min(by_height))
}

impl Layout {
    pub fn new(sizes: &[(f32, f32)], scale: f32, view_width: f32) -> Self {
        let width = (extent(sizes).0 * scale + 2.0 * MARGIN_X).max(view_width);
        let mut y = MARGIN_Y;
        let slots = sizes
            .iter()
            .map(|&(page_w, page_h)| {
                let (w, h) = (page_w * scale, page_h * scale);
                let slot = Slot {
                    x: (width - w) / 2.0,
                    y,
                    w,
                    h,
                };
                y += h + GAP;
                slot
            })
            .collect();
        Self {
            slots,
            total: y + MARGIN_Y - GAP,
            width,
        }
    }

    pub fn total(&self) -> f32 {
        self.total
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn slot(&self, page: usize) -> Option<&Slot> {
        self.slots.get(page)
    }

    /// Halaman yang menyentuh area layar ditambah `margin` di atas dan bawah.
    pub fn visible(&self, top: f32, height: f32, margin: f32) -> Range<usize> {
        let (from, to) = (top - margin, top + height + margin);
        let start = self.slots.partition_point(|s| s.y + s.h < from);
        let end = self.slots.partition_point(|s| s.y <= to);
        start..end
    }

    /// Titik y dokumen sebagai (halaman, pecahan tinggi halaman).
    pub fn locate(&self, y: f32) -> (usize, f32) {
        let last = self.slots.len().saturating_sub(1);
        let page = self.slots.partition_point(|s| s.y + s.h < y).min(last);
        match self.slots.get(page) {
            Some(s) => (page, (y - s.y) / s.h.max(1.0)),
            None => (0, 0.0),
        }
    }

    pub fn position(&self, page: usize, frac: f32) -> f32 {
        self.slots.get(page).map_or(0.0, |s| s.y + frac * s.h)
    }
}
