use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config;

const FILE: &str = "session.json";
const RECENT: usize = 30;

/// Satu tab yang terbuka saat aplikasi ditutup.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub path: PathBuf,
    /// Halaman yang sedang dilihat, dari 0.
    pub page: usize,
}

/// File yang pernah dibuka. Sesi lama hanya menyimpan path, jadi `at` = 0 untuknya.
#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "Raw")]
pub struct Visit {
    pub path: PathBuf,
    /// Detik sejak epoch.
    pub at: u64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Raw {
    Path(PathBuf),
    Full { path: PathBuf, at: u64 },
}

impl From<Raw> for Visit {
    fn from(raw: Raw) -> Self {
        match raw {
            Raw::Path(path) => Self { path, at: 0 },
            Raw::Full { path, at } => Self { path, at },
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<Entry>,
    pub active: usize,
    /// Terbaru di depan.
    pub recent: Vec<Visit>,
    /// Berbintang, yang terbaru diberi bintang di depan.
    pub starred: Vec<PathBuf>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Session {
    pub fn load() -> Self {
        config::read(FILE).unwrap_or_default()
    }

    pub fn save(&self) {
        config::write(FILE, self);
    }

    pub fn touch(&mut self, path: &Path) {
        self.recent.retain(|v| v.path.as_path() != path);
        self.recent.insert(
            0,
            Visit {
                path: path.to_path_buf(),
                at: now(),
            },
        );
        self.recent.truncate(RECENT);
    }

    pub fn opened_at(&self, path: &Path) -> u64 {
        self.recent
            .iter()
            .find(|v| v.path.as_path() == path)
            .map_or(0, |v| v.at)
    }

    pub fn is_starred(&self, path: &Path) -> bool {
        self.starred.iter().any(|p| p.as_path() == path)
    }

    /// Membalik bintang; hasilnya true bila kini berbintang.
    pub fn toggle_star(&mut self, path: &Path) -> bool {
        let before = self.starred.len();
        self.starred.retain(|p| p.as_path() != path);
        if self.starred.len() == before {
            self.starred.insert(0, path.to_path_buf());
            true
        } else {
            false
        }
    }
}
