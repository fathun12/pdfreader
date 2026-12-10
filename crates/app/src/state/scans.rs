use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ocr::Lang;

use super::{State, Update};

impl State {
    pub fn engine(&self) -> Option<engine::Worker> {
        self.worker.clone()
    }

    pub fn scan_path(&self) -> Arc<Mutex<Option<PathBuf>>> {
        Arc::clone(&self.scans.path)
    }

    pub fn scan_ready(&self) -> bool {
        self.scans.worker.is_some()
    }

    pub fn scan_attach(&mut self, worker: ocr::Worker) {
        self.scans.worker = Some(worker);
    }

    pub fn scan_notice(&mut self, message: String) -> Update {
        self.scans.cancel();
        self.scans.notice = Some(message);
        self.steady()
    }

    pub fn scan_pack_missing(&mut self, lang: Lang) -> Update {
        self.scans.pack_wait = Some(lang);
        self.steady()
    }

    pub fn scan_fetching(&self) -> bool {
        self.scans.fetch.is_some()
    }

    pub fn scan_fetch_begin(&mut self) -> Update {
        self.scans.fetch = Some((0, 0));
        self.steady()
    }

    pub fn scan_fetch_progress(&mut self, done: u64, total: u64) -> Update {
        self.scans.fetch = Some((done, total));
        self.steady()
    }

    /// Unduhan selesai. Bila berhasil, mengembalikan bahasa OCR yang tertunda.
    pub fn scan_fetch_end(&mut self, failure: Option<String>) -> (Update, Option<Lang>) {
        self.scans.fetch = None;
        let lang = self.scans.pack_wait.take();
        match failure {
            Some(message) => {
                self.scans.notice = Some(message);
                (self.steady(), None)
            }
            None => (self.steady(), lang),
        }
    }

    /// Mulai menyiapkan OCR. Mengembalikan file yang harus di-hash untuk kunci cache.
    pub fn scan_begin(&mut self, lang: Lang) -> Option<PathBuf> {
        let path = self.path.clone()?;
        if self.scans.running {
            return None;
        }
        self.worker.as_ref()?.textless();
        let scans = &mut self.scans;
        scans.lang = Some(lang);
        scans.key = None;
        scans.textless = None;
        scans.notice = None;
        scans.declined = false;
        scans.preparing = true;
        scans.running = true;
        scans.follow = true;
        scans.total = 0;
        scans.done = 0;
        scans.failed = 0;
        if let Ok(mut slot) = scans.path.lock() {
            *slot = Some(path.clone());
        }
        Some(path)
    }

    pub fn scan_textless(&mut self, pages: Vec<usize>) -> Update {
        if self.scans.preparing {
            self.scans.candidates.extend(pages.iter().copied());
            self.scans.textless = Some(pages);
        }
        self.try_launch()
    }

    pub fn scan_launch(&mut self, path: &Path, key: String) -> Update {
        if self.scans.preparing && self.is_current(path) {
            self.scans.key = Some(key);
        }
        self.try_launch()
    }

    pub fn scan_cancel(&mut self) -> Update {
        self.scans.cancel();
        self.steady()
    }

    /// Pada pemberitahuan: menutupnya. Pada tawaran atau hasil: menyembunyikan banner.
    pub fn scan_dismiss(&mut self) -> Update {
        if self.scans.pack_wait.take().is_none() && self.scans.notice.take().is_none() {
            self.scans.declined = true;
        }
        self.steady()
    }

    /// Ulangi OCR halaman yang sedang dilihat, boleh dengan bahasa lain.
    pub fn scan_redo(&mut self, lang: Lang) -> Update {
        let page = self.center_page();
        let (Some(key), false) = (self.scans.key.clone(), self.scans.running) else {
            return self.steady();
        };
        ocr::forget(&key, page, lang);
        self.scans.lang = Some(lang);
        self.scans.pages.remove(&page);
        self.scans.notice = None;
        self.scans.follow = false;
        self.scans.total = 1;
        self.scans.done = 0;
        self.scans.failed = 0;
        self.scans.running = true;
        if let Some(worker) = &self.scans.worker {
            worker.want(key, lang, vec![page]);
        }
        self.steady()
    }

    /// Antrean OCR mengikuti halaman yang sedang dilihat.
    pub(super) fn scan_follow(&mut self) {
        if !self.scans.running || !self.scans.follow || self.scans.preparing {
            return;
        }
        let center = self.center_page();
        if center.abs_diff(self.scans.center) < 3 {
            return;
        }
        let (Some(key), Some(lang)) = (self.scans.key.clone(), self.scans.lang) else {
            return;
        };
        self.scans.center = center;
        let order = self.scan_order(lang, center);
        self.scans.total = self.scans.done + order.len();
        if let Some(worker) = &self.scans.worker {
            worker.want(key, lang, order);
        }
    }

    pub(super) fn center_page(&self) -> usize {
        self.layout.locate(self.view.top + self.view.height / 2.0).0
    }

    // Kunci cache dan daftar halaman tanpa teks sama-sama harus sudah ada.
    fn try_launch(&mut self) -> Update {
        let ready = self.scans.preparing && self.scans.textless.is_some();
        let (Some(lang), Some(key), true) = (self.scans.lang, self.scans.key.clone(), ready) else {
            return self.steady();
        };
        self.scans.preparing = false;
        let center = self.center_page();
        self.scans.center = center;
        let order = self.scan_order(lang, center);
        self.scans.total = order.len();
        if order.is_empty() {
            self.scans.running = false;
        } else if let Some(worker) = &self.scans.worker {
            worker.want(key, lang, order);
        }
        self.steady()
    }

    // Halaman tanpa teks yang belum punya hasil, dari yang terdekat ke halaman yang dilihat.
    fn scan_order(&self, lang: Lang, center: usize) -> Vec<usize> {
        let mut pages: Vec<usize> = self
            .scans
            .textless
            .iter()
            .flatten()
            .copied()
            .filter(|p| self.scans.pages.get(p).is_none_or(|(l, _)| *l != lang))
            .collect();
        pages.sort_by_key(|&p| p.abs_diff(center));
        pages
    }
}
