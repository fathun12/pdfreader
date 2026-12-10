use std::rc::Rc;

use engine::OutlineEntry;
use slint::{Model, ModelRc, VecModel};

use crate::app::OutlineItem;

#[derive(Default)]
pub struct Outline {
    model: Rc<VecModel<OutlineItem>>,
}

impl Outline {
    pub fn model(&self) -> ModelRc<OutlineItem> {
        ModelRc::from(Rc::clone(&self.model))
    }

    /// `page` di UI dihitung dari 1; 0 berarti bookmark tanpa tujuan.
    pub fn set(&self, entries: Vec<OutlineEntry>) {
        let rows: Vec<OutlineItem> = entries
            .into_iter()
            .map(|e| OutlineItem {
                title: e.title.into(),
                depth: i32::from(e.depth),
                page: e.page + 1,
            })
            .collect();
        self.model.set_vec(rows);
    }

    /// Halaman tujuan (dari 0) bookmark tingkat atas yang punya tujuan.
    pub fn tops(&self) -> Vec<usize> {
        self.model
            .iter()
            .filter(|item| item.depth == 0)
            .filter_map(|item| usize::try_from(item.page).ok()?.checked_sub(1))
            .collect()
    }
}
