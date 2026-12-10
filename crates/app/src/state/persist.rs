use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{State, Update};

/// Satu pekerjaan simpan: dibuat saat tombol ditekan, dijalankan setelah pdfium melepas file.
pub struct Job {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub plan: annot::Plan,
}

impl State {
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
        self.saving = false;
        self.job = None;
    }

    pub fn suggested_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// Anotasi dari file. Diabaikan bila dokumen sudah berganti.
    pub fn import(&mut self, path: &Path, found: Vec<annot::Found>) -> Update {
        if self.path.as_deref() != Some(path) {
            return self.steady();
        }
        let pages: BTreeSet<usize> = found.iter().map(|f| f.page).collect();
        for item in found {
            self.store.import(item);
        }
        for page in pages {
            self.recompose(page);
        }
        self.refresh_comments();
        self.refresh_overlay();
        self.steady()
    }

    /// `dest` None = simpan ke file yang sama. Mengembalikan false bila tidak ada yang dikerjakan.
    pub fn begin_save(&mut self, dest: Option<PathBuf>) -> bool {
        let Some(src) = self.path.clone() else {
            return false;
        };
        if self.saving {
            return false;
        }
        let dest = dest.unwrap_or_else(|| src.clone());
        let plan = self.store.plan();
        if plan.is_empty() && dest == src {
            return false;
        }
        self.job = Some(Job { src, dest, plan });
        self.saving = true;
        if let Some(worker) = &self.worker {
            worker.detach();
        }
        true
    }

    pub fn take_job(&mut self) -> Option<Job> {
        self.job.take()
    }

    pub fn finish_save(&mut self, job: &Job, saved: &[annot::Saved]) -> Update {
        self.store.mark_saved(&job.plan, saved);
        self.path = Some(job.dest.clone());
        self.saving = false;
        self.reattach(job.dest.clone());
        self.steady()
    }

    pub fn abort_save(&mut self, src: &Path) -> Update {
        self.saving = false;
        self.reattach(src.to_path_buf());
        self.steady()
    }

    fn reattach(&mut self, path: PathBuf) {
        if let Some(worker) = &self.worker {
            worker.attach(path);
        }
        self.request_render();
    }
}
