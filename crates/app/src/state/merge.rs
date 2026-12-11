use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{Model, ModelRc};

use super::{State, Update};
use crate::app::{MergeInfo, MergeRow};
use crate::merge::Merger;

/// Pekerjaan gabung yang dijalankan di thread sendiri.
pub struct MergeJob {
    pub parts: Vec<pdfops::Part>,
    pub dest: PathBuf,
    /// Dokumen terbuka yang anotasinya belum tersimpan: ditulis dulu ke berkas sementara.
    pub stage: Option<(PathBuf, annot::Plan)>,
}

impl State {
    pub fn merge_rows_model(&self) -> ModelRc<MergeRow> {
        ModelRc::from(Rc::clone(&self.merge_rows))
    }

    pub fn merging(&self) -> bool {
        self.merger.is_some()
    }

    pub fn merge_info(&self) -> Option<MergeInfo> {
        let merger = self.merger.as_ref()?;
        Some(MergeInfo {
            files: merger.files() as i32,
            pages: merger.pages() as i32,
            ready: merger.ready(),
            busy: merger.busy(),
        })
    }

    /// Dokumen yang sedang terbuka menjadi item pertama.
    pub fn merge_open(&mut self, with_current: bool) -> Update {
        if self.locked() {
            return self.steady();
        }
        let mut merger = Merger::default();
        if let (true, Some(path), false) = (with_current, self.path.clone(), self.sizes.is_empty())
        {
            merger.add(path, self.sizes.len());
        }
        self.merger = Some(merger);
        self.merge_show()
    }

    pub fn merge_close(&mut self) -> Update {
        if self.merger.as_ref().is_some_and(Merger::busy) {
            return self.steady();
        }
        self.merger = None;
        self.merge_rows.set_vec(Vec::new());
        self.steady()
    }

    pub fn merge_added(&mut self, added: Vec<(PathBuf, usize)>) -> Update {
        self.merge_edit(|merger| {
            for (path, pages) in added {
                merger.add(path, pages);
            }
        })
    }

    pub fn merge_remove(&mut self, index: usize) -> Update {
        self.merge_edit(|merger| merger.remove(index))
    }

    pub fn merge_shift(&mut self, index: usize, delta: i32) -> Update {
        self.merge_edit(|merger| merger.shift(index, delta as isize))
    }

    // Hanya baris yang diedit yang diganti, supaya kolom teks tidak kehilangan fokus.
    pub fn merge_range(&mut self, index: usize, text: &str) -> Update {
        if let Some(merger) = self.merger.as_mut().filter(|m| !m.busy()) {
            merger.set_range(index, text);
            if let Some(row) = merger.row(index) {
                if index < self.merge_rows.row_count() {
                    self.merge_rows.set_row_data(index, row);
                }
            }
        }
        self.steady()
    }

    /// Folder awal dialog simpan bila gabungan siap dijalankan.
    pub fn merge_ready(&self) -> Option<PathBuf> {
        let merger = self.merger.as_ref().filter(|m| m.ready())?;
        Some(merger.folder().unwrap_or_default())
    }

    pub fn merge_begin(&mut self, dest: PathBuf) -> (Update, Option<MergeJob>) {
        let Some(parts) = self.merger.as_ref().and_then(Merger::parts) else {
            return (self.steady(), None);
        };
        if let Some(merger) = &mut self.merger {
            merger.set_busy(true);
        }
        let stage = self
            .path
            .clone()
            .filter(|path| parts.iter().any(|part| part.path == *path))
            .map(|path| (path, self.store.plan()))
            .filter(|(_, plan)| !plan.is_empty());
        (self.steady(), Some(MergeJob { parts, dest, stage }))
    }

    /// Hasil ditulis: mode ditutup dan hasilnya dibuka di tab.
    pub fn merge_done(&mut self, dest: &Path) -> Update {
        self.merger = None;
        self.merge_rows.set_vec(Vec::new());
        self.open_file(dest.to_path_buf());
        self.steady()
    }

    pub fn merge_failed(&mut self) -> Update {
        if let Some(merger) = &mut self.merger {
            merger.set_busy(false);
        }
        self.steady()
    }

    fn merge_edit(&mut self, change: impl FnOnce(&mut Merger)) -> Update {
        if let Some(merger) = self.merger.as_mut().filter(|m| !m.busy()) {
            change(merger);
        }
        self.merge_show()
    }

    fn merge_show(&mut self) -> Update {
        let rows = self.merger.as_ref().map(Merger::rows).unwrap_or_default();
        self.merge_rows.set_vec(rows);
        self.steady()
    }
}
