use std::ops::Range;

const MARGIN_X: f32 = 80.0;
const MARGIN_Y: f32 = 16.0;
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
}

impl Layout {
    pub fn new(sizes: &[(f32, f32)], view_width: f32) -> Self {
        let widest = sizes.iter().map(|s| s.0).fold(1.0_f32, f32::max);
        let scale = ((view_width - 2.0 * MARGIN_X) / widest).max(0.05);
        let mut y = MARGIN_Y;
        let slots = sizes
            .iter()
            .map(|&(page_w, page_h)| {
                let (w, h) = (page_w * scale, page_h * scale);
                let slot = Slot {
                    x: (view_width - w) / 2.0,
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
        }
    }

    pub fn total(&self) -> f32 {
        self.total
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
}