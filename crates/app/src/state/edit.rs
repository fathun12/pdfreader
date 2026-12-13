use std::path::PathBuf;

use slint::Image;

use super::{State, Update, KEY_ZOOM};
use crate::edit::ScanStep;

// Skala 1 (piksel per point) ditampilkan sebagai 75%.
const PERCENT: f32 = 75.0;

pub struct Sheet {
    pub image: Image,
    pub width: f32,
    pub height: f32,
    pub percent: i32,
}

impl State {
    pub fn annot_dirty(&self) -> bool {
        self.store.dirty()
    }

    pub fn edit_tabs_changed(&self) {
        self.sync_tabs();
    }

    pub fn edit_worker(&self) -> Option<engine::Worker> {
        self.worker.clone()
    }

    /// Dokumen dan halaman yang sedang dilihat.
    pub fn edit_target(&self) -> Option<(PathBuf, usize)> {
        if self.sizes.is_empty() {
            return None;
        }
        let (page, _) = self.layout.locate(self.view.top + self.view.height / 2.0);
        Some((self.path.clone()?, page))
    }

    pub fn edit_show(&mut self, page: usize) -> Update {
        let update = self.goto_page(page);
        self.request_render();
        update
    }

    pub fn edit_zoom(&mut self, out: bool) -> Update {
        let now = self.scale * PERCENT;
        let next = if out { now / KEY_ZOOM } else { now * KEY_ZOOM };
        let center = (self.view.width / 2.0, self.view.height / 2.0);
        self.zoom_by(next.clamp(25.0, 400.0) / now, center)
    }

    pub fn edit_sheet(&self, page: usize) -> Option<Sheet> {
        let slot = self.layout.slot(page)?;
        let image = self.images.get(&page).map(|(_, image)| image.clone());
        Some(Sheet {
            image: image.unwrap_or_default(),
            width: self.snap(slot.w),
            height: self.snap(slot.h),
            percent: (self.scale * PERCENT).round() as i32,
        })
    }

    /// Langkah berikutnya untuk mendapatkan teks OCR satu halaman.
    pub fn edit_scan(&self, page: usize) -> ScanStep {
        let scans = &self.scans;
        if let Some((lang, found)) = scans.pages.get(&page) {
            return ScanStep::Ready(*lang, found.clone());
        }
        if scans.pack_wait.is_some() {
            return ScanStep::NoPack;
        }
        if let Some(message) = &scans.notice {
            return ScanStep::Failed(message.clone());
        }
        let skipped = scans.textless.as_ref().is_some_and(|l| !l.contains(&page));
        if scans.preparing || (scans.running && !skipped) {
            ScanStep::Wait
        } else if scans.key.is_some() {
            ScanStep::Ask
        } else {
            ScanStep::Start
        }
    }

    /// OCR satu halaman yang tidak masuk antrean dokumen.
    pub fn edit_scan_ask(&mut self, page: usize) {
        let (Some(key), Some(lang)) = (self.scans.key.clone(), self.scans.lang) else {
            return;
        };
        self.scans.cancel();
        self.scans.running = true;
        self.scans.follow = false;
        self.scans.total = 1;
        self.scans.done = 0;
        self.scans.failed = 0;
        if let Some(list) = &mut self.scans.textless {
            list.push(page);
        }
        if let Some(worker) = &self.scans.worker {
            worker.want(key, lang, vec![page]);
        }
    }
}
