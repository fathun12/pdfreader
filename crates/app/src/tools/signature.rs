use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub mod pen;

/// Ukuran area gambar di layar, piksel logis.
pub const PAD_W: f32 = 400.0;
pub const PAD_H: f32 = 180.0;
pub const COLOR: [u8; 3] = [0x1E, 0x3A, 0x8A];
/// Lebar tanda tangan di halaman dalam point: kecil, sedang, besar.
pub const WIDTHS: [f32; 3] = [90.0, 140.0, 200.0];

/// Tanda tangan jadi: titik [x, y, tebal] dalam piksel area gambar, asal kiri-atas kotak pembungkus.
#[derive(Clone, Serialize, Deserialize)]
pub struct Signature {
    pub width: f32,
    pub height: f32,
    pub strokes: Vec<Vec<[f32; 3]>>,
}

impl Signature {
    /// Goresan diskalakan ke lebar `target` point. Mengembalikan (goresan, lebar, tinggi).
    pub fn placed(&self, target: f32) -> (Vec<Vec<[f32; 3]>>, f32, f32) {
        let k = target / self.width.max(1.0);
        let strokes = self
            .strokes
            .iter()
            .map(|s| s.iter().map(|&[x, y, w]| [x * k, y * k, w * k]).collect())
            .collect();
        (strokes, target, self.height * k)
    }
}

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("pdfreader").join("signature.json"))
}

pub fn load() -> Option<Signature> {
    let bytes = fs::read(file()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save(signature: &Signature) -> Result<(), String> {
    let path = file().ok_or("folder data tidak ditemukan")?;
    let dir = path.parent().ok_or("folder data tidak ditemukan")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec(signature).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}
