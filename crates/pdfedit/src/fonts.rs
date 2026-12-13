use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ttf_parser::{name_id, Face};

/// Letak berkas font di komputer.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFile {
    pub path: PathBuf,
    pub index: u32,
}

/// Nama font yang terpasang di komputer, dinormalkan, dengan letak berkasnya bila diketahui.
#[derive(Clone, Default)]
pub struct InstalledFonts {
    names: HashMap<String, Option<FontFile>>,
}

impl InstalledFonts {
    /// Membaca semua berkas font; panggil sekali, di luar thread UI.
    pub fn system() -> Self {
        let dirs = [
            std::env::var_os("WINDIR").map(|d| PathBuf::from(d).join("Fonts")),
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Fonts")),
        ];
        let mut fonts = Self::default();
        for dir in dirs.into_iter().flatten() {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path()) {
                let is_font = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    ["ttf", "otf", "ttc"].contains(&e.to_ascii_lowercase().as_str())
                });
                if let Some(data) = is_font.then(|| std::fs::read(&path).ok()).flatten() {
                    fonts.add_file(&data, &path);
                }
            }
        }
        fonts
    }

    /// Mendaftarkan satu berkas font (dipakai uji dan font tambahan).
    pub fn add_path(&mut self, path: &Path) -> std::io::Result<()> {
        let data = std::fs::read(path)?;
        self.add_file(&data, path);
        Ok(())
    }

    fn add_file(&mut self, data: &[u8], path: &Path) {
        for index in 0..ttf_parser::fonts_in_collection(data).unwrap_or(1) {
            let Ok(face) = Face::parse(data, index) else {
                continue;
            };
            let (mut family, mut style) = (String::new(), String::new());
            for name in face.names() {
                let Some(value) = name.to_string() else {
                    continue;
                };
                match name.name_id {
                    name_id::POST_SCRIPT_NAME => self.register(&value, path, index),
                    name_id::FAMILY if family.is_empty() => family = value,
                    name_id::SUBFAMILY if style.is_empty() => style = value,
                    _ => {}
                }
            }
            if style == "Regular" {
                self.register(&family, path, index);
            }
            self.register(&format!("{family}{style}"), path, index);
        }
    }

    fn register(&mut self, name: &str, path: &Path, index: u32) {
        let file = FontFile {
            path: path.to_path_buf(),
            index,
        };
        self.names.insert(key(name), Some(file));
    }

    /// Hanya nama, tanpa berkas (cukup untuk status font).
    pub fn add(&mut self, name: &str) {
        self.names.entry(key(name)).or_insert(None);
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.contains_key(&key(name))
    }

    pub fn file(&self, name: &str) -> Option<&FontFile> {
        self.names.get(&key(name))?.as_ref()
    }
}

/// Tebal dan miring menurut nama, aturan yang sama dengan pembaca.
pub(crate) fn traits(family: &str) -> (bool, bool) {
    let lower = family.to_lowercase();
    (
        lower.contains("bold"),
        lower.contains("italic") || lower.contains("oblique"),
    )
}

fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
