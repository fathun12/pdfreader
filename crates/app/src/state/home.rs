//! Beranda: file terbaru, berbintang, dan PDF di folder Dokumen.

mod folder;
mod format;

use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use slint::{Model, ModelRc, VecModel};

use super::State;
use crate::app::HomeRow;
use crate::session;

pub use folder::documents;

/// Satu file di daftar beranda. `at` dalam detik sejak epoch, 0 bila tidak diketahui.
pub struct Item {
    pub path: PathBuf,
    pub at: u64,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Recent,
    Starred,
    Documents,
}

impl Section {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "recent" => Some(Self::Recent),
            "starred" => Some(Self::Starred),
            "documents" => Some(Self::Documents),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Home {
    rows: Rc<VecModel<HomeRow>>,
    shown: Vec<PathBuf>,
}

/// Membaca ukuran tiap file dan membuang yang sudah hilang. Boleh dari thread biasa.
pub fn stat(sources: Vec<(PathBuf, u64)>) -> Vec<Item> {
    sources
        .into_iter()
        .filter_map(|(path, at)| {
            let meta = fs::metadata(&path).ok()?;
            meta.is_file().then_some(Item {
                size: meta.len(),
                path,
                at,
            })
        })
        .collect()
}

impl State {
    pub fn home_model(&self) -> ModelRc<HomeRow> {
        ModelRc::from(Rc::clone(&self.home.rows))
    }

    /// (path, waktu buka) yang sudah diketahui; Dokumen dicari controller di thread sendiri.
    pub fn home_sources(&self, section: Section) -> Vec<(PathBuf, u64)> {
        match section {
            Section::Recent => self.recent_visits(),
            Section::Starred => self
                .starred_paths()
                .into_iter()
                .map(|path| {
                    let at = self.opened_at(&path);
                    (path, at)
                })
                .collect(),
            Section::Documents => Vec::new(),
        }
    }

    pub fn home_show(&mut self, items: Vec<Item>) {
        let now = session::now();
        let rows: Vec<HomeRow> = items
            .iter()
            .map(|item| HomeRow {
                name: format::name(&item.path).into(),
                folder: format::folder(&item.path).into(),
                opened: format::when(item.at, now).into(),
                size: format::size(item.size).into(),
                starred: self.is_starred(&item.path),
            })
            .collect();
        self.home.shown = items.into_iter().map(|item| item.path).collect();
        self.home.rows.set_vec(rows);
    }

    pub fn home_clear(&mut self) {
        self.home.shown.clear();
        self.home.rows.set_vec(Vec::new());
    }

    pub fn home_path(&self, index: usize) -> Option<PathBuf> {
        self.home.shown.get(index).cloned()
    }

    /// Membalik bintang baris ini. Hasil: (kini berbintang, nama file).
    pub fn home_star(&mut self, index: usize) -> Option<(bool, String)> {
        let path = self.home.shown.get(index)?.clone();
        let starred = self.toggle_star(&path);
        if let Some(mut row) = self.home.rows.row_data(index) {
            row.starred = starred;
            self.home.rows.set_row_data(index, row);
        }
        Some((starred, format::name(&path)))
    }
}
