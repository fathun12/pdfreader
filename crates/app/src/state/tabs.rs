use std::path::{Path, PathBuf};
use std::rc::Rc;

use annot::Snapshot;
use engine::PageSize;
use slint::{Model, ModelRc, VecModel};

use super::{Fit, State, Update, View};
use crate::app::TabRow;
use crate::layout::Layout;
use crate::session::Entry;

/// Posisi dan zoom yang diingat saat tab ditinggalkan.
#[derive(Clone, Copy)]
struct Place {
    top: f32,
    left: f32,
    scale: f32,
    fit: Option<Fit>,
}

struct Tab {
    path: PathBuf,
    /// Halaman terakhir dilihat (dari 0), dipakai bila belum ada `place`.
    page: usize,
    place: Option<Place>,
    /// Perubahan anotasi yang belum disimpan saat tab ditinggalkan.
    snapshot: Option<Snapshot>,
}

impl Tab {
    fn new(path: PathBuf, page: usize) -> Self {
        Self {
            path,
            page,
            place: None,
            snapshot: None,
        }
    }

    fn title(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }
}

#[derive(Default)]
pub(super) struct Tabs {
    list: Vec<Tab>,
    active: usize,
    model: Rc<VecModel<TabRow>>,
}

impl State {
    pub fn tab_model(&self) -> ModelRc<TabRow> {
        ModelRc::from(Rc::clone(&self.tabs.model))
    }

    pub fn has_tabs(&self) -> bool {
        !self.tabs.list.is_empty()
    }

    pub fn active_tab(&self) -> usize {
        self.tabs.active
    }

    pub fn tab_path(&self, index: usize) -> Option<PathBuf> {
        self.tabs.list.get(index).map(|t| t.path.clone())
    }

    pub fn tab_name(&self, index: usize) -> String {
        self.tabs
            .list
            .get(index)
            .map(Tab::title)
            .unwrap_or_default()
    }

    pub fn tab_dirty(&self, index: usize) -> bool {
        self.tabs.list.get(index).is_some_and(|t| self.dirty_of(t))
    }

    /// Membuka tab sesi terakhir (hanya tab aktif yang dimuat) dan file dari baris perintah.
    pub fn start(&mut self, open: Option<PathBuf>) {
        let saved = self.saved_session();
        let wanted = saved.tabs.get(saved.active).map(|e| e.path.clone());
        self.tabs.list = saved
            .tabs
            .iter()
            .filter(|e| e.path.is_file())
            .map(|e| Tab::new(e.path.clone(), e.page))
            .collect();
        let mut active = wanted
            .and_then(|path| self.tabs.list.iter().position(|t| t.path == path))
            .unwrap_or(0);
        if let Some(path) = open {
            let path = std::path::absolute(&path).unwrap_or(path);
            active = match self.tabs.list.iter().position(|t| t.path == path) {
                Some(index) => index,
                None => {
                    self.tabs.list.push(Tab::new(path, 0));
                    self.tabs.list.len() - 1
                }
            };
        }
        self.tabs.active = active;
        if let Some(path) = self.tab_path(active) {
            self.request_open(path);
        }
        self.session_changed();
        self.sync_tabs();
    }

    /// Membuka file di tab baru, atau pindah ke tab yang sudah memuatnya.
    pub fn open_file(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if let Some(index) = self.tabs.list.iter().position(|t| t.path == path) {
            self.activate(index);
            return;
        }
        if self.locked() {
            return;
        }
        self.park();
        self.tabs.list.push(Tab::new(path.clone(), 0));
        self.tabs.active = self.tabs.list.len() - 1;
        self.request_open(path);
        self.session_changed();
        self.sync_tabs();
    }

    pub fn activate(&mut self, index: usize) {
        if self.locked() || index == self.tabs.active {
            return;
        }
        let Some(path) = self.tab_path(index) else {
            return;
        };
        self.park();
        self.tabs.active = index;
        self.request_open(path);
        self.session_changed();
        self.sync_tabs();
    }

    pub fn cycle(&mut self, forward: bool) {
        let count = self.tabs.list.len();
        if count < 2 {
            return;
        }
        let active = self.tabs.active;
        let next = if forward {
            (active + 1) % count
        } else {
            (active + count - 1) % count
        };
        self.activate(next);
    }

    /// Menutup tab. Pemanggil menghapus draft bila perubahannya dibuang.
    pub fn close_tab(&mut self, index: usize) -> Update {
        if self.locked() || index >= self.tabs.list.len() {
            return self.steady();
        }
        let closed = self.tabs.list.remove(index);
        // Draft tidak boleh ditulis ulang untuk dokumen yang baru ditutup.
        if self.path.as_deref() == Some(closed.path.as_path()) {
            self.path = None;
        }
        self.session_changed();
        let active = self.tabs.active;
        let update = if self.tabs.list.is_empty() {
            self.tabs.active = 0;
            self.clear_document()
        } else if index < active {
            self.tabs.active -= 1;
            self.steady()
        } else if index == active {
            self.tabs.active = index.min(self.tabs.list.len() - 1);
            if let Some(next) = self.tab_path(self.tabs.active) {
                self.request_open(next);
            }
            self.steady()
        } else {
            self.steady()
        };
        self.sync_tabs();
        update
    }

    /// Tab yang gagal dibuka dibuang. True bila masih ada tab lain.
    pub fn open_failed(&mut self, path: &Path) -> (Update, bool) {
        let Some(index) = self.tabs.list.iter().position(|t| t.path == path) else {
            return (self.steady(), self.has_tabs());
        };
        self.tabs.list.remove(index);
        self.session_changed();
        let active = self.tabs.active;
        let update = if self.tabs.list.is_empty() {
            self.tabs.active = 0;
            self.path = None;
            self.clear_document()
        } else {
            if index < active {
                self.tabs.active -= 1;
            } else if index == active {
                self.tabs.active = index.min(self.tabs.list.len() - 1);
                if let Some(next) = self.tab_path(self.tabs.active) {
                    self.request_open(next);
                }
            }
            self.steady()
        };
        self.sync_tabs();
        (update, self.has_tabs())
    }

    /// Dokumen baru terbuka: tampilan kembali ke posisi terakhir tab ini.
    pub fn open_tab(&mut self, sizes: Vec<PageSize>) -> Update {
        let update = self.open(sizes);
        let author = self.settings().author;
        self.store.set_author(author);
        let Some(path) = self.path.clone() else {
            return update;
        };
        self.remember(&path);
        self.session_changed();
        let Some(tab) = self.tabs.list.iter_mut().find(|t| t.path == path) else {
            return update;
        };
        let place = tab.place.take();
        let page = std::mem::take(&mut tab.page);
        match place {
            Some(place) => self.resume(place),
            None if page > 0 => self.goto_page(page),
            None => update,
        }
    }

    /// Perubahan anotasi yang belum disimpan dari saat tab ini ditinggalkan.
    pub fn take_parked(&mut self, path: &Path) -> Option<Snapshot> {
        if !self.is_current(path) {
            return None;
        }
        self.tabs
            .list
            .iter_mut()
            .find(|t| t.path == path)?
            .snapshot
            .take()
    }

    /// File diganti nama lewat Simpan sebagai.
    pub(super) fn rename_tab(&mut self, from: &Path, to: &Path) {
        if from == to {
            return;
        }
        let Some(index) = self.tabs.list.iter().position(|t| t.path == from) else {
            return;
        };
        if let Some(tab) = self.tabs.list.get_mut(index) {
            tab.path = to.to_path_buf();
        }
        let other = self
            .tabs
            .list
            .iter()
            .enumerate()
            .position(|(i, t)| i != index && t.path == to);
        if let Some(other) = other {
            self.tabs.list.remove(other);
            if other < self.tabs.active {
                self.tabs.active -= 1;
            }
        }
        self.session_changed();
        self.sync_tabs();
    }

    pub(super) fn open_entries(&self) -> (Vec<Entry>, usize) {
        let live = self.center_page();
        let entries = self
            .tabs
            .list
            .iter()
            .map(|tab| {
                let loaded = self.path.as_deref() == Some(tab.path.as_path());
                Entry {
                    path: tab.path.clone(),
                    page: if loaded { live } else { tab.page },
                }
            })
            .collect();
        (entries, self.tabs.active)
    }

    pub(super) fn sync_tabs(&self) {
        let rows: Vec<TabRow> = self
            .tabs
            .list
            .iter()
            .enumerate()
            .map(|(index, tab)| TabRow {
                title: tab.title().into(),
                dirty: self.dirty_of(tab),
                active: index == self.tabs.active,
            })
            .collect();
        if self.tabs.model.iter().ne(rows.iter().cloned()) {
            self.tabs.model.set_vec(rows);
        }
    }

    // Tab yang dokumennya sedang tampil memakai store hidup; lainnya memakai simpanan.
    fn dirty_of(&self, tab: &Tab) -> bool {
        if crate::edit::pending(&tab.path) {
            return true;
        }
        if self.path.as_deref() == Some(tab.path.as_path()) {
            self.store.dirty()
        } else {
            tab.snapshot.is_some()
        }
    }

    // Hanya menyimpan bila dokumen yang tampil memang milik tab aktif: tab yang
    // belum selesai dimuat tidak boleh menimpa simpanannya dengan dokumen lain.
    pub(super) fn park(&mut self) {
        self.close_editor(true);
        let place = Place {
            top: self.view.top,
            left: self.view.left,
            scale: self.scale,
            fit: self.fit,
        };
        let page = self.center_page();
        let snapshot = self.store.dirty().then(|| self.store.snapshot());
        let current = self.path.clone();
        let Some(tab) = self.tabs.list.get_mut(self.tabs.active) else {
            return;
        };
        if current.as_deref() == Some(tab.path.as_path()) {
            tab.page = page;
            tab.place = Some(place);
            tab.snapshot = snapshot;
        }
    }

    fn resume(&mut self, place: Place) -> Update {
        self.fit = place.fit;
        let scale = if place.fit.is_some() {
            self.target_scale(self.view)
        } else {
            place.scale
        };
        self.scale = scale;
        self.layout = Layout::new(&self.sizes, scale, self.view.width);
        let max_top = (self.layout.total() - self.view.height).max(0.0);
        let max_left = (self.layout.width() - self.view.width).max(0.0);
        let view = View {
            top: place.top.clamp(0.0, max_top),
            left: place.left.clamp(0.0, max_left),
            ..self.view
        };
        self.settle(view)
    }

    fn clear_document(&mut self) -> Update {
        if let Some(worker) = &self.worker {
            worker.detach();
        }
        self.open(Vec::new())
    }
}
