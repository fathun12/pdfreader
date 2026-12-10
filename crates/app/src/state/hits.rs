use engine::Hit;

use super::{State, Update, View};

impl State {
    pub fn find_text(&mut self, text: &str) -> Update {
        let query = text.trim().to_string();
        if self.find.repeats(&query) {
            return self.find_step(true);
        }
        self.find.begin(query.clone());
        if let Some(worker) = &self.worker {
            worker.search(query.clone());
        }
        let hits = self.scan_hits(&query);
        self.find_arrived(&query, hits)
    }

    pub fn find_step(&mut self, forward: bool) -> Update {
        self.find.step(forward);
        self.show_hit()
    }

    pub fn find_pick(&mut self, row: usize) -> Update {
        self.find.select(row);
        self.show_hit()
    }

    pub fn find_arrived(&mut self, query: &str, hits: Vec<Hit>) -> Update {
        if self.find.add(query, hits) {
            self.show_hit()
        } else {
            self.steady()
        }
    }

    /// Kotak hasil aktif di koordinat konten: [x, y, lebar, tinggi].
    pub(super) fn mark(&self) -> Option<[f32; 4]> {
        let hit = self.find.current()?;
        let page = usize::try_from(hit.page).ok()?;
        let slot = self.layout.slot(page)?;
        let &(page_w, page_h) = self.sizes.get(page)?;
        let (sx, sy) = (slot.w / page_w.max(1.0), slot.h / page_h.max(1.0));
        let [left, bottom, right, top] = hit.rect;
        Some([
            slot.x + left * sx,
            slot.y + (page_h - top) * sy,
            (right - left) * sx,
            (top - bottom) * sy,
        ])
    }

    fn show_hit(&mut self) -> Update {
        let Some([x, y, w, _]) = self.mark() else {
            return self.steady();
        };
        let max_top = (self.layout.total() - self.view.height).max(0.0);
        let max_left = (self.layout.width() - self.view.width).max(0.0);
        let top = (y - self.view.height / 3.0).clamp(0.0, max_top);
        let left = (x + w / 2.0 - self.view.width / 2.0).clamp(0.0, max_left);
        self.settle(View {
            top,
            left,
            ..self.view
        })
    }
}
