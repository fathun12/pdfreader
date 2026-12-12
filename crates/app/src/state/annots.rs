use annot::{Annotation, Kind};
use engine::PageBitmap;
use slint::Image;

use super::{State, Update};
use crate::app::OverlayItem;
use crate::bridge;
use crate::overlay::{self, Mark};
use crate::tools::draw::{self, Tool};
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
        self.tool = Tool::from_id(tool);
        self.place_tool(tool);
        self.erasing = None;
        if self.pen.take().is_some() {
            self.refresh_overlay();
        }
    }

    pub fn set_color(&mut self, index: usize) {
        if index < PALETTE.len() {
            self.color = index;
            self.tweak(|s| s.highlight = index);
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
        let color = self
            .picked_annotation()
            .and_then(|a| draw::palette(a).get(index))
            .map(|p| p.1);
        self.store.begin();
        let page = self
            .picked
            .zip(color)
            .and_then(|(id, c)| self.store.set_color(id, c));
        if let Some(page) = page {
            self.recompose(page);
            self.refresh_comments();
        }
        self.steady()
    }

    pub fn delete_picked(&mut self) -> Update {
        if let Some(id) = self.picked {
            self.store.begin();
            self.remove_annotation(id);
        }
        self.steady()
    }

    pub(super) fn remove_annotation(&mut self, id: u64) {
        if self.edit.as_ref().is_some_and(|e| e.id == id) {
            self.edit = None;
        }
        if self.picked == Some(id) {
            self.picked = None;
        }
        if let Some(a) = self.store.remove(id) {
            self.recompose(a.page);
        }
        self.refresh_overlay();
        self.refresh_comments();
    }

    /// Menandai seleksi dengan warna terpilih, lalu menghapus seleksi.
    /// Mengembalikan id anotasi pertama yang dibuat.
    pub(super) fn apply_marker(&mut self, marker: Marker) -> Option<u64> {
        let (start, end) = self.selection.range()?;
        let mut first = None;
        let mut touched = Vec::new();
        self.store.begin();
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
                let style = annot::Style {
                    opacity: self.hl_opacity,
                    marker: false,
                };
                let id = self
                    .store
                    .add_styled(page, marker.kind(quads), color, style);
                first.get_or_insert(id);
                touched.push(page);
            }
        }
        self.selection.clear();
        for page in touched {
            self.recompose(page);
        }
        self.refresh_overlay();
        first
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
            draw::palette(a)
                .iter()
                .position(|p| p.1 == a.color)
                .map_or(-1, |i| i as i32),
        )
    }

    pub(super) fn picked_bar(&self) -> Option<[f32; 2]> {
        let a = self.picked_annotation()?;
        if matches!(a.kind, Kind::Art { .. }) {
            return None;
        }
        let [x, y, w, _] = self.annotation_rects(a, 0.0)?.into_iter().next()?;
        Some([x + w / 2.0, y])
    }

    pub(super) fn picked_row(&self, dpr: f32) -> Option<OverlayItem> {
        let a = self.picked_annotation()?;
        if !self.range.contains(&a.page) {
            return None;
        }
        let rects = self.annotation_rects(a, PICK_PAD)?;
        overlay::render(&rects, dpr, overlay::PICKED)
    }

    /// Gambar halaman = bitmap pdfium + tanda anotasi.
    pub(super) fn page_image(&self, page: usize, bitmap: &PageBitmap) -> Image {
        let scale = self
            .sizes
            .get(page)
            .map_or(1.0, |s| bitmap.width as f32 / s.0.max(1.0));
        overlay::composite(bitmap, &self.page_marks(page, 0.0), scale)
            .map_or_else(|| bridge::to_image(bitmap), |p| bridge::from_pixmap(&p))
    }

    /// Strip halaman mulai dari baris piksel `y`: tanda digeser ke atas sejauh `y`.
    pub(super) fn strip_image(&self, page: usize, y: u32, bitmap: &PageBitmap) -> Image {
        let scale = self
            .sizes
            .get(page)
            .map_or(1.0, |s| bitmap.width as f32 / s.0.max(1.0));
        let marks = self.page_marks(page, y as f32 / scale);
        overlay::composite(bitmap, &marks, scale)
            .map_or_else(|| bridge::to_image(bitmap), |p| bridge::from_pixmap(&p))
    }

    /// Kotak anotasi di koordinat konten, diperbesar `pad` point.
    pub(super) fn annotation_rects(&self, a: &Annotation, pad: f32) -> Option<Vec<[f32; 4]>> {
        let &(_, height) = self.sizes.get(a.page)?;
        let rects = a
            .kind
            .bounds()
            .iter()
            .map(|q| {
                let [x, y, w, h] = annot::to_view(q, height);
                [x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad]
            })
            .collect();
        self.content_rects(a.page, rects)
    }

    pub(super) fn recompose(&mut self, page: usize) {
        self.recompose_strips(page);
        let Some((width, bitmap)) = self.bitmaps.get(&page).cloned() else {
            return;
        };
        let image = self.page_image(page, &bitmap);
        self.set_image(page, width, image);
    }

    fn picked_annotation(&self) -> Option<&Annotation> {
        self.store.get(self.picked?)
    }

    // Catatan digambar paling akhir supaya ikonnya di atas sorotan.
    fn page_marks(&self, page: usize, dy: f32) -> Vec<(Mark, [u8; 4])> {
        let Some(&(_, height)) = self.sizes.get(page) else {
            return Vec::new();
        };
        let mut marks: Vec<(Mark, [u8; 4])> = self
            .store
            .on_page(page)
            .map(|a| {
                let rects = a
                    .kind
                    .bounds()
                    .iter()
                    .map(|q| {
                        let [x, y, w, h] = annot::to_view(q, height);
                        [x, y - dy, w, h]
                    })
                    .collect();
                let mark = match &a.kind {
                    Kind::Highlight { .. } => Mark::Fill(rects),
                    Kind::Underline { .. } => Mark::Line(rects),
                    Kind::Note { .. } => Mark::Note(rects),
                    Kind::Sign { strokes } => Mark::Sign {
                        strokes: strokes
                            .iter()
                            .map(|s| s.iter().map(|&[x, y, w]| [x, height - y - dy, w]).collect())
                            .collect(),
                    },
                    Kind::Art { art, size, at } => Mark::Art {
                        art: art.clone(),
                        m: at.matrix(*size, |p| [p[0], height - p[1] - dy]),
                    },
                    Kind::Ink { strokes, width } => Mark::Ink {
                        strokes: strokes
                            .iter()
                            .map(|s| s.iter().map(|&[x, y]| [x, height - y - dy]).collect())
                            .collect(),
                        width: *width,
                        marker: a.style.marker,
                    },
                };
                let [r, g, b] = a.color;
                (mark, [r, g, b, a.style.alpha()])
            })
            .collect();
        marks.sort_by_key(|(m, _)| matches!(m, Mark::Note(_)));
        marks
    }
}
