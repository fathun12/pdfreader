use annot::Art;
use serde::{Deserialize, Serialize};

pub mod library;
pub mod pen;
pub mod picture;
pub mod typed;

/// Ukuran area gambar di layar, piksel logis.
pub const PAD_W: f32 = 400.0;
pub const PAD_H: f32 = 180.0;
/// Tinta tanda tangan gambar.
pub const COLOR: [u8; 3] = [0x1E, 0x3A, 0x8A];
/// Tinta tanda tangan ketikan dan dari file (sama dengan Hitam di palet pena).
pub const BLACK: [u8; 3] = [0x22, 0x25, 0x2E];

/// Hasil pad gambar: titik [x, y, tebal] dalam piksel area gambar, asal kiri-atas kotak pembungkus.
#[derive(Clone, Serialize, Deserialize)]
pub struct Signature {
    pub width: f32,
    pub height: f32,
    pub strokes: Vec<Vec<[f32; 3]>>,
}

impl Signature {
    pub fn into_art(self) -> (Art, [f32; 2]) {
        let size = [self.width.max(1.0), self.height.max(1.0)];
        (Art::Strokes(self.strokes), size)
    }
}

pub fn color_of(art: &Art) -> [u8; 3] {
    match art {
        Art::Strokes(_) => COLOR,
        _ => BLACK,
    }
}

/// Lebar awal di halaman, dalam point: tinggi sekitar 60 pt, lebar paling banyak 140 pt.
pub fn default_width(size: [f32; 2]) -> f32 {
    (60.0 * size[0] / size[1].max(1.0)).min(140.0)
}
