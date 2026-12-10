use annot::{Annotation, Kind};

use super::{State, Update};
use crate::app::OverlayItem;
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
            }
        }
        self.selection.clear();
        self.refresh_overlay();
    }

    pub(super) fn highlight_rows(&self, dpr: f32) -> Vec<OverlayItem> {
        self.range
            .clone()
            .flat_map(|page| self.store.on_page(page))
            .filter_map(|a| self.annot_item(a, dpr))
            .collect()
    }

    fn annot_item(&self, a: &Annotation, dpr: f32) -> Option<OverlayItem> {
        let &(_, height) = self.sizes.get(a.page)?;
        let Kind::Highlight { quads } = &a.kind;
        let rects = quads.iter().map(|q| annot::to_view(q, height)).collect();
        let rects = self.content_rects(a.page, rects)?;
        overlay::render(&rects, dpr, overlay::highlight(a.color))
    }
}
