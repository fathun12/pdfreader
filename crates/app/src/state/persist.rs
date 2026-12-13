use std::path::{Path, PathBuf};

use annot::{Draft, Snapshot, Stamp};

use super::{State, Update};

/// Satu pekerjaan simpan: dibuat saat tombol ditekan, dijalankan setelah pdfium melepas file.
pub struct Job {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub plan: annot::Plan,
}

impl State {
    pub fn set_path(&mut self, path: PathBuf) {
        self.stamp = Stamp::of(&path);
        self.path = Some(path);
        self.saving = false;
        self.job = None;
        self.ready = false;
        self.drafted = 0;
    }

    pub fn is_current(&self, path: &Path) -> bool {
        self.path.as_deref() == Some(path)
    }

    pub fn current_path(&self) -> Option<PathBuf> {
        self.path.clone()
    }

    /// Bahan cetak: file, anotasi yang belum tersimpan, dan worker pdfium. None bila tidak
    /// ada dokumen atau simpan sedang berjalan.
    pub fn print_job(&mut self) -> (Update, Option<(PathBuf, annot::Plan, engine::Worker)>) {
        self.close_editor(true);
        let job = if self.saving {
            None
        } else {
            self.path
                .clone()
                .zip(self.worker.clone())
                .map(|(path, worker)| (path, self.store.plan(), worker))
        };
        (self.steady(), job)
    }

    pub fn suggested_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// Anotasi dari file. Diabaikan bila dokumen sudah berganti.
    pub fn import(&mut self, path: &Path, found: Vec<annot::Found>) -> Update {
        if self.is_current(path) {
            for item in found {
                self.store.import(item);
            }
            self.redraw();
        }
        self.steady()
    }

    pub fn restore(&mut self, snapshot: Snapshot) -> Update {
        self.store.restore(snapshot);
        self.picked = None;
        self.edit = None;
        self.redraw();
        self.steady()
    }

    /// Draft baru boleh ditulis setelah draft lama diputuskan nasibnya.
    pub fn draft_ready(&mut self, path: &Path) {
        if self.is_current(path) {
            self.ready = true;
        }
    }

    /// Draft yang perlu ditulis; None di dalam pasangan berarti draft dihapus.
    pub fn take_draft(&mut self) -> Option<(PathBuf, Option<Draft>)> {
        let revision = self.store.revision();
        if !self.ready || revision == self.drafted {
            return None;
        }
        let path = self.path.clone()?;
        self.drafted = revision;
        let draft = self.store.dirty().then(|| Draft {
            stamp: self.stamp,
            snapshot: self.store.snapshot(),
        });
        Some((path, draft))
    }

    /// `dest` None = simpan ke file yang sama.
    pub fn begin_save(&mut self, dest: Option<PathBuf>) -> Update {
        self.close_editor(true);
        let Some(src) = self.path.clone() else {
            return self.steady();
        };
        let dest = dest.unwrap_or_else(|| src.clone());
        let plan = self.store.plan();
        let edits = crate::edit::pending(&src);
        if self.saving || (plan.is_empty() && dest == src && !edits) {
            return self.steady();
        }
        self.job = Some(Job { src, dest, plan });
        self.saving = true;
        if let Some(worker) = &self.worker {
            worker.detach();
        }
        self.steady()
    }

    pub fn take_job(&mut self) -> Option<Job> {
        self.job.take()
    }

    pub fn finish_save(&mut self, job: &Job, saved: &[annot::Saved]) -> Update {
        self.store.mark_saved(&job.plan, saved);
        self.stamp = Stamp::of(&job.dest);
        self.path = Some(job.dest.clone());
        self.scans.follow_path(&job.dest);
        self.rename_tab(&job.src, &job.dest);
        self.saving = false;
        if crate::edit::pending(&job.src) {
            crate::edit::saved(&job.src, &job.dest);
            self.reopen(job.dest.clone());
        } else {
            self.reattach(job.dest.clone());
        }
        self.steady()
    }

    pub fn abort_save(&mut self, src: &Path) -> Update {
        self.saving = false;
        self.reattach(src.to_path_buf());
        self.steady()
    }

    fn redraw(&mut self) {
        let pages: Vec<usize> = self.bitmaps.keys().copied().collect();
        for page in pages {
            self.recompose(page);
        }
        self.refresh_comments();
        self.refresh_overlay();
    }

    fn reopen(&mut self, path: PathBuf) {
        self.park();
        self.request_open(path);
    }

    fn reattach(&mut self, path: PathBuf) {
        if let Some(worker) = &self.worker {
            worker.attach(path);
        }
        self.request_render();
    }
}
