use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use annot::Stamp;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    pub page: usize,
    pub id: u32,
    pub content: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct EditDraft {
    pub stamp: Stamp,
    pub texts: Vec<Entry>,
}

fn file(pdf: &Path) -> PathBuf {
    crate::autosave::draft_file(pdf).with_extension("edit.json")
}

pub(super) fn read(pdf: &Path) -> Option<EditDraft> {
    serde_json::from_slice(&fs::read(file(pdf)).ok()?).ok()
}

pub(super) fn write(pdf: &Path, draft: &EditDraft) -> io::Result<()> {
    let file = file(pdf);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(draft)?)?;
    fs::rename(&tmp, &file)
}

pub(super) fn remove(pdf: &Path) {
    let _ = fs::remove_file(file(pdf));
}
