use std::path::{Path, PathBuf};

use pdfops::Part;

use crate::app::{file_name, MergeRow};
use crate::ranges;

struct Item {
    path: PathBuf,
    pages: usize,
    text: String,
    /// Halaman terpilih (dari 0) atau alasan rentang tidak valid.
    picked: Result<Vec<usize>, String>,
}

/// Mode gabung: daftar file, rentang tiap file, dan status kerja.
#[derive(Default)]
pub struct Merger {
    items: Vec<Item>,
    busy: bool,
}

impl Merger {
    pub fn add(&mut self, path: PathBuf, pages: usize) {
        self.items.push(Item {
            picked: ranges::parse("", pages),
            path,
            pages,
            text: String::new(),
        });
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
    }

    pub fn shift(&mut self, index: usize, delta: isize) {
        let len = self.items.len();
        let target = index
            .checked_add_signed(delta)
            .filter(|&to| index < len && to < len);
        if let Some(to) = target {
            self.items.swap(index, to);
        }
    }

    pub fn set_range(&mut self, index: usize, text: &str) {
        if let Some(item) = self.items.get_mut(index) {
            item.text = text.to_string();
            item.picked = ranges::parse(text, item.pages);
        }
    }

    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn files(&self) -> usize {
        self.items.len()
    }

    /// Jumlah halaman hasil, dari rentang yang valid saja.
    pub fn pages(&self) -> usize {
        self.items
            .iter()
            .filter_map(|i| i.picked.as_ref().ok())
            .map(Vec::len)
            .sum()
    }

    pub fn ready(&self) -> bool {
        !self.busy && self.pages() > 0 && self.items.iter().all(|i| i.picked.is_ok())
    }

    pub fn parts(&self) -> Option<Vec<Part>> {
        if !self.ready() {
            return None;
        }
        self.items
            .iter()
            .map(|i| {
                let pages = i.picked.clone().ok()?;
                Some(Part {
                    path: i.path.clone(),
                    pages,
                })
            })
            .collect()
    }

    /// Folder file pertama, dipakai sebagai folder awal dialog simpan.
    pub fn folder(&self) -> Option<PathBuf> {
        self.items.first()?.path.parent().map(Path::to_path_buf)
    }

    pub fn row(&self, index: usize) -> Option<MergeRow> {
        let item = self.items.get(index)?;
        let (count, error) = match &item.picked {
            Ok(pages) => (pages.len(), String::new()),
            Err(message) => (0, message.clone()),
        };
        Some(MergeRow {
            name: file_name(&item.path).into(),
            pages: item.pages as i32,
            range: item.text.clone().into(),
            count: count as i32,
            error: error.into(),
        })
    }

    pub fn rows(&self) -> Vec<MergeRow> {
        (0..self.items.len())
            .filter_map(|index| self.row(index))
            .collect()
    }
}
