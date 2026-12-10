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

/// Kunci file bila ia punya hasil OCR di cache. Dipanggil sebelum file ditimpa.
pub fn cached_key(path: &Path) -> Option<String> {
    if !root().is_dir() {
        return None;
    }
    let key = file_key(path).ok()?;
    root().join(&key).is_dir().then_some(key)
}

/// Menyalin hasil OCR versi lama file ke versi barunya (hash berubah setelah simpan).
pub fn carry(old_key: &str, path: &Path) -> io::Result<()> {
    let new_key = file_key(path)?;
    if new_key == old_key {
        return Ok(());
    }
    let target = root().join(&new_key);
    fs::create_dir_all(&target)?;
    for entry in fs::read_dir(root().join(old_key))? {
        let from = entry?.path();
        let Some(name) = from.file_name() else {
            continue;
        };
        let to = target.join(name);
        if to.extension().is_some_and(|e| e == "json") && !to.exists() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Membuang hasil OCR satu halaman dari cache.
pub fn forget(key: &str, page: usize, lang: Lang) {
    let _ = fs::remove_file(file(key, page, lang));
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

fn root() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("pdfreader").join("ocr")
}

// "v1" dinaikkan bila hasil pipeline berubah, supaya cache lama tidak dipakai.
fn file(key: &str, page: usize, lang: Lang) -> PathBuf {
    root()
        .join(key)
        .join(format!("{page}-{}.v1.json", lang.id()))
}
