use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use super::Item;

const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";
const NO_WINDOW: u32 = 0x0800_0000;
const MAX: usize = 300;

/// PDF langsung di folder Dokumen Windows (subfolder tidak dimasuki), terbaru diubah di depan.
pub fn documents() -> Result<Vec<Item>, String> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    dirs.extend(registry());
    if let Some(home) = std::env::var_os("USERPROFILE") {
        dirs.push(Path::new(&home).join("Documents"));
    }
    dirs.retain(|d| d.is_dir());
    dirs.dedup_by(|a, b| same(a, b));
    if dirs.is_empty() {
        return Err("Folder Dokumen tidak ditemukan".into());
    }
    let mut items = Vec::new();
    let mut failure = None;
    for dir in &dirs {
        if let Err(e) = read(dir, &mut items) {
            failure = Some(e);
        }
    }
    if let (true, Some(e)) = (items.is_empty(), failure) {
        return Err(e);
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.at));
    items.truncate(MAX);
    Ok(items)
}

fn read(dir: &Path, items: &mut Vec<Item>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() {
            items.push(Item {
                path,
                at: secs(meta.modified()),
                size: meta.len(),
            });
        }
    }
    Ok(())
}

fn secs(time: io::Result<SystemTime>) -> u64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

// Lokasi Dokumen yang sebenarnya (bisa dipindah ke OneDrive atau drive lain).
fn registry() -> Option<PathBuf> {
    let out = Command::new("reg")
        .args(["query", KEY, "/v", "Personal"])
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("Personal"))?;
    let value = line
        .split_once("REG_EXPAND_SZ")
        .or_else(|| line.split_once("REG_SZ"))?
        .1;
    Some(PathBuf::from(expand(value.trim())))
}

// %NAMA% diganti isi variabel lingkungan; yang tidak dikenal dibiarkan.
fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push('%');
            rest = after;
            continue;
        };
        let name = &after[..end];
        match std::env::var(name) {
            Ok(value) => out.push_str(&value),
            Err(_) => {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}
