use std::fmt::Write;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{Lang, Page};

/// Kunci cache: hash isi file.
pub fn file_key(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let key = hasher.finalize().iter().fold(String::new(), |mut s, byte| {
        let _ = write!(s, "{byte:02x}");
        s
    });
    Ok(key)
}

pub(crate) fn get(key: &str, page: usize, lang: Lang) -> Option<Page> {
    serde_json::from_slice(&fs::read(file(key, page, lang)).ok()?).ok()
}

pub(crate) fn put(key: &str, page: usize, lang: Lang, text: &Page) -> io::Result<()> {
    let target = file(key, page, lang);
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = target.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(text)?)?;
    fs::rename(&tmp, target)
}

// "v1" dinaikkan bila hasil pipeline berubah, supaya cache lama tidak dipakai.
fn file(key: &str, page: usize, lang: Lang) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("pdfreader")
        .join("ocr")
        .join(key)
        .join(format!("{page}-{}.v1.json", lang.id()))
}