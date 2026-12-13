use std::collections::HashSet;
use std::path::PathBuf;

use ttf_parser::{name_id, Face};

/// Nama font yang terpasang di komputer, dinormalkan.
#[derive(Clone, Default)]
pub struct InstalledFonts {
    names: HashSet<String>,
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
                    fonts.add_file(&data);
                }
            }
        }
        fonts
    }

    fn add_file(&mut self, data: &[u8]) {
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
                    name_id::POST_SCRIPT_NAME => self.add(&value),
                    name_id::FAMILY if family.is_empty() => family = value,
                    name_id::SUBFAMILY if style.is_empty() => style = value,
                    _ => {}
                }
            }
            if style == "Regular" {
                self.add(&family);
            }
            self.add(&format!("{family}{style}"));
        }
    }

    pub fn add(&mut self, name: &str) {
        self.names.insert(key(name));
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.contains(&key(name))
    }
}

fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
