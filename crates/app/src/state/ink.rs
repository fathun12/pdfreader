use annot::{Kind, Style};

use crate::tools::highlight::PALETTE;

use super::{State, Update};
use crate::app::OverlayItem;
use crate::overlay::ink;
use crate::tools::draw::{self, Pen, Tool, INKS, WIDTHS};
use crate::tools::eraser;

impl State {
    pub fn set_ink_color(&mut self, index: usize) {
        if index < INKS.len() {
            self.ink_color = index;
            self.tweak(|s| s.ink = index);
        }
    }

    pub fn set_width(&mut self, index: usize) {
        if index < WIDTHS.len() {
            self.pen_width = index;
            self.tweak(|s| s.width = index);
        }
    }

    pub fn set_opacity(&mut self, percent: i32) {
        let value = percent.clamp(1, 100) as u8;
        if self.tool == Tool::Pen {
            self.ink_opacity = value;
        } else {
            self.hl_opacity = value;
        }
    }

    fn brush(&self) -> (f32, [u8; 3], Style) {
        let marker = self.tool == Tool::Marker;
        if marker {
            let style = Style {
                opacity: self.hl_opacity,
                marker,
            };
            (draw::MARKER_WIDTH, PALETTE[self.color].1, style)
        } else {
            let style = Style {
                opacity: self.ink_opacity,
                marker,
            };
            (WIDTHS[self.pen_width], INKS[self.ink_color].1, style)
        }
    }

    pub fn ink_down(&mut self, x: f32, y: f32) -> Update {
        self.close_editor(true);
        self.picked = None;
        self.selection.clear();
        match self.tool {
            Tool::Pen | Tool::Marker => self.pen = self.start_pen(x, y),
            Tool::Eraser => {
                self.store.begin();
                self.erasing = None;
                self.erase_to(x, y);
            }
            Tool::Other => {}
        }
        self.refresh_overlay();
        self.steady()
    }

    pub fn ink_move(&mut self, x: f32, y: f32) -> Update {
        match self.tool {
            Tool::Pen | Tool::Marker => self.pen_to(x, y),
            Tool::Eraser => self.erase_to(x, y),
            Tool::Other => {}
        }
        self.steady()
    }

    pub fn ink_up(&mut self) -> Update {
        self.erasing = None;
        if let Some(pen) = self.pen.take() {
            self.commit(pen);
        }
        self.refresh_overlay();
        self.steady()
    }

    pub(super) fn picked_is_ink(&self) -> bool {
        self.picked
            .and_then(|id| self.store.get(id))
            .is_some_and(|a| match a.kind {
                Kind::Ink { .. } => !a.style.marker,
                Kind::Sign { .. } => true,
                _ => false,
            })
    }

    /// Pratinjau goresan yang sedang digambar, di koordinat konten.
    pub(super) fn pen_row(&self, dpr: f32) -> Option<OverlayItem> {
        let pen = self.pen.as_ref()?;
        if !self.range.contains(&pen.page) {
            return None;
        }
        let slot = self.layout.slot(pen.page)?;
        let &(pw, ph) = self.sizes.get(pen.page)?;
        let (sx, sy) = (slot.w / pw.max(1.0), slot.h / ph.max(1.0));
        let points: Vec<[f32; 2]> = pen
            .points
            .iter()
            .map(|&[x, y]| [slot.x + x * sx, slot.y + y * sy])
            .collect();
        let (width, [r, g, b], style) = self.brush();
        let a = if style.marker {
            style.alpha() / 2
        } else {
            style.alpha()
        };
        ink::preview(&points, width * sx, [r, g, b, a], dpr)
    }

    fn start_pen(&self, x: f32, y: f32) -> Option<Pen> {
        let (page, ..) = self.page_point(x, y)?;
        Some(Pen::new(page, self.point_on(page, x, y)?))
    }

    // Goresan tetap di halaman tempat ia dimulai, titiknya dijepit ke tepi halaman.
    fn pen_to(&mut self, x: f32, y: f32) {
        let Some(page) = self.pen.as_ref().map(|p| p.page) else {
            return;
        };
        let Some(point) = self.point_on(page, x, y) else {
            return;
        };
        let gap = draw::MIN_GAP / self.px_per_point(page);
        if self.pen.as_mut().is_some_and(|p| p.push(point, gap)) {
            self.refresh_overlay();
        }
    }

    fn commit(&mut self, pen: Pen) {
        let Some(&(_, height)) = self.sizes.get(pen.page) else {
            return;
        };
        let points: Vec<[f32; 2]> = pen.points.iter().map(|&[x, y]| [x, height - y]).collect();
        let (width, color, style) = self.brush();
        let kind = Kind::Ink {
            strokes: vec![points],
            width,
        };
        self.store.begin();
        self.store.add_styled(pen.page, kind, color, style);
        self.recompose(pen.page);
    }

    // Menyapu dari titik terakhir supaya goresan tidak terlewat saat mouse bergerak cepat.
    fn erase_to(&mut self, x: f32, y: f32) {
        let from = self.erasing.unwrap_or((x, y));
        self.erasing = Some((x, y));
        let mut touched: Vec<u64> = Vec::new();
        for (sx, sy) in eraser::samples(from, (x, y)) {
            let Some((page, px, py)) = self.page_point(sx, sy) else {
                continue;
            };
            let Some(&(_, height)) = self.sizes.get(page) else {
                continue;
            };
            let radius = eraser::RADIUS / self.px_per_point(page);
            for id in self.store.ink_at(page, px, height - py, radius) {
                if !touched.contains(&id) {
                    touched.push(id);
                }
            }
        }
        for id in touched {
            self.remove_annotation(id);
        }
    }

    /// Titik layar ke point halaman (asal kiri-atas) pada halaman tertentu.
    fn point_on(&self, page: usize, x: f32, y: f32) -> Option<[f32; 2]> {
        let slot = self.layout.slot(page)?;
        let &(pw, ph) = self.sizes.get(page)?;
        let (cx, cy) = (self.view.left + x, self.view.top + y);
        let px = (cx - slot.x) / slot.w.max(1.0) * pw;
        let py = (cy - slot.y) / slot.h.max(1.0) * ph;
        Some([px.clamp(0.0, pw.max(1.0)), py.clamp(0.0, ph.max(1.0))])
    }

    /// Piksel logis per point pada halaman ini.
    fn px_per_point(&self, page: usize) -> f32 {
        match (self.layout.slot(page), self.sizes.get(page)) {
            (Some(slot), Some(&(pw, _))) => slot.w / pw.max(1.0),
            _ => 1.0,
        }
    }
}
