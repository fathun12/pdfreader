use std::path::{Path, PathBuf};

use ocr::Lang;

use super::{State, Update};

/// Salinan dokumen dengan lapisan teks OCR, ditulis di thread sendiri.
pub struct TextJob {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub pages: Vec<pdfops::PageLines>,
    /// Anotasi yang belum tersimpan: ditulis dulu ke berkas sementara.
    pub stage: Option<annot::Plan>,
}

impl State {
    /// Jumlah halaman scan yang belum di-OCR; None bila belum ada hasil OCR sama sekali.
    pub fn searchable_check(&self) -> Option<usize> {
        if self.scans.pages.is_empty() {
            return None;
        }
        let missing = self
            .scans
            .textless
            .iter()
            .flatten()
            .filter(|page| !self.scans.pages.contains_key(page))
            .count();
        Some(missing)
    }

    pub fn searchable_begin(&mut self, dest: PathBuf) -> (Update, Option<TextJob>) {
        self.close_editor(true);
        let pages = self.searchable_pages();
        let found = self
            .path
            .clone()
            .filter(|_| !self.locked() && !pages.is_empty());
        let Some(src) = found else {
            return (self.steady(), None);
        };
        self.exporting = true;
        let plan = self.store.plan();
        let stage = (!plan.is_empty()).then_some(plan);
        let job = TextJob {
            src,
            dest,
            pages,
            stage,
        };
        (self.steady(), Some(job))
    }

    /// Hasil ditulis: dibuka di tab.
    pub fn searchable_done(&mut self, dest: &Path) -> Update {
        self.exporting = false;
        self.open_file(dest.to_path_buf());
        self.steady()
    }

    pub fn searchable_failed(&mut self) -> Update {
        self.exporting = false;
        self.steady()
    }

    fn searchable_pages(&self) -> Vec<pdfops::PageLines> {
        let mut pages: Vec<pdfops::PageLines> = self
            .scans
            .pages
            .iter()
            .map(|(&page, (lang, scanned))| pdfops::PageLines {
                page,
                lines: scanned
                    .lines
                    .iter()
                    .map(|line| pdfops::TextLine {
                        text: line.text.clone(),
                        rect: line.rect,
                        rtl: *lang == Lang::Arabic,
                    })
                    .collect(),
            })
            .collect();
        pages.sort_by_key(|p| p.page);
        pages
    }
}
