use pdfedit::{assign, current, Id, Layer};

use super::{Doc, Reply};
use crate::ranges;

pub(in crate::edit) struct Form {
    pub layer: Layer,
    pub range: String,
}

fn range_text(pages: &[usize], total: usize) -> String {
    if pages.len() == total {
        return String::new();
    }
    let mut parts = Vec::new();
    let mut at = 0;
    while let Some(&first) = pages.get(at) {
        let mut last = first;
        while pages.get(at + 1) == Some(&(last + 1)) {
            at += 1;
            last += 1;
        }
        parts.push(if first == last {
            format!("{}", first + 1)
        } else {
            format!("{}-{}", first + 1, last + 1)
        });
        at += 1;
    }
    parts.join(", ")
}

impl Doc {
    pub(super) fn decorated(&self) -> bool {
        self.history.decor() != self.file.decor()
    }

    pub(super) fn form(&self, kind: u8, page: usize) -> Form {
        let (mut layer, pages) = current(self.history.decor(), kind);
        let mut range = range_text(&pages, self.file.page_count());
        if kind == 4 {
            let pending = self.history.decor().get(&page).and_then(|d| d.crop);
            let saved = || {
                let original = self.originals.get(&page)?;
                self.file.margins(page, original.frame).ok()
            };
            layer = Layer::Crop(pending.or_else(saved));
            if pages.is_empty() {
                range = (page + 1).to_string();
            }
        }
        Form { layer, range }
    }

    pub(super) fn decorate(
        &mut self,
        page: usize,
        layer: Layer,
        range: &str,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        self.typed = None;
        self.fresh = None;
        let pages = if layer.is_none() {
            Ok(Vec::new())
        } else {
            ranges::parse(range, self.file.page_count())
        };
        let pages = match pages {
            Ok(pages) => pages,
            Err(message) => {
                let text = format!("Rentang halaman: {message}");
                return self.shown(page, active, width, false, Some(text));
            }
        };
        if !layer.is_none() {
            if let Err(e) = self.file.check_layer(&layer) {
                return self.shown(page, active, width, false, Some(e.to_string()));
            }
        }
        if let Layer::Crop(Some(margins)) = &layer {
            let failed = pages
                .iter()
                .find_map(|&i| self.file.crop_frame(i, *margins).err());
            if let Some(e) = failed {
                return self.shown(page, active, width, false, Some(e.to_string()));
            }
        }
        let next = assign(self.history.decor(), &layer, &pages);
        if &next == self.history.decor() {
            let text = "Tidak ada yang berubah";
            return self.shown(page, active, width, false, Some(text.into()));
        }
        let notice = if layer.is_none() {
            "Dihapus dari semua halaman".to_string()
        } else {
            format!("Diterapkan pada {} halaman", pages.len())
        };
        self.history.set_decor(page, next);
        match self.draw(page, active, width) {
            Ok(mut drawn) => {
                drawn.notice = Some(notice);
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                self.history.revert(&mut self.pages);
                Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        }
    }
}
