use std::path::{Path, PathBuf};

use super::State;
use crate::session::Session;
use crate::settings::Settings;
use crate::tools::draw::{INKS, WIDTHS};
use crate::tools::highlight::PALETTE;

#[derive(Default)]
pub(super) struct Prefs {
    settings: Settings,
    settings_dirty: bool,
    session: Session,
    session_dirty: bool,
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

    pub fn set_glass(&mut self, on: bool) {
        self.tweak(|s| s.glass = on);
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
    }

    pub(super) fn recent_visits(&self) -> Vec<(PathBuf, u64)> {
        let recent = &self.prefs.session.recent;
        recent.iter().map(|v| (v.path.clone(), v.at)).collect()
    }

    pub(super) fn starred_paths(&self) -> Vec<PathBuf> {
        self.prefs.session.starred.clone()
    }

    pub(super) fn opened_at(&self, path: &Path) -> u64 {
        self.prefs.session.opened_at(path)
    }

    pub(super) fn is_starred(&self, path: &Path) -> bool {
        self.prefs.session.is_starred(path)
    }

    pub(super) fn toggle_star(&mut self, path: &Path) -> bool {
        let on = self.prefs.session.toggle_star(path);
        self.prefs.session_dirty = true;
        on
    }
}
