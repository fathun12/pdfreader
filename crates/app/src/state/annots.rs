use annot::{Annotation, Kind};
use engine::PageBitmap;
use slint::Image;

use super::{State, Update};
use crate::app::OverlayItem;
use crate::bridge;
use crate::overlay::{self, Mark};
use crate::tools::highlight::{self, Marker, PALETTE};
use crate::tools::select;

// Toleransi klik anotasi dan jarak bingkai pilihan, dalam point.
const PICK_PAD: f32 = 2.0;

impl State {
    pub fn set_tool(&mut self, tool: &str) {
        self.marker = match tool {
            "highlight" => Some(Marker::Highlight),
            "underline" => Some(Marker::Underline),
            _ => None,
        };
    }

    pub fn set_color(&mut self, index: usize) {
        if index < PALETTE.len() {
            self.color = index;
        }
    }

    pub fn highlight_selection(&mut self) -> Update {
        self.apply_marker(Marker::Highlight);
        self.steady()
    }

    pub fn underline_selection(&mut self) -> Update {
        self.apply_marker(Marker::Underline);
        self.steady()
    }

    pub fn recolor_picked(&mut self, index: usize) -> Update {
        let color = PALETTE.get(index).map(|p| p.1);
        let page = self
            .picked
            .zip(color)
            .and_then(|(id, c)| self.store.set_color(id, c));
        if let Some(page) = page {
            self.recompose(page);
        }
        self.steady()
    }

    pub fn delete_picked(&mut self) -> Update {
        let removed = self.picked.take().and_then(|id| self.store.remove(id));
        if let Some(a) = removed {
            self.recompose(a.page);
        }
        self.refresh_overlay();
        self.steady()
    }

    /// Menandai seleksi dengan warna terpilih, lalu menghapus seleksi.
    pub(super) fn apply_marker(&mut self, marker: Marker) {
        let Some((start, end)) = self.selection.range() else {
            return;
        };
        let mut touched = Vec::new();
        for page in start.page..=end.page {
            let Some(&(_, height)) = self.sizes.get(page) else {
                continue;
            };
            let Some(text) = self.texts.get(&page) else {
                continue;
            };
            let Some((from, to)) = select::bounds(page, start, end, text.glyphs.len()) else {
                continue;
            };
            let quads = highlight::quads(text, from, to, height);
            if !quads.is_empty() {
                let color = PALETTE[self.color].1;
                self.store.add(page, marker.kind(quads), color);
                touched.push(page);
            }
        }
        self.selection.clear();
        for page in touched {
            self.recompose(page);
        }
        self.refresh_overlay();
    }

    /// Memilih anotasi teratas di titik layar; seleksi teks dihapus bila kena.
    pub(super) fn pick_at(&mut self, x: f32, y: f32) {
        self.picked = self.page_point(x, y).and_then(|(page, px, py)| {
            let &(_, height) = self.sizes.get(page)?;
            self.store.hit(page, px, height - py, PICK_PAD)
        });
        if self.picked.is_some() {
            self.selection.clear();
        }
    }

    /// Indeks palet warna anotasi terpilih; -1 bila warnanya di luar palet.
    pub(super) fn picked_color(&self) -> Option<i32> {
        let a = self.picked_annotation()?;
        Some(
            PALETTE
                .iter()
                .position(|p| p.1 == a.color)
                .map_or(-1, |i| i as i32),
        )
    }

    pub(super) fn picked_bar(&self) -> Option<[f32; 2]> {
        let a = self.picked_annotation()?;
        let [x, y, w, _] = self.picked_rects(a, 0.0)?.into_iter().next()?;
        Some([x + w / 2.0, y])
    }

    pub(super) fn picked_row(&self, dpr: f32) -> Option<OverlayItem> {
        let a = self.picked_annotation()?;
        if !self.range.contains(&a.page) {
            return None;
        }
        let rects = self.picked_rects(a, PICK_PAD)?;
        overlay::render(&rects, dpr, overlay::PICKED)
    }

    /// Gambar halaman = bitmap pdfium + tanda anotasi (Multiply).
    pub(super) fn page_image(&self, page: usize, bitmap: &PageBitmap) -> Image {
        let scale = self
            .sizes
            .get(page)
            .map_or(1.0, |s| bitmap.width as f32 / s.0.max(1.0));
        overlay::composite(bitmap, &self.page_marks(page), scale)
            .map_or_else(|| bridge::to_image(bitmap), |p| bridge::from_pixmap(&p))
    }

    fn picked_annotation(&self) -> Option<&Annotation> {
        self.store.get(self.picked?)
    }

    /// Kotak anotasi di koordinat konten, diperbesar `pad` point.
    fn picked_rects(&self, a: &Annotation, pad: f32) -> Option<Vec<[f32; 4]>> {
        let &(_, height) = self.sizes.get(a.page)?;
        let rects = a
            .kind
            .quads()
            .iter()
            .map(|q| {
                let [x, y, w, h] = annot::to_view(q, height);
                [x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad]
            })
            .collect();
        self.content_rects(a.page, rects)
    }

    fn recompose(&mut self, page: usize) {
        let Some((width, bitmap)) = self.bitmaps.get(&page).cloned() else {
            return;
        };
        let image = self.page_image(page, &bitmap);
        self.set_image(page, width, image);
    }

    fn page_marks(&self, page: usize) -> Vec<(Mark, [u8; 3])> {
        let Some(&(_, height)) = self.sizes.get(page) else {
            return Vec::new();
        };
        self.store
            .on_page(page)
            .map(|a| {
                let rects = a
                    .kind
                    .quads()
                    .iter()
                    .map(|q| annot::to_view(q, height))
                    .collect();
                let mark = match &a.kind {
                    Kind::Highlight { .. } => Mark::Fill(rects),
                    Kind::Underline { .. } => Mark::Line(rects),
                };
                (mark, a.color)
            })
            .collect()
    }
}
