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

    pub fn on_page(&self, page: usize) -> impl Iterator<Item = &Annotation> {
        self.items.iter().filter(move |a| a.page == page)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
