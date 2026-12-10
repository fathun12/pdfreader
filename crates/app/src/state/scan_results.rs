use std::sync::Arc;

use engine::Hit;
use ocr::Event;

use super::{State, Update};
use crate::scan_text;
use crate::scans::lang_name;

/// Isi banner OCR di atas halaman.
pub struct Banner {
    pub mode: &'static str,
    pub text: String,
    pub progress: f32,
    pub lang: &'static str,
}

impl Banner {
    fn new(mode: &'static str, text: String) -> Self {
        Self {
            mode,
            text,
            progress: 0.0,
            lang: "",
        }
    }
}

const MB: u64 = 1024 * 1024;

fn pack_text() -> String {
    match ocr::PACK_BYTES {
        0 => "OCR pack belum terpasang dan alamat unduhan belum diatur.".into(),
        bytes => format!(
            "OCR pack belum terpasang ({} MB). Unduh sekarang:",
            bytes / MB
        ),
    }
}

fn fetch_banner(done: u64, total: u64) -> Banner {
    let text = format!("Mengunduh OCR pack · {} / {} MB", done / MB, total / MB);
    let mut banner = Banner::new("fetch", text);
    if total > 0 {
        banner.progress = done as f32 / total as f32;
    }
    banner
}

impl State {
    pub fn scan_event(&mut self, event: Event) -> Update {
        match event {
            Event::Done {
                key,
                lang,
                page,
                text,
                ..
            } if self.scans.key.as_deref() == Some(key.as_str()) => {
                self.scans.pages.insert(page, (lang, text));
                self.refresh_scan_text(page);
                self.scan_count();
                let query = self.find.query().to_string();
                let hits = self.scan_page_hits(page, &query);
                if !hits.is_empty() {
                    return self.find_arrived(&query, hits);
                }
            }
            Event::Failed { key, .. } if self.scans.key.as_deref() == Some(key.as_str()) => {
                self.scans.failed += 1;
                self.scan_count();
            }
            _ => {}
        }
        self.steady()
    }

    /// Hasil cari dari halaman scan yang sudah di-OCR, urut halaman.
    pub(super) fn scan_hits(&self, query: &str) -> Vec<Hit> {
        let mut pages: Vec<usize> = self.scans.pages.keys().copied().collect();
        pages.sort_unstable();
        pages
            .into_iter()
            .flat_map(|page| self.scan_page_hits(page, query))
            .collect()
    }

    pub fn scan_banner(&self) -> Banner {
        let s = &self.scans;
        if let Some((done, total)) = s.fetch {
            return fetch_banner(done, total);
        }
        if s.pack_wait.is_some() {
            return Banner::new("pack", pack_text());
        }
        if s.running {
            let name = s.lang.map_or("", lang_name);
            if s.preparing || s.total == 0 {
                return Banner::new("running", format!("OCR {name} · menyiapkan…"));
            }
            let mut banner = Banner::new("running", format!("OCR {name} · {}/{}", s.done, s.total));
            banner.progress = s.done as f32 / s.total as f32;
            return banner;
        }
        if let Some(message) = &s.notice {
            return Banner::new("notice", message.clone());
        }
        if s.declined || self.sizes.is_empty() {
            return Banner::new("", String::new());
        }
        let page = self.center_page();
        if let Some((lang, _)) = s.pages.get(&page) {
            let text = format!("OCR {} · hal. {} · ulangi:", lang_name(*lang), page + 1);
            let mut banner = Banner::new("done", text);
            banner.lang = lang.id();
            return banner;
        }
        if s.candidates.contains(&page) {
            let text = "Halaman ini berupa gambar. Jalankan OCR:".to_string();
            return Banner::new("offer", text);
        }
        Banner::new("", String::new())
    }

    fn scan_page_hits(&self, page: usize, query: &str) -> Vec<Hit> {
        let (Some((lang, scanned)), Some(&(_, height))) =
            (self.scans.pages.get(&page), self.sizes.get(page))
        else {
            return Vec::new();
        };
        scan_text::hits(*lang, page, height, scanned, query)
    }

    // Halaman yang sedang tampil memakai hasil baru tanpa menunggu dibuka ulang.
    fn refresh_scan_text(&mut self, page: usize) {
        if !self.texts.contains_key(&page) {
            return;
        }
        let Some((lang, scanned)) = self.scans.pages.get(&page) else {
            return;
        };
        let text = scan_text::page_text(*lang, scanned);
        self.texts.insert(page, Arc::new(text));
    }

    fn scan_count(&mut self) {
        let s = &mut self.scans;
        if !s.running {
            return;
        }
        s.done += 1;
        if s.done >= s.total {
            s.running = false;
            if s.failed > 0 {
                s.notice = Some(format!("{} halaman gagal di-OCR. Coba lagi.", s.failed));
            }
        }
    }
}
