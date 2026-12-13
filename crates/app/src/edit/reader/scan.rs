use pdfedit::{Error, ObjectKind, PageObject, ScanLine, ScanShot};

use super::{Doc, Entry, Reply};

const FONT: &str = "Times New Roman";

impl Doc {
    pub(super) fn scan(&mut self, page: usize, lines: &[ScanLine], width: u32) -> Reply {
        let found = match self.add_scan(page, lines) {
            Ok(found) => found,
            Err(e) => {
                return Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        };
        let family = found.first().and_then(|o| match &o.kind {
            ObjectKind::Text(t) => Some(t.style.font_family.clone()),
            _ => None,
        });
        let notice = match family {
            Some(family) => {
                let failed = self.replay_pending(page);
                let lost = if failed == 0 {
                    String::new()
                } else {
                    format!("; {failed} perubahan draft gagal dipulihkan")
                };
                format!(
                    "{} baris bisa diedit; teks baru memakai {family}, bukan font asli scan{lost}",
                    found.len()
                )
            }
            None => "Tidak ada baris teks yang bisa diedit di halaman scan ini".into(),
        };
        self.shown(page, None, width, false, Some(notice))
    }

    fn add_scan(&mut self, page: usize, lines: &[ScanLine]) -> Result<Vec<PageObject>, Error> {
        self.load(page)?;
        let mut probe = self.file.scan_probe(page)?;
        let pdf = std::mem::take(&mut probe.pdf);
        let shot = self
            .renderer
            .preview(pdf, probe.width)
            .ok_or_else(|| Error::Pdf("gambar scan gagal dirender".into()))?;
        let shot = ScanShot {
            width: shot.width,
            height: shot.height,
            rgba: shot.rgba,
        };
        let found = self.file.set_scan(page, probe, shot, lines, FONT)?;
        for map in [&mut self.originals, &mut self.pages] {
            if let Some(model) = map.get_mut(&page) {
                model.objects.extend(found.iter().cloned());
            }
        }
        Ok(found)
    }

    fn replay_pending(&mut self, page: usize) -> usize {
        let (now, later): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|e| e.page == page);
        self.pending = later;
        let mut failed = 0;
        for entry in now {
            if self.replay(entry).is_err() {
                failed += 1;
            }
        }
        self.remember();
        failed
    }
}
