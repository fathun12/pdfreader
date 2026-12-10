use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use engine::{PageBitmap, PageSize};
use slint::{Image, Model, ModelRc, VecModel};

use crate::app::ThumbItem;
use crate::bridge;

/// Lebar render thumbnail. Sengaja bukan kelipatan 64 supaya tidak sama
/// dengan lebar render halaman utama (state.rs membedakan event dari lebar ini).
pub const WIDTH: u32 = 260;
const SHOWN: f32 = 140.0;
const LABEL: f32 = 30.0;
const GAP: f32 = 12.0;
const PAD: f32 = 12.0;

#[derive(Default)]
pub struct Thumbs {
    tops: Vec<f32>,
    heights: Vec<f32>,
    total: f32,
    view: (f32, f32),
    open: bool,
    range: Range<usize>,
    images: HashMap<usize, Image>,
    model: Rc<VecModel<ThumbItem>>,
}

impl Thumbs {
    pub fn model(&self) -> ModelRc<ThumbItem> {
        ModelRc::from(Rc::clone(&self.model))
    }

    pub fn total(&self) -> f32 {
        self.total
    }

    pub fn reset(&mut self, sizes: &[PageSize]) {
        self.heights = sizes.iter().map(|&(w, h)| SHOWN * h / w.max(1.0)).collect();
        let mut y = PAD;
        self.tops = self
            .heights
            .iter()
            .map(|h| {
                let top = y;
                y += h + LABEL + GAP;
                top
            })
            .collect();
        self.total = y + PAD - GAP;
        self.images.clear();
        self.range = 0..0;
        self.refresh();
    }

    /// Mengembalikan true bila rentang thumbnail yang terlihat berubah.
    pub fn set_view(&mut self, top: f32, height: f32) -> bool {
        self.view = (top, height);
        self.open = height > 0.0;
        self.refresh()
    }

    pub fn close(&mut self) {
        self.open = false;
        self.refresh();
    }

    /// Thumbnail yang terlihat tapi belum punya gambar: (halaman dari 0, lebar px).
    pub fn wanted(&self) -> Vec<(i32, u32)> {
        self.range
            .clone()
            .filter(|p| !self.images.contains_key(p))
            .map(|p| (p as i32, WIDTH))
            .collect()
    }

    pub fn rendered(&mut self, page: usize, bitmap: &PageBitmap) {
        if !self.range.contains(&page) || self.images.contains_key(&page) {
            return;
        }
        self.images.insert(page, bridge::to_image(bitmap));
        if let Some(row) = self.row(page) {
            self.model.set_row_data(page - self.range.start, row);
        }
    }

    fn refresh(&mut self) -> bool {
        let range = if self.open { self.visible() } else { 0..0 };
        if range == self.range {
            return false;
        }
        self.range = range;
        self.images.retain(|page, _| self.range.contains(page));
        let rows: Vec<ThumbItem> = self.range.clone().filter_map(|p| self.row(p)).collect();
        self.model.set_vec(rows);
        true
    }

    fn visible(&self) -> Range<usize> {
        let (top, height) = self.view;
        let (from, to) = (top - height, top + 2.0 * height);
        let start = self.tops.partition_point(|&t| t < from).saturating_sub(1);
        let end = self.tops.partition_point(|&t| t <= to);
        start..end
    }

    fn row(&self, page: usize) -> Option<ThumbItem> {
        let (y, h) = (*self.tops.get(page)?, *self.heights.get(page)?);
        let image = self.images.get(&page).cloned();
        Some(ThumbItem {
            y,
            w: SHOWN,
            h,
            label: LABEL,
            page: page as i32 + 1,
            ready: image.is_some(),
            source: image.unwrap_or_default(),
        })
    }
}
