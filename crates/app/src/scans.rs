use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use engine::PageText;
use ocr::{Lang, Page, Worker};

use crate::scan_text;

/// Keadaan OCR dokumen yang terbuka. Logikanya ada di state/scans.rs.
#[derive(Default)]
pub struct Scans {
    pub worker: Option<Worker>,
    /// File yang boleh dirender untuk OCR; None bila tidak ada pekerjaan.
    pub path: Arc<Mutex<Option<PathBuf>>>,
    pub key: Option<String>,
    pub lang: Option<Lang>,
    pub pages: HashMap<usize, (Lang, Page)>,
    /// Halaman tanpa lapisan teks yang pernah dilihat atau didaftar engine.
    pub candidates: BTreeSet<usize>,
    pub textless: Option<Vec<usize>>,
    pub preparing: bool,
    pub running: bool,
    /// Antrean ikut berpindah mengikuti halaman yang dilihat.
    pub follow: bool,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    pub center: usize,
    pub notice: Option<String>,
    pub declined: bool,
    /// Bahasa yang menunggu OCR pack terpasang.
    pub pack_wait: Option<Lang>,
    /// Kemajuan unduhan OCR pack: (byte diterima, byte total).
    pub fetch: Option<(u64, u64)>,
}

impl Scans {
    pub fn cancel(&mut self) {
        self.preparing = false;
        self.running = false;
        if let (Some(worker), Some(key), Some(lang)) = (&self.worker, &self.key, self.lang) {
            worker.want(key.clone(), lang, Vec::new());
        }
    }

    pub fn reset(&mut self) {
        self.cancel();
        if let Ok(mut slot) = self.path.lock() {
            *slot = None;
        }
        self.key = None;
        self.lang = None;
        self.pages.clear();
        self.candidates.clear();
        self.textless = None;
        self.follow = false;
        self.total = 0;
        self.done = 0;
        self.failed = 0;
        self.center = 0;
        self.notice = None;
        self.declined = false;
        self.pack_wait = None;
    }

    /// File berganti nama setelah Simpan sebagai; OCR yang berjalan mengikuti.
    pub fn follow_path(&self, dest: &Path) {
        if let Ok(mut slot) = self.path.lock() {
            if slot.is_some() {
                *slot = Some(dest.to_path_buf());
            }
        }
    }

    /// Teks halaman: lapisan teks PDF, atau hasil OCR bila lapisan itu kosong.
    pub fn resolve(&mut self, page: usize, text: Arc<PageText>) -> Arc<PageText> {
        if !text.glyphs.is_empty() {
            self.candidates.remove(&page);
            return text;
        }
        self.candidates.insert(page);
        match self.pages.get(&page) {
            Some((lang, scanned)) => Arc::new(scan_text::page_text(*lang, scanned)),
            None => text,
        }
    }
}

pub fn lang_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Latin => "Latin",
        Lang::Arabic => "Arab",
    }
}
