//! Zoom besar: halaman yang lebarnya di atas batas render dibuat dari strip.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use engine::{full_height, PageBitmap, Task};
use slint::{Image, Model, ModelRc, VecModel};

use super::{State, MAX_RENDER_WIDTH};
use crate::app::StripItem;

const STRIP_H: u32 = 512;
// Bitmap latar murah di bawah strip; terlihat hanya selagi strip belum datang.
const BACKDROP_WIDTH: u32 = 1200;

// Halaman, lebar piksel, y, tinggi.
type Want = (usize, u32, u32, u32);

pub(super) struct Strip {
    width: u32,
    bitmap: Arc<PageBitmap>,
    image: Image,
}

impl State {
    /// Lebar piksel fisik halaman bila harus dirender per strip.
    pub(super) fn strip_width(&self, page: usize) -> Option<u32> {
        let slot = self.layout.slot(page)?;
        let px = (self.snap(slot.w) * self.dpr()).round();
        (px > MAX_RENDER_WIDTH).then_some(px as u32)
    }

    /// Lebar render halaman utuh: bitmap latar bila halaman memakai strip.
    pub(super) fn page_width(&self, page: usize) -> Option<u32> {
        let slot = self.layout.slot(page)?;
        Some(if self.strip_width(page).is_some() {
            BACKDROP_WIDTH
        } else {
            self.pixel_width(self.snap(slot.w))
        })
    }

    /// Strip yang perlu dirender (terdekat ke tengah layar dulu); membuang yang tak terpakai.
    pub(super) fn strip_tasks(&mut self) -> Vec<Task> {
        let center = self.view.top + self.view.height / 2.0;
        let mut list = self.strip_list();
        self.strip_want = list.iter().map(|w| (w.0, w.2)).collect();
        self.prune_strips();
        list.sort_by(|a, b| {
            self.strip_gap(a, center)
                .total_cmp(&self.strip_gap(b, center))
        });
        list.into_iter()
            .filter(|w| !self.strips.get(&(w.0, w.2)).is_some_and(|s| s.width == w.1))
            .map(|w| Task::strip(w.0 as i32, w.1, w.2, w.3))
            .collect()
    }

    /// Daftar strip yang dibutuhkan berubah karena gulir.
    pub(super) fn strips_moved(&self) -> bool {
        let keys: Vec<(usize, u32)> = self.strip_list().iter().map(|w| (w.0, w.2)).collect();
        keys != self.strip_want
    }

    pub fn strip_rendered(&mut self, page: i32, width: u32, y: u32, bitmap: Arc<PageBitmap>) {
        let Ok(page) = usize::try_from(page) else {
            return;
        };
        let wanted = self.strip_width(page) == Some(width) && self.strip_want.contains(&(page, y));
        let loaded = self
            .strips
            .get(&(page, y))
            .is_some_and(|s| s.width == width);
        if !wanted || loaded {
            return;
        }
        let image = self.strip_image(page, y, &bitmap);
        self.strips.insert(
            (page, y),
            Strip {
                width,
                bitmap,
                image,
            },
        );
        self.settle_strips(page, width);
        self.refresh_row(page);
    }

    /// Strip halaman ini untuk baris Slint. Strip berlebar lama diskalakan
    /// sampai strip baru tiba, supaya zoom tidak berkedip.
    pub(super) fn strip_items(&self, page: usize) -> ModelRc<StripItem> {
        let Some(width) = self.strip_width(page) else {
            return ModelRc::default();
        };
        let dpr = self.dpr();
        let items: Vec<StripItem> = self
            .strips
            .iter()
            .filter(|((p, _), _)| *p == page)
            .map(|((_, y), s)| {
                let k = width as f32 / s.width.max(1) as f32 / dpr;
                StripItem {
                    y: *y as f32 * k,
                    h: s.bitmap.height as f32 * k,
                    source: s.image.clone(),
                }
            })
            .collect();
        ModelRc::from(Rc::new(VecModel::from(items)))
    }

    /// Menempel ulang anotasi ke strip halaman ini.
    pub(super) fn recompose_strips(&mut self, page: usize) {
        let keys: Vec<u32> = self
            .strips
            .keys()
            .filter(|k| k.0 == page)
            .map(|k| k.1)
            .collect();
        if keys.is_empty() {
            return;
        }
        for y in keys {
            let Some(bitmap) = self.strips.get(&(page, y)).map(|s| Arc::clone(&s.bitmap)) else {
                continue;
            };
            let image = self.strip_image(page, y, &bitmap);
            if let Some(strip) = self.strips.get_mut(&(page, y)) {
                strip.image = image;
            }
        }
        self.refresh_row(page);
    }

    fn refresh_row(&self, page: usize) {
        if !self.range.contains(&page) {
            return;
        }
        if let Some(item) = self.row(page) {
            self.model.set_row_data(page - self.range.start, item);
        }
    }

    fn strip_list(&self) -> Vec<Want> {
        let dpr = self.dpr();
        let unit = STRIP_H as f32;
        let mut list = Vec::new();
        for page in self.range.clone() {
            let (Some(width), Some(slot), Some(&(pw, ph))) = (
                self.strip_width(page),
                self.layout.slot(page),
                self.sizes.get(page),
            ) else {
                continue;
            };
            let full = full_height(width, pw, ph);
            let top = (self.view.top - slot.y) * dpr / unit;
            let bottom = (self.view.top + self.view.height - slot.y) * dpr / unit;
            if bottom + 1.0 < 0.0 {
                continue;
            }
            let first = (top.floor() - 1.0).max(0.0) as u32;
            let last = (bottom.floor() + 1.0).max(0.0) as u32;
            for index in first..=last {
                let y = index * STRIP_H;
                if y >= full {
                    break;
                }
                list.push((page, width, y, STRIP_H.min(full - y)));
            }
        }
        list
    }

    fn strip_gap(&self, want: &Want, center: f32) -> f32 {
        let top = self.layout.slot(want.0).map_or(0.0, |s| s.y);
        (top + (want.2 as f32 + want.3 as f32 / 2.0) / self.dpr() - center).abs()
    }

    // Strip berlebar sekarang yang tidak diminta lagi dibuang; yang berlebar lama
    // tetap sampai `settle_strips`.
    fn prune_strips(&mut self) {
        let widths: HashMap<usize, u32> = self
            .range
            .clone()
            .filter_map(|p| Some((p, self.strip_width(p)?)))
            .collect();
        let before = self.strips.len();
        let want = &self.strip_want;
        self.strips.retain(|&(page, y), strip| {
            widths
                .get(&page)
                .is_some_and(|&w| strip.width != w || want.contains(&(page, y)))
        });
        if self.strips.len() != before {
            for page in self.range.clone() {
                self.refresh_row(page);
            }
        }
    }

    // Semua strip yang diminta halaman ini sudah berlebar baru: strip lama dibuang.
    fn settle_strips(&mut self, page: usize, width: u32) {
        let ready = self
            .strip_want
            .iter()
            .filter(|k| k.0 == page)
            .all(|k| self.strips.get(k).is_some_and(|s| s.width == width));
        if !ready {
            return;
        }
        let want = &self.strip_want;
        self.strips
            .retain(|&(p, y), s| p != page || (s.width == width && want.contains(&(p, y))));
    }
}
