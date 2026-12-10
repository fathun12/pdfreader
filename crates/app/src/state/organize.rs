use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use engine::PageBitmap;
use slint::{Model, ModelRc};

use super::{State, Update};
use crate::app::{CellItem, OrgInfo};
use crate::organize::Organizer;

/// Susunan baru yang ditulis ke file setelah pdfium melepasnya.
pub struct Apply {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub plan: annot::Plan,
    pub pages: Vec<pdfops::Page>,
}

impl State {
    pub fn org_cells_model(&self) -> ModelRc<CellItem> {
        ModelRc::from(Rc::clone(&self.org_cells))
    }

    pub fn organizing(&self) -> bool {
        self.organizer.is_some()
    }

    /// Tab dan penyimpanan dikunci selama susunan halaman dibuka atau ditulis.
    pub fn locked(&self) -> bool {
        self.saving
            || self.organizer.is_some()
            || self.merger.is_some()
            || self.splitter.is_some()
            || self.squeeze.is_some()
            || self.exporting
    }

    pub fn organize_changed(&self) -> bool {
        self.organizer.as_ref().is_some_and(Organizer::changed)
    }

    pub fn organize_info(&self) -> Option<OrgInfo> {
        let org = self.organizer.as_ref()?;
        let caret = org.caret();
        let (caret_x, caret_y, caret_h) = caret.unwrap_or_default();
        Some(OrgInfo {
            selected: org.selected() as i32,
            pages: org.count() as i32,
            total: org.height(),
            changed: org.changed(),
            busy: self.saving,
            dragging: org.dragging(),
            caret: caret.is_some(),
            caret_x,
            caret_y,
            caret_h,
        })
    }

    pub fn organize_open(&mut self) -> Update {
        if self.locked() || self.sizes.is_empty() || self.path.is_none() {
            return self.steady();
        }
        self.close_editor(true);
        self.picked = None;
        self.selection.clear();
        self.refresh_overlay();
        self.organizer = Some(Organizer::new(&self.sizes));
        self.organize_refresh()
    }

    pub fn organize_close(&mut self) -> Update {
        if !self.saving {
            self.organizer = None;
            self.org_cells.set_vec(Vec::new());
        }
        self.steady()
    }

    pub fn organize_view(&mut self, top: f32, width: f32, height: f32) -> Update {
        if let Some(org) = &mut self.organizer {
            org.set_view(top, width, height);
        }
        self.organize_refresh()
    }

    pub fn org_move(&mut self, x: f32, y: f32) -> Update {
        if let Some(org) = &mut self.organizer {
            org.drag_to(x, y);
        }
        self.steady()
    }

    pub fn org_down(&mut self, x: f32, y: f32, ctrl: bool, shift: bool) -> Update {
        self.organize_edit(|org| org.down(x, y, ctrl, shift))
    }

    pub fn org_up(&mut self) -> Update {
        self.organize_edit(Organizer::release)
    }

    pub fn org_turn(&mut self, delta: i32) -> Update {
        self.organize_edit(|org| org.turn(delta))
    }

    pub fn org_remove(&mut self) -> Update {
        self.organize_edit(Organizer::remove)
    }

    pub fn org_blank(&mut self) -> Update {
        self.organize_edit(Organizer::add_blank)
    }

    pub fn org_undo(&mut self) -> Update {
        self.organize_edit(Organizer::undo)
    }

    pub fn org_select_all(&mut self) -> Update {
        self.organize_edit(Organizer::select_all)
    }

    /// `dest` None = menimpa file yang sama.
    pub fn organize_apply(&mut self, dest: Option<PathBuf>) -> Update {
        self.close_editor(true);
        let (Some(src), Some(org)) = (self.path.clone(), &self.organizer) else {
            return self.steady();
        };
        if self.saving || !org.changed() {
            return self.steady();
        }
        let dest = dest.unwrap_or_else(|| src.clone());
        let pages = org.layout();
        self.applying = Some(Apply {
            src,
            dest,
            plan: self.store.plan(),
            pages,
        });
        self.saving = true;
        self.scans.cancel();
        if let Some(worker) = &self.worker {
            worker.detach();
        }
        self.steady()
    }

    pub fn take_apply(&mut self) -> Option<Apply> {
        self.applying.take()
    }

    /// File sudah ditulis: dokumen dibuka ulang dari hasilnya.
    pub fn organize_done(&mut self, done: &Apply) -> Update {
        self.organizer = None;
        self.org_cells.set_vec(Vec::new());
        self.saving = false;
        self.ready = false;
        self.path = Some(done.dest.clone());
        self.rename_tab(&done.src, &done.dest);
        self.request_open(done.dest.clone());
        self.steady()
    }

    pub(super) fn organize_rendered(&mut self, page: usize, bitmap: &Arc<PageBitmap>) {
        let Some(org) = &mut self.organizer else {
            return;
        };
        org.picture(page, Arc::clone(bitmap));
        self.refresh_cells();
    }

    pub(super) fn organize_wanted(&self) -> Vec<(i32, u32)> {
        self.organizer
            .as_ref()
            .map(Organizer::wanted)
            .unwrap_or_default()
    }

    fn organize_edit(&mut self, change: impl FnOnce(&mut Organizer)) -> Update {
        if self.saving {
            return self.steady();
        }
        if let Some(org) = &mut self.organizer {
            change(org);
        }
        self.organize_refresh()
    }

    fn organize_refresh(&mut self) -> Update {
        self.refresh_cells();
        if !self.organize_wanted().is_empty() {
            self.request_render();
        }
        self.steady()
    }

    fn refresh_cells(&mut self) {
        let rows = self
            .organizer
            .as_mut()
            .map(Organizer::cells)
            .unwrap_or_default();
        if rows.len() == self.org_cells.row_count() {
            for (index, row) in rows.into_iter().enumerate() {
                self.org_cells.set_row_data(index, row);
            }
        } else {
            self.org_cells.set_vec(rows);
        }
    }
}
