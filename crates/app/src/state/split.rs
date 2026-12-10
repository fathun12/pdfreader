use std::path::PathBuf;

use super::{State, Update};
use crate::app::SplitInfo;
use crate::split::{Groups, Mode, Splitter};

pub enum SplitTarget {
    /// Split: folder tujuan.
    Folder(PathBuf),
    /// Ekstrak: file tujuan.
    File(PathBuf),
}

/// Pekerjaan pecah/ekstrak yang dijalankan di thread sendiri.
pub struct SplitJob {
    pub src: PathBuf,
    pub target: SplitTarget,
    pub groups: Groups,
    /// Anotasi dokumen aktif yang belum tersimpan: ditulis dulu ke berkas sementara.
    pub stage: Option<annot::Plan>,
}

impl State {
    pub fn splitting(&self) -> bool {
        self.splitter.is_some()
    }

    pub fn split_info(&self) -> Option<SplitInfo> {
        let splitter = self.splitter.as_ref()?;
        let plan = splitter.plan();
        let (files, pages) = plan.as_ref().map_or((0, 0), |groups| {
            (groups.len(), groups.iter().map(Vec::len).sum::<usize>())
        });
        let error = plan.as_ref().err().cloned().unwrap_or_default();
        let hint = !error.is_empty() && splitter.blank();
        Some(SplitInfo {
            mode: splitter.mode().id().into(),
            files: files as i32,
            pages: pages as i32,
            hint,
            error: error.into(),
            ready: !splitter.busy() && plan.is_ok(),
            busy: splitter.busy(),
        })
    }

    pub fn split_open(&mut self) -> Update {
        if self.locked() || self.sizes.is_empty() || self.path.is_none() {
            return self.steady();
        }
        self.close_editor(true);
        self.splitter = Some(Splitter::new(self.sizes.len(), self.outline.tops()));
        self.steady()
    }

    pub fn split_close(&mut self) -> Update {
        if self.splitter.as_ref().is_some_and(Splitter::busy) {
            return self.steady();
        }
        self.splitter = None;
        self.steady()
    }

    pub fn split_mode(&mut self, mode: Mode) -> Update {
        if let Some(splitter) = self.splitter.as_mut().filter(|s| !s.busy()) {
            splitter.set_mode(mode);
        }
        self.steady()
    }

    pub fn split_text(&mut self, text: &str) -> Update {
        if let Some(splitter) = self.splitter.as_mut().filter(|s| !s.busy()) {
            splitter.set_text(text);
        }
        self.steady()
    }

    /// Mode dan file sumber bila isian valid dan siap dijalankan.
    pub fn split_ready(&self) -> Option<(Mode, PathBuf)> {
        let splitter = self.splitter.as_ref().filter(|s| s.groups().is_some())?;
        Some((splitter.mode(), self.path.clone()?))
    }

    pub fn split_begin(&mut self, target: SplitTarget) -> (Update, Option<SplitJob>) {
        self.close_editor(true);
        let found = (
            self.path.clone(),
            self.splitter.as_ref().and_then(Splitter::groups),
        );
        let (Some(src), Some(groups)) = found else {
            return (self.steady(), None);
        };
        if let Some(splitter) = &mut self.splitter {
            splitter.set_busy(true);
        }
        let plan = self.store.plan();
        let stage = (!plan.is_empty()).then_some(plan);
        let job = SplitJob {
            src,
            target,
            groups,
            stage,
        };
        (self.steady(), Some(job))
    }

    /// Hasil ditulis: mode ditutup; hasil ekstrak dibuka di tab.
    pub fn split_done(&mut self, target: &SplitTarget) -> Update {
        self.splitter = None;
        if let SplitTarget::File(dest) = target {
            self.open_file(dest.clone());
        }
        self.steady()
    }

    pub fn split_failed(&mut self) -> Update {
        if let Some(splitter) = &mut self.splitter {
            splitter.set_busy(false);
        }
        self.steady()
    }
}
