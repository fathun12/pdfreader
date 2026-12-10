use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::store::Snapshot;

/// Penanda versi file PDF: draft hanya berlaku untuk versi yang sama.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    len: u64,
    modified: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> Self {
        fs::metadata(path)
            .map(|m| Self {
                len: m.len(),
                modified: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
            })
            .unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize)]
pub struct Draft {
    pub stamp: Stamp,
    pub snapshot: Snapshot,
}

impl Draft {
    pub fn read(file: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }

    pub fn write(&self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(&tmp, file)
    }
}
