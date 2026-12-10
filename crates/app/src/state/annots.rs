use annot::Kind;
use engine::PageBitmap;
use slint::Image;

use super::{State, Update};
use crate::bridge;
use crate::overlay;
use crate::tools::highlight::{self, PALETTE};
use crate::tools::select;

impl State {
    pub fn set_tool(&mut self, tool: &str) {
        self.highlighting = tool == "highlight";
    }

    pub fn set_color(&mut self, index: usize) {
        if index < PALETTE.len() {
            self.color = index;
        }
    }

    pub fn highlight_selection(&mut self) -> Update {
        self.apply_highlight();
        self.steady()
    }

    /// Menyorot seleksi dengan warna terpilih, lalu menghapus seleksi.
    pub(super) fn apply_highlight(&mut self) {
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
                self.store.add(page, Kind::Highlight { quads }, color);
                touched.push(page);
            }
        }
        self.selection.clear();
        for page in touched {
            self.recompose(page);
        }
        self.refresh_overlay();
    }

    /// Gambar halaman = bitmap pdfium + highlight (Multiply).
    pub(super) fn page_image(&self, page: usize, bitmap: &PageBitmap) -> Image {
        let scale = self
            .sizes
            .get(page)
            .map_or(1.0, |s| bitmap.width as f32 / s.0.max(1.0));
        overlay::composite(bitmap, &self.page_highlights(page), scale)
            .map_or_else(|| bridge::to_image(bitmap), |p| bridge::from_pixmap(&p))
    }

    fn recompose(&mut self, page: usize) {
        let Some((width, bitmap)) = self.bitmaps.get(&page).cloned() else {
            return;
        };
        let image = self.page_image(page, &bitmap);
        self.set_image(page, width, image);
    }

    fn page_highlights(&self, page: usize) -> Vec<(Vec<[f32; 4]>, [u8; 3])> {
        let Some(&(_, height)) = self.sizes.get(page) else {
            return Vec::new();
        };
        self.store
            .on_page(page)
            .map(|a| {
                let Kind::Highlight { quads } = &a.kind;
                let rects = quads.iter().map(|q| annot::to_view(q, height)).collect();
                (rects, a.color)
            })
            .collect()
    }
}
