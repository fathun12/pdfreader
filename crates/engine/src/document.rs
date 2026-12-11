use std::path::{Path, PathBuf};

use pdfium_render::prelude::{
    PdfDocument, PdfPage, PdfPageAnnotationType, PdfPageContentRegenerationStrategy, Pdfium,
};

use crate::error::Error;
use crate::outline::{self, OutlineEntry};
use crate::render::{render_page, render_strip, PageBitmap};
use crate::search::{self, Hit};
use crate::text::{self, PageText};

pub struct Engine {
    pdfium: &'static Pdfium,
}

impl Engine {
    pub fn load() -> Result<Self, Error> {
        let mut dirs = vec![PathBuf::from("vendor")];
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
        {
            dirs.insert(0, dir);
        }
        let bindings = dirs
            .iter()
            .find_map(|dir| {
                Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(dir)).ok()
            })
            .ok_or(Error::LibraryNotFound)?;
        // Dimuat sekali dan hidup sepanjang aplikasi, jadi sengaja di-leak.
        let pdfium = Box::leak(Box::new(Pdfium::new(bindings)));
        Ok(Self { pdfium })
    }

    pub fn open(&self, path: &Path) -> Result<Document, Error> {
        Ok(Document {
            inner: self.pdfium.load_pdf_from_file(path, None)?,
        })
    }
}

pub type PageSize = (f32, f32);

pub struct Document {
    inner: PdfDocument<'static>,
}

impl Document {
    pub fn page_count(&self) -> i32 {
        self.inner.pages().len()
    }

    /// Lebar dan tinggi tiap halaman dalam point, sudah memperhitungkan rotasi.
    pub fn page_sizes(&self) -> Result<Vec<PageSize>, Error> {
        let pages = self.inner.pages();
        (0..pages.len())
            .map(|i| -> Result<PageSize, Error> {
                let page = pages.get(i)?;
                Ok((page.width().value, page.height().value))
            })
            .collect()
    }

    pub fn render(&self, index: i32, width: u32) -> Result<PageBitmap, Error> {
        let mut page = self.inner.pages().get(index)?;
        hide_managed(&mut page);
        render_page(&page, width)
    }

    /// Strip setinggi `height` piksel mulai dari baris `y` pada halaman selebar `width`.
    pub fn render_strip(
        &self,
        index: i32,
        width: u32,
        y: u32,
        height: u32,
    ) -> Result<PageBitmap, Error> {
        let mut page = self.inner.pages().get(index)?;
        hide_managed(&mut page);
        render_strip(&page, width, y, height)
    }

    /// Render untuk OCR: bitmap dan lebar halaman dalam point.
    pub fn render_scan(&self, index: i32, width: u32) -> Result<(PageBitmap, f32), Error> {
        let mut page = self.inner.pages().get(index)?;
        let points = page.width().value;
        hide_managed(&mut page);
        Ok((render_page(&page, width)?, points))
    }

    /// Halaman tanpa lapisan teks, yaitu hasil scan.
    pub fn is_textless(&self, index: i32) -> bool {
        let Ok(page) = self.inner.pages().get(index) else {
            return false;
        };
        page.text().is_ok_and(|text| text.all().trim().is_empty())
    }

    pub fn outline(&self) -> Vec<OutlineEntry> {
        outline::read(&self.inner)
    }

    pub(crate) fn search_page(&self, index: i32, query: &str) -> Result<Vec<Hit>, Error> {
        search::page_hits(&self.inner, index, query)
    }

    pub fn page_text(&self, index: i32) -> Result<PageText, Error> {
        let page = self.inner.pages().get(index)?;
        text::read(&page)
    }
}

// Anotasi jenis ini digambar aplikasi dari store, bukan oleh pdfium, supaya yang
// diubah atau dihapus langsung hilang dari halaman. Hanya memengaruhi dokumen di
// memori; file tidak disentuh. Regenerasi konten dimatikan agar isi halaman tetap.
fn hide_managed(page: &mut PdfPage) {
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    let annotations = page.annotations_mut();
    for index in (0..annotations.len()).rev() {
        let Ok(annotation) = annotations.get(index) else {
            continue;
        };
        if matches!(
            annotation.annotation_type(),
            PdfPageAnnotationType::Highlight
                | PdfPageAnnotationType::Underline
                | PdfPageAnnotationType::Text
                | PdfPageAnnotationType::Ink
                | PdfPageAnnotationType::Popup
        ) {
            let _ = annotations.delete_annotation(annotation);
        }
    }
}
