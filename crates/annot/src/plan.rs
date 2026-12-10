use std::collections::BTreeSet;

use crate::model::{Annotation, ObjRef};

/// Objek anotasi lama di file yang harus dilepas dari /Annots halamannya.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stale {
    pub page: usize,
    pub origin: ObjRef,
}

/// Perubahan yang belum ada di file. Dibuat `Store::plan`, dipakai `save` di thread lain.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub(crate) writes: Vec<Annotation>,
    pub(crate) drops: Vec<Stale>,
    pub(crate) edits: u64,
}

/// Anotasi yang baru ditulis beserta objeknya di file.
#[derive(Clone, Copy, Debug)]
pub struct Saved {
    pub id: u64,
    pub page: usize,
    pub origin: ObjRef,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.drops.is_empty()
    }

    pub(crate) fn pages(&self) -> BTreeSet<usize> {
        let writes = self.writes.iter().map(|a| a.page);
        let drops = self.drops.iter().map(|d| d.page);
        writes.chain(drops).collect()
    }

    pub(crate) fn drops_origin(&self, id: ObjRef) -> bool {
        self.drops.iter().any(|d| d.origin == id)
    }
}
