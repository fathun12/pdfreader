use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{ModelRc, VecModel};

use super::State;
use crate::app::RecentItem;
use crate::session::Session;
use crate::settings::Settings;
use crate::tools::draw::{INKS, WIDTHS};
use crate::tools::highlight::PALETTE;

// Daftar terakhir dibuka yang ditampilkan di layar awal.
const SHOWN: usize = 5;

#[derive(Default)]
pub(super) struct Prefs {
    settings: Settings,
    settings_dirty: bool,
    session: Session,
    session_dirty: bool,
    recent: Rc<VecModel<RecentItem>>,
    shown: Vec<PathBuf>,
}

impl State {
    pub fn load_prefs(&mut self, mut settings: Settings, session: Session) {
        if !["system", "light", "dark"].contains(&settings.theme.as_str()) {
            settings.theme = "system".into();
        }
        if settings.ocr != "arabic" {
            settings.ocr = "latin".into();
        }
        settings.highlight = settings.highlight.min(PALETTE.len() - 1);
        settings.ink = settings.ink.min(INKS.len() - 1);
        settings.width = settings.width.min(WIDTHS.len() - 1);
        self.color = settings.highlight;
        self.ink_color = settings.ink;
        self.pen_width = settings.width;
        self.prefs.settings = settings;
        self.prefs.session = session;
        self.refresh_recent();
    }

    pub fn settings(&self) -> Settings {
        self.prefs.settings.clone()
    }

    /// Pengaturan yang perlu ditulis ke disk; `force` menulis tanpa melihat perubahan.
    pub fn take_settings(&mut self, force: bool) -> Option<Settings> {
        let due = std::mem::take(&mut self.prefs.settings_dirty) || force;
        due.then(|| self.prefs.settings.clone())
    }

    pub fn take_session(&mut self, force: bool) -> Option<Session> {
        if !self.prefs.session_dirty && !force {
            return None;
        }
        self.prefs.session_dirty = false;
        let (tabs, active) = self.open_entries();
        self.prefs.session.tabs = tabs;
        self.prefs.session.active = active;
        Some(self.prefs.session.clone())
    }

    pub fn set_theme(&mut self, mode: &str) {
        let mode = mode.to_string();
        self.tweak(|s| s.theme = mode);
    }

    pub fn set_author(&mut self, text: &str) {
        self.store.set_author(text.to_string());
        let text = text.to_string();
        self.tweak(|s| s.author = text);
    }

    pub fn set_ocr_default(&mut self, id: &str) {
        let id = id.to_string();
        self.tweak(|s| s.ocr = id);
    }

    pub fn recent_model(&self) -> ModelRc<RecentItem> {
        ModelRc::from(Rc::clone(&self.prefs.recent))
    }

    pub fn recent_path(&self, index: usize) -> Option<PathBuf> {
        self.prefs.shown.get(index).cloned()
    }

    pub(super) fn tweak(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.prefs.settings);
        self.prefs.settings_dirty = true;
    }

    pub(super) fn session_changed(&mut self) {
        self.prefs.session_dirty = true;
    }

    pub(super) fn saved_session(&self) -> Session {
        self.prefs.session.clone()
    }

    pub(super) fn remember(&mut self, path: &Path) {
        self.prefs.session.touch(path);
        self.refresh_recent();
    }

    pub(super) fn refresh_recent(&mut self) {
        self.prefs.shown = self
            .prefs
            .session
            .recent
            .iter()
            .filter(|p| p.is_file())
            .take(SHOWN)
            .cloned()
            .collect();
        let rows: Vec<RecentItem> = self
            .prefs
            .shown
            .iter()
            .map(|p| RecentItem {
                name: name(p).into(),
                folder: folder(p).into(),
            })
            .collect();
        self.prefs.recent.set_vec(rows);
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn folder(path: &Path) -> String {
    path.parent()
        .map_or_else(String::new, |d| d.display().to_string())
}
