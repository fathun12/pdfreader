use serde::{Deserialize, Serialize};

use crate::config;
use crate::tools::{draw, highlight};

const FILE: &str = "settings.json";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "system", "light", atau "dark".
    pub theme: String,
    pub author: String,
    /// Indeks palet sorot, palet pena, dan tebal pena yang terakhir dipakai.
    pub highlight: usize,
    pub ink: usize,
    pub width: usize,
    /// Bahasa OCR yang disorot di banner: "latin" atau "arabic".
    pub ocr: String,
    /// Latar blur (akrilik Windows); false = solid.
    pub glass: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            author: std::env::var("USERNAME").unwrap_or_default(),
            highlight: highlight::DEFAULT,
            ink: draw::DEFAULT_COLOR,
            width: draw::DEFAULT_WIDTH,
            ocr: "latin".into(),
            glass: true,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        config::read(FILE).unwrap_or_default()
    }

    pub fn save(&self) {
        config::write(FILE, self);
    }
}
