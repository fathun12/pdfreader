use std::fs;
use std::io;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::Serialize;

fn file(name: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("pdfreader").join(name)
}

pub fn read<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_slice(&fs::read(file(name)).ok()?).ok()
}

pub fn write<T: Serialize>(name: &str, value: &T) {
    if let Err(e) = try_write(name, value) {
        eprintln!("{name}: {e}");
    }
}

fn try_write<T: Serialize>(name: &str, value: &T) -> io::Result<()> {
    let target = file(name);
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = target.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, target)
}
