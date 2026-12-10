use std::path::{Path, PathBuf};

use super::{State, Update};

/// Kompres yang berjalan: dari mulai dipadatkan sampai hasil menimpa file asli.
pub struct Squeeze {
    src: PathBuf,
    revision: u64,
    tmp: Option<PathBuf>,
}

impl State {
    /// Dokumen aktif dan anotasi yang belum tersimpan, bila kompres boleh dimulai.
    pub fn compress_begin(&mut self) -> (Update, Option<(PathBuf, annot::Plan)>) {
        let Some(src) = self.path.clone().filter(|_| !self.locked()) else {
            return (self.steady(), None);
        };
        self.close_editor(true);
        self.squeeze = Some(Squeeze {
            src: src.clone(),
            revision: self.store.revision(),
            tmp: None,
        });
        let plan = self.store.plan();
        (self.steady(), Some((src, plan)))
    }

    /// Hasil hanya boleh dipakai bila dokumen dan anotasinya tidak berubah selama kompres.
    pub fn compress_still(&self, src: &Path) -> bool {
        self.is_current(src)
            && self
                .squeeze
                .as_ref()
                .is_some_and(|q| q.src == src && q.revision == self.store.revision())
    }

    pub fn compress_cancel(&mut self) {
        self.squeeze = None;
    }

    /// pdfium melepas file dulu; hasil ditimpakan saat Detached.
    pub fn compress_replace(&mut self, tmp: PathBuf) -> Update {
        if let Some(q) = &mut self.squeeze {
            q.tmp = Some(tmp);
        }
        self.saving = true;
        self.scans.cancel();
        if let Some(worker) = &self.worker {
            worker.detach();
        }
        self.steady()
    }

    /// (file asli, hasil) bila kompres sedang menunggu file dilepas.
    pub fn take_squeeze(&mut self) -> Option<(PathBuf, PathBuf)> {
        let q = self.squeeze.take_if(|q| q.tmp.is_some())?;
        Some((q.src, q.tmp?))
    }

    /// File sudah ditimpa: dokumen dibuka ulang dari hasilnya.
    pub fn compress_done(&mut self, src: &Path) -> Update {
        self.saving = false;
        self.ready = false;
        self.request_open(src.to_path_buf());
        self.steady()
    }
}
