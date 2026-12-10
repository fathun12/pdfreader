use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{Annotation, Kind, Rgb};

#[derive(Default)]
pub struct Store {
    items: Vec<Annotation>,
    last_id: u64,
}

impl Store {
    pub fn add(&mut self, page: usize, kind: Kind, color: Rgb) -> u64 {
        let now = now();
        self.last_id += 1;
        self.items.push(Annotation {
            id: self.last_id,
            page,
            kind,
            color,
            author: String::new(),
            created: now,
            modified: now,
            note: None,
        });
        self.last_id
    }

    pub fn get(&self, id: u64) -> Option<&Annotation> {
        self.items.iter().find(|a| a.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Annotation> {
        self.items.iter()
    }

    pub fn remove(&mut self, id: u64) -> Option<Annotation> {
        let index = self.items.iter().position(|a| a.id == id)?;
        Some(self.items.remove(index))
    }

    /// Mengembalikan halaman anotasi yang diubah.
    pub fn set_color(&mut self, id: u64, color: Rgb) -> Option<usize> {
        let item = self.items.iter_mut().find(|a| a.id == id)?;
        item.color = color;
        item.modified = now();
        Some(item.page)
    }

    /// Mengembalikan halaman anotasi yang diubah.
    pub fn set_note(&mut self, id: u64, note: Option<String>) -> Option<usize> {
        let item = self.items.iter_mut().find(|a| a.id == id)?;
        item.note = note;
        item.modified = now();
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
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
