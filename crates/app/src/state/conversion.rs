use std::collections::HashMap;
use std::path::{Path, PathBuf};

use engine::Worker;
use ocr::Lang;

use super::State;

/// Bahan konversi yang diambil dari state, supaya thread kerja tidak menyentuh `State`.
pub struct ConvertJob {
    pub worker: Worker,
    pub path: PathBuf,
    pub stem: String,
    pub sizes: Vec<(f32, f32)>,
    /// Halaman hasil OCR; halaman lain dibaca dari lapisan teks PDF.
    pub ocr: HashMap<usize, convert::Page>,
    /// Anotasi yang belum tersimpan tidak ikut: yang dikonversi adalah file di disk.
    pub dirty: bool,
}

impl State {
    pub fn convert_name(&self) -> Option<String> {
        self.path.as_deref().map(stem)
    }

    pub fn convert_job(&self) -> Option<ConvertJob> {
        let path = self.path.clone()?;
        let worker = self.worker.clone()?;
        let ocr = self
            .scans
            .pages
            .iter()
            .filter_map(|(&page, (lang, scanned))| {
                let &(width, height) = self.sizes.get(page)?;
                let lines = scanned
                    .lines
                    .iter()
                    .map(|line| convert::Line {
                        text: line.text.clone(),
                        rect: line.rect,
                        rtl: *lang == Lang::Arabic,
                        cells: vec![convert::Cell {
                            text: line.text.clone(),
                            x: line.rect[0],
                        }],
                    })
                    .collect();
                Some((
                    page,
                    convert::Page {
                        width,
                        height,
                        lines,
                    },
                ))
            })
            .collect();
        Some(ConvertJob {
            stem: stem(&path),
            worker,
            sizes: self.sizes.clone(),
            ocr,
            dirty: self.store.dirty(),
            path,
        })
    }
}

fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "dokumen".to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}
