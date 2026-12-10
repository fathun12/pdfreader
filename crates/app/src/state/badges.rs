use std::rc::Rc;

use annot::Kind;
use slint::{Model, ModelRc};

use super::{State, Update};
use crate::app::BadgeItem;

// Ikon komentar di margin kanan kertas, dalam piksel logis (koordinat konten).
const BADGE_SIZE: f32 = 24.0;
const BADGE_GAP: f32 = 6.0;
const BADGE_STACK: f32 = 2.0;

impl State {
    pub fn badges_model(&self) -> ModelRc<BadgeItem> {
        ModelRc::from(Rc::clone(&self.badges))
    }

    /// Klik ikon: pilih anotasi dan buka editornya tanpa menggulir tampilan.
    pub fn badge_click(&mut self, id: u64) -> (Update, String) {
        self.close_editor(true);
        self.picked = Some(id);
        self.selection.clear();
        self.refresh_overlay();
        self.open_editor(Some(id), false)
    }

    /// Model hanya ditulis bila isinya berubah, supaya hover dan klik tidak terputus saat gulir.
    pub fn refresh_badges(&mut self) {
        let rows = self.badge_rows();
        if !self.badges.iter().eq(rows.iter().cloned()) {
            self.badges.set_vec(rows);
        }
    }

    fn badge_rows(&self) -> Vec<BadgeItem> {
        let limit = (self.layout.width() - BADGE_SIZE).max(0.0);
        let mut rows = Vec::new();
        for page in self.range.clone() {
            let Some(&(_, height)) = self.sizes.get(page) else {
                continue;
            };
            let Some(slot) = self.layout.slot(page) else {
                continue;
            };
            let x = (slot.x + slot.w + BADGE_GAP).min(limit);
            let mut found: Vec<(f32, u64)> = self
                .store
                .on_page(page)
                .filter(|a| a.note.is_some() && !matches!(a.kind, Kind::Note { .. }))
                .filter_map(|a| {
                    let [_, y, _, h] = annot::to_view(a.kind.bounds().first()?, height);
                    let [_, cy, _, ch] = self
                        .content_rects(page, vec![[0.0, y, 0.0, h]])?
                        .first()
                        .copied()?;
                    Some((cy + ch / 2.0 - BADGE_SIZE / 2.0, a.id))
                })
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut floor = f32::MIN;
            for (y, id) in found {
                let y = y.max(floor);
                floor = y + BADGE_SIZE + BADGE_STACK;
                rows.push(BadgeItem {
                    id: id as i32,
                    x,
                    y,
                });
            }
        }
        rows
    }
}
