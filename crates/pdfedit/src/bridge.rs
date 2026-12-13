use std::path::Path;

use crate::error::Error;
use crate::history::Pages;
use crate::model::PdfPageModel;

pub trait PageSource {
    fn page(&self, index: usize) -> Result<PdfPageModel, Error>;
}

/// Menulis halaman yang diubah ke file baru; file sumber tidak disentuh.
pub trait PageSink {
    fn write(&mut self, pages: &Pages, dest: &Path) -> Result<(), Error>;
}
