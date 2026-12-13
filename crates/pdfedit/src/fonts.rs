use std::collections::{BTreeMap, HashMap};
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
    /// Nama font -> keluarganya.
    owners: HashMap<String, String>,
    /// Keluarga -> biasa, tebal, miring, tebal miring.
    families: BTreeMap<String, [Option<String>; 4]>,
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
            let mut posts = Vec::new();
            for name in face.names() {
                let Some(value) = name.to_string() else {
                    continue;
                };
                match name.name_id {
                    name_id::POST_SCRIPT_NAME => posts.push(value),
                    name_id::FAMILY if family.is_empty() => family = value,
                    name_id::SUBFAMILY if style.is_empty() => style = value,
                    _ => {}
                }
            }
            for post in posts {
                self.register(&post, path, index);
                self.owners.insert(key(&post), family.clone());
            }
            let full = format!("{family} {style}");
            self.register(&full, path, index);
            self.owners.insert(key(&full), family.clone());
            let slot = match style.as_str() {
                "Regular" => 0,
                "Bold" => 1,
                "Italic" | "Oblique" => 2,
                "Bold Italic" | "Bold Oblique" => 3,
                _ => continue,
            };
            let shown = if slot == 0 {
                self.register(&family, path, index);
                self.owners.insert(key(&family), family.clone());
                family.clone()
            } else {
                full
            };
            self.families.entry(family).or_default()[slot] = Some(shown);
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

    pub fn stand_in(&self, name: &str) -> Option<String> {
        let lower = name.to_lowercase();
        let family = if lower.contains("mono") || lower.contains("courier") {
            "Courier New"
        } else if lower.contains("sans") || lower.contains("arial") || lower.contains("helvetica") {
            "Arial"
        } else if [
            "serif", "times", "roman", "georgia", "garamond", "palatino", "cambria", "minion",
        ]
        .iter()
        .any(|k| lower.contains(k))
        {
            "Times New Roman"
        } else {
            return None;
        };
        let style = match traits(name) {
            (false, false) => "",
            (true, false) => " Bold",
            (false, true) => " Italic",
            (true, true) => " Bold Italic",
        };
        let full = format!("{family}{style}");
        self.has(&full).then_some(full)
    }

    pub fn file(&self, name: &str) -> Option<&FontFile> {
        self.names.get(&key(name))?.as_ref()
    }

    pub fn families(&self) -> impl Iterator<Item = &str> {
        self.families.keys().map(String::as_str)
    }

    /// Versi tebal atau miring dari keluarga font `name`.
    pub fn variant(&self, name: &str, bold: bool, italic: bool) -> Option<&str> {
        let family = self.owners.get(&key(name))?;
        self.families.get(family)?[usize::from(bold) + 2 * usize::from(italic)].as_deref()
    }

    /// Font dari satu keluarga, sedekat mungkin dengan tebal dan miring yang diminta.
    pub fn pick(&self, family: &str, bold: bool, italic: bool) -> Option<&str> {
        let set = self.families.get(family)?;
        set[usize::from(bold) + 2 * usize::from(italic)]
            .as_deref()
            .or_else(|| set.iter().flatten().next().map(String::as_str))
    }
}

/// Tebal dan miring menurut nama, aturan yang sama dengan pembaca.
pub fn traits(family: &str) -> (bool, bool) {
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
