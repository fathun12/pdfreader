use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::history::{History, States};
use crate::model::{Annotation, Kind, ObjRef, Placement, Rgb, Style};
use crate::plan::{Plan, Saved, Stale};
use crate::reader::Found;

/// Anotasi sebagaimana tertulis di file.
#[derive(Clone, Serialize, Deserialize)]
struct Filed {
    origin: ObjRef,
    annotation: Annotation,
}

/// Isi store untuk draft pemulihan.
#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    items: Vec<Annotation>,
    file: Vec<Filed>,
    last_id: u64,
}

#[derive(Default)]
pub struct Store {
    /// Urut id; yang terakhir digambar paling atas.
    items: Vec<Annotation>,
    file: BTreeMap<u64, Filed>,
    last_id: u64,
    revision: u64,
    author: String,
    history: History,
}

impl Store {
    pub fn add(&mut self, page: usize, kind: Kind, color: Rgb) -> u64 {
        self.add_styled(page, kind, color, Style::default())
    }

    pub fn add_styled(&mut self, page: usize, kind: Kind, color: Rgb, style: Style) -> u64 {
        let author = self.author.clone();
        let mut item = self.create(page, kind, color, author, None);
        item.style = style;
        let id = item.id;
        self.history.record(id, None, Some(item.clone()));
        self.put(id, Some(item));
        id
    }

    /// Anotasi dari file: tidak masuk riwayat dan belum dianggap berubah.
    pub fn import(&mut self, found: Found) {
        let mut item = self.create(
            found.page,
            found.kind,
            found.color,
            found.author,
            found.note,
        );
        item.style = found.style;
        if let Some(origin) = found.origin {
            let filed = Filed {
                origin,
                annotation: item.clone(),
            };
            self.file.insert(item.id, filed);
        }
        self.items.push(item);
    }

    /// Penulis untuk anotasi yang dibuat berikutnya.
    pub fn set_author(&mut self, author: String) {
        self.author = author;
    }

    pub fn get(&self, id: u64) -> Option<&Annotation> {
        self.items.get(self.index(id).ok()?)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Annotation> {
        self.items.iter()
    }

    pub fn remove(&mut self, id: u64) -> Option<Annotation> {
        let item = self.get(id)?.clone();
        self.history.record(id, Some(item.clone()), None);
        self.put(id, None);
        Some(item)
    }

    /// Mengembalikan halaman anotasi bila warnanya berubah.
    pub fn set_color(&mut self, id: u64, color: Rgb) -> Option<usize> {
        self.change(id, |a| a.color = color)
    }

    /// Mengembalikan halaman anotasi bila komentarnya berubah.
    pub fn set_note(&mut self, id: u64, note: Option<String>) -> Option<usize> {
        self.change(id, |a| a.note = note)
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

    /// Tanda tangan teratas di titik ruang PDF.
    pub fn hit_art(&self, page: usize, x: f32, y: f32, pad: f32) -> Option<u64> {
        self.items
            .iter()
            .rev()
            .find(|a| a.page == page && matches!(a.kind, Kind::Art { .. }) && a.kind.hit(x, y, pad))
            .map(|a| a.id)
    }

    /// Mengganti letak tanda tangan. Mengembalikan halaman bila berubah.
    pub fn set_art(&mut self, id: u64, at: Placement) -> Option<usize> {
        self.change(id, |a| {
            if let Kind::Art { at: old, .. } = &mut a.kind {
                *old = at;
            }
        })
    }

    pub fn on_page(&self, page: usize) -> impl Iterator<Item = &Annotation> {
        self.items.iter().filter(move |a| a.page == page)
    }

    /// Perubahan berikutnya menjadi satu langkah undo baru.
    pub fn begin(&mut self) {
        self.history.begin();
    }

    /// Mengembalikan halaman yang perlu digambar ulang.
    pub fn undo(&mut self) -> BTreeSet<usize> {
        let states = self.history.undo();
        self.apply(states)
    }

    pub fn redo(&mut self) -> BTreeSet<usize> {
        let states = self.history.redo();
        self.apply(states)
    }

    /// Naik setiap kali isi atau status simpan berubah.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Ada perubahan yang belum ada di file.
    pub fn dirty(&self) -> bool {
        self.items.iter().any(|a| !self.in_file(a))
            || self.file.keys().any(|&id| self.index(id).is_err())
    }

    pub fn plan(&self) -> Plan {
        let writes = self
            .items
            .iter()
            .filter(|a| !self.in_file(a))
            .cloned()
            .collect();
        let drops = self
            .file
            .values()
            .filter(|f| self.get(f.annotation.id) != Some(&f.annotation))
            .map(|f| Stale {
                page: f.annotation.page,
                origin: f.origin,
            })
            .collect();
        Plan { writes, drops }
    }

    /// Dipanggil setelah `save` berhasil.
    pub fn mark_saved(&mut self, plan: &Plan, saved: &[Saved]) {
        self.file.retain(|_, f| !plan.drops_origin(f.origin));
        for s in saved {
            if let Some(a) = plan.writes.iter().find(|a| a.id == s.id) {
                let filed = Filed {
                    origin: s.origin,
                    annotation: a.clone(),
                };
                self.file.insert(s.id, filed);
            }
        }
        self.revision += 1;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            items: self.items.clone(),
            file: self.file.values().cloned().collect(),
            last_id: self.last_id,
        }
    }

    pub fn restore(&mut self, snapshot: Snapshot) {
        self.items = snapshot.items;
        self.file = snapshot
            .file
            .into_iter()
            .map(|f| (f.annotation.id, f))
            .collect();
        self.last_id = snapshot.last_id;
        self.history = History::default();
        self.revision += 1;
    }

    fn create(
        &mut self,
        page: usize,
        kind: Kind,
        color: Rgb,
        author: String,
        note: Option<String>,
    ) -> Annotation {
        let now = now();
        self.last_id += 1;
        Annotation {
            style: Style::default(),
            id: self.last_id,
            page,
            kind,
            color,
            author,
            created: now,
            modified: now,
            note,
        }
    }

    fn change(&mut self, id: u64, edit: impl FnOnce(&mut Annotation)) -> Option<usize> {
        let before = self.get(id)?.clone();
        let mut after = before.clone();
        edit(&mut after);
        if after == before {
            return None;
        }
        after.modified = now();
        let page = after.page;
        self.history.record(id, Some(before), Some(after.clone()));
        self.put(id, Some(after));
        Some(page)
    }

    fn apply(&mut self, states: States) -> BTreeSet<usize> {
        states
            .into_iter()
            .filter_map(|(id, state)| self.put(id, state))
            .collect()
    }

    fn put(&mut self, id: u64, state: Option<Annotation>) -> Option<usize> {
        self.revision += 1;
        match (self.index(id), state) {
            (Ok(i), Some(a)) => {
                let page = a.page;
                self.items[i] = a;
                Some(page)
            }
            (Err(i), Some(a)) => {
                let page = a.page;
                self.items.insert(i, a);
                Some(page)
            }
            (Ok(i), None) => Some(self.items.remove(i).page),
            (Err(_), None) => None,
        }
    }

    fn index(&self, id: u64) -> Result<usize, usize> {
        self.items.binary_search_by_key(&id, |a| a.id)
    }

    fn in_file(&self, a: &Annotation) -> bool {
        self.file.get(&a.id).is_some_and(|f| f.annotation == *a)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
