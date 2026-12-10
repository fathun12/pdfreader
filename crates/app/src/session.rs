use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config;

const FILE: &str = "session.json";
const RECENT: usize = 10;

/// Satu tab yang terbuka saat aplikasi ditutup.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub path: PathBuf,
    /// Halaman yang sedang dilihat, dari 0.
    pub page: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<Entry>,
    pub active: usize,
    /// Terbaru di depan.
    pub recent: Vec<PathBuf>,
}

impl Session {
    pub fn load() -> Self {
        config::read(FILE).unwrap_or_default()
    }

    pub fn save(&self) {
        config::write(FILE, self);
    }

    pub fn touch(&mut self, path: &Path) {
        self.recent.retain(|p| p.as_path() != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT);
    }
}
