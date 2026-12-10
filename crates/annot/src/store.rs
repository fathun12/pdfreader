use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{Annotation, Kind, Rgb};
use crate::plan::{Plan, Saved, Stale};
use crate::reader::Found;

#[derive(Default)]
pub struct Store {
    items: Vec<Annotation>,
    last_id: u64,
    removed: Vec<Stale>,
    edits: u64,
}

impl Store {
    pub fn add(&mut self, page: usize, kind: Kind, color: Rgb) -> u64 {
        self.edits += 1;
        let found = Found {
            page,
            kind,
            color,
            author: String::new(),
            note: None,
            origin: None,
        };
        self.push(found, true)
    }

    /// Anotasi dari file: bersih sampai diubah.
    pub fn import(&mut self, found: Found) -> u64 {
        self.push(found, false)
    }

    pub fn get(&self, id: u64) -> Option<&Annotation> {
        self.items.iter().find(|a| a.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Annotation> {
        self.items.iter()
    }

    pub fn remove(&mut self, id: u64) -> Option<Annotation> {
        let index = self.items.iter().position(|a| a.id == id)?;
        let item = self.items.remove(index);
        self.edits += 1;
        if let Some(origin) = item.origin {
            self.removed.push(Stale {
                page: item.page,
                origin,
            });
        }
        Some(item)
    }

    /// Mengembalikan halaman anotasi yang diubah.
    pub fn set_color(&mut self, id: u64, color: Rgb) -> Option<usize> {
        let item = self.items.iter_mut().find(|a| a.id == id)?;
        item.color = color;
        item.modified = now();
        item.dirty = true;
        self.edits += 1;
        Some(item.page)
    }

    /// Mengembalikan halaman anotasi yang diubah.
    pub fn set_note(&mut self, id: u64, note: Option<String>) -> Option<usize> {
        let item = self.items.iter_mut().find(|a| a.id == id)?;
        item.note = note;
        item.modified = now();
        item.dirty = true;
        self.edits += 1;
        Some(item.page)
    }

    /// Anotasi teratas (terakhir dibuat) di titik ruang PDF.
    pub fn hit(&self, page: usize, x: f32, y: f32, pad: f32) -> Option<u64> {
        self.items
            .iter()
            .rev()
            .find(|a| a.page == page && a.kind.hit(x, y, pad))
            .map(|a| a.id)
    }

    /// Semua goresan di halaman yang disentuh lingkaran (pusat di ruang PDF, jari-jari point).
    pub fn ink_at(&self, page: usize, x: f32, y: f32, radius: f32) -> Vec<u64> {
        self.on_page(page)
            .filter(|a| matches!(a.kind, Kind::Ink { .. }) && a.kind.hit(x, y, radius))
            .map(|a| a.id)
            .collect()
    }

    pub fn on_page(&self, page: usize) -> impl Iterator<Item = &Annotation> {
        self.items.iter().filter(move |a| a.page == page)
    }

    /// Ada perubahan yang belum ada di file.
    pub fn dirty(&self) -> bool {
        !self.removed.is_empty() || self.items.iter().any(|a| a.dirty)
    }

    pub fn plan(&self) -> Plan {
        let writes: Vec<Annotation> = self.items.iter().filter(|a| a.dirty).cloned().collect();
        let mut drops = self.removed.clone();
        drops.extend(writes.iter().filter_map(|a| {
            a.origin.map(|origin| Stale {
                page: a.page,
                origin,
            })
        }));
        Plan {
            writes,
            drops,
            edits: self.edits,
        }
    }

    /// Dipanggil setelah `save` berhasil. Bila store berubah selama menyimpan,
    /// anotasi tetap kotor dan ditulis lagi pada simpan berikutnya.
    pub fn mark_saved(&mut self, plan: &Plan, saved: &[Saved]) {
        let unchanged = self.edits == plan.edits;
        for s in saved {
            match self.items.iter_mut().find(|a| a.id == s.id) {
                Some(item) => {
                    item.origin = Some(s.origin);
                    item.dirty = item.dirty && !unchanged;
                }
                None => self.removed.push(Stale {
                    page: s.page,
                    origin: s.origin,
                }),
            }
        }
        self.removed.retain(|r| !plan.drops_origin(r.origin));
    }

    fn push(&mut self, found: Found, dirty: bool) -> u64 {
        let now = now();
        self.last_id += 1;
        self.items.push(Annotation {
            id: self.last_id,
            page: found.page,
            kind: found.kind,
            color: found.color,
            author: found.author,
            created: now,
            modified: now,
            note: found.note,
            origin: found.origin,
            dirty,
        });
        self.last_id
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
