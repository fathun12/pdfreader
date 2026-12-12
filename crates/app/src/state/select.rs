use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use engine::PageText;
use slint::ModelRc;

use super::{State, Update};
use crate::app::OverlayItem;
use crate::overlay;
use crate::tools::select::{self, Caret};

// Gerak mouse di bawah ambang ini dihitung klik, bukan drag.
const CLICK_SLOP: f32 = 3.0;

impl State {
    pub fn overlay_model(&self) -> ModelRc<OverlayItem> {
        ModelRc::from(Rc::clone(&self.overlays))
    }

    pub fn text_arrived(&mut self, page: i32, text: Arc<PageText>) -> Update {
        if let Ok(page) = usize::try_from(page) {
            let text = self.scans.resolve(page, text);
            self.texts.insert(page, text);
        }
        self.steady()
    }

    // Dikirim sebelum perintah render: perintah baru di tengah render membuang sisanya.
    pub(super) fn request_texts(&mut self) {
        let Some(worker) = &self.worker else { return };
        for page in self.range.clone() {
            if !self.texts.contains_key(&page) && self.asked.insert(page) {
                worker.text(page as i32);
            }
        }
    }

    pub fn select_down(&mut self, x: f32, y: f32) -> Update {
        self.close_editor(true);
        self.dragging = true;
        self.press = Some((x, y));
        self.picked = None;
        let caret = self.caret_at(x, y);
        self.selection.start(caret);
        self.refresh_overlay();
        self.steady()
    }

    pub fn select_move(&mut self, x: f32, y: f32) -> Update {
        if self
            .press
            .is_some_and(|(px, py)| (x - px).hypot(y - py) > CLICK_SLOP)
        {
            self.press = None;
        }
        if self.dragging {
            if let Some(caret) = self.caret_at(x, y) {
                if self.selection.extend(caret) {
                    self.refresh_overlay();
                }
            }
        }
        self.steady()
    }

    /// Klik memilih anotasi; drag membuat seleksi (dan tanda bila alat sorot/garis bawah aktif).
    pub fn select_up(&mut self) -> Update {
        self.dragging = false;
        if let Some((x, y)) = self.press.take() {
            self.pick_at(x, y);
        }
        if let (None, Some(marker)) = (self.picked, self.marker) {
            self.apply_marker(marker);
        }
        self.refresh_overlay();
        self.steady()
    }

    pub fn select_clear(&mut self) -> Update {
        self.place.armed = None;
        self.place.drag = None;
        self.close_editor(true);
        self.dragging = false;
        self.press = None;
        self.picked = None;
        self.selection.clear();
        self.refresh_overlay();
        self.steady()
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection.range()?;
        let lines: Vec<String> = (start.page..=end.page)
            .filter_map(|page| {
                let text = self.texts.get(&page)?;
                let (from, to) = select::bounds(page, start, end, text.glyphs.len())?;
                Some(select::lines_text(text, from, to))
            })
            .flatten()
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Halaman yang tercakup seleksi; teksnya tidak boleh dibuang dari cache.
    pub(super) fn selected_pages(&self) -> Range<usize> {
        self.selection
            .range()
            .map_or(0..0, |(s, e)| s.page..e.page + 1)
    }

    pub(super) fn refresh_overlay(&mut self) {
        let rows = self.overlay_rows();
        self.overlays.set_vec(rows);
    }

    /// Posisi toolbar (x tengah, y atas) di koordinat konten; hilang saat drag.
    pub(super) fn bar(&self) -> Option<[f32; 2]> {
        if self.dragging || self.edit.is_some() {
            return None;
        }
        if self.picked.is_some() {
            return self.picked_bar();
        }
        self.selection.range()?;
        let focus = self.selection.focus()?;
        let [x, y, w, h] = self.texts.get(&focus.page)?.glyphs.get(focus.index)?.rect;
        let [cx, cy, _, _] = self
            .content_rects(focus.page, vec![[x + w / 2.0, y, 0.0, h]])?
            .first()
            .copied()?;
        Some([cx, cy])
    }

    fn overlay_rows(&self) -> Vec<OverlayItem> {
        let dpr = self.dpr();
        let mut rows = self.selection_rows(dpr);
        rows.extend(self.picked_row(dpr));
        rows.extend(self.pen_row(dpr));
        rows.extend(self.retype_row(dpr));
        rows
    }

    fn selection_rows(&self, dpr: f32) -> Vec<OverlayItem> {
        let Some((start, end)) = self.selection.range() else {
            return Vec::new();
        };
        self.range
            .clone()
            .filter_map(|page| {
                let text = self.texts.get(&page)?;
                let (from, to) = select::bounds(page, start, end, text.glyphs.len())?;
                let rects = self.content_rects(page, select::line_rects(text, from, to))?;
                overlay::render(&rects, dpr, overlay::SELECTION)
            })
            .collect()
    }

    /// Kotak dalam point halaman ke koordinat konten logis.
    pub(super) fn content_rects(&self, page: usize, rects: Vec<[f32; 4]>) -> Option<Vec<[f32; 4]>> {
        let slot = self.layout.slot(page)?;
        let &(pw, ph) = self.sizes.get(page)?;
        let (sx, sy) = (slot.w / pw.max(1.0), slot.h / ph.max(1.0));
        Some(
            rects
                .into_iter()
                .map(|[x, y, w, h]| [slot.x + x * sx, slot.y + y * sy, w * sx, h * sy])
                .collect(),
        )
    }

    /// Titik layar ke (halaman, x, y) dalam point asal kiri-atas.
    /// Halaman terdekat dipakai bila titik jatuh di sela halaman.
    pub(super) fn page_point(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        let (cx, cy) = (self.view.left + x, self.view.top + y);
        let page = self
            .range
            .clone()
            .min_by(|&a, &b| self.gap(a, cy).total_cmp(&self.gap(b, cy)))?;
        let slot = self.layout.slot(page)?;
        let &(pw, ph) = self.sizes.get(page)?;
        let px = (cx - slot.x) / slot.w.max(1.0) * pw;
        let py = (cy - slot.y) / slot.h.max(1.0) * ph;
        Some((page, px, py))
    }

    fn caret_at(&self, x: f32, y: f32) -> Option<Caret> {
        let (page, px, py) = self.page_point(x, y)?;
        let text = self.texts.get(&page)?;
        Some(Caret {
            page,
            index: select::hit(text, px, py)?,
        })
    }

    fn gap(&self, page: usize, y: f32) -> f32 {
        self.layout.slot(page).map_or(f32::MAX, |s| {
            if y < s.y {
                s.y - y
            } else if y > s.y + s.h {
                y - s.y - s.h
            } else {
                0.0
            }
        })
    }
}
