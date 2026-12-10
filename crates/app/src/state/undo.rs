use std::collections::BTreeSet;

use super::{State, Update};

impl State {
    pub fn undo(&mut self) -> Update {
        self.travel(annot::Store::undo)
    }

    pub fn redo(&mut self) -> Update {
        self.travel(annot::Store::redo)
    }

    fn travel(&mut self, step: fn(&mut annot::Store) -> BTreeSet<usize>) -> Update {
        self.close_editor(true);
        self.picked = None;
        self.pen = None;
        self.erasing = None;
        for page in step(&mut self.store) {
            self.recompose(page);
        }
        self.refresh_overlay();
        self.refresh_comments();
        self.steady()
    }
}
