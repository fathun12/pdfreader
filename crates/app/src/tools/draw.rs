use annot::{Annotation, Kind};

pub const MARKER_WIDTH: f32 = 12.0;

use super::highlight::PALETTE;

pub const DEFAULT_COLOR: usize = 0;
/// Indeks ke `WIDTHS`.
pub const DEFAULT_WIDTH: usize = 1;

/// Tebal pena dalam point; urutannya sama dengan tiga pilihan di popover.
pub const WIDTHS: [f32; 3] = [1.0, 2.0, 4.0];

pub const INKS: [(&str, [u8; 3]); 6] = [
    ("Hitam", [0x22, 0x25, 0x2E]),
    ("Merah", [0xE5, 0x48, 0x4D]),
    ("Oranye", [0xF7, 0x6B, 0x15]),
    ("Hijau", [0x2B, 0xA4, 0x5A]),
    ("Biru", [0x2F, 0x6D, 0xF6]),
    ("Ungu", [0x7C, 0x4D, 0xFF]),
];

/// Titik yang lebih rapat dari ini (piksel logis layar) dibuang.
pub const MIN_GAP: f32 = 1.5;

/// Alat aktif yang menggambar atau menghapus goresan.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Other,
    Pen,
    Marker,
    Eraser,
}

impl Tool {
    pub fn from_id(id: &str) -> Self {
        match id {
            "draw" => Self::Pen,
            "marker" => Self::Marker,
            "eraser" => Self::Eraser,
            _ => Self::Other,
        }
    }
}

/// Goresan yang sedang digambar: titik dalam point halaman, asal kiri-atas.
pub struct Pen {
    pub page: usize,
    pub points: Vec<[f32; 2]>,
}

impl Pen {
    pub fn new(page: usize, start: [f32; 2]) -> Self {
        Self {
            page,
            points: vec![start],
        }
    }

    /// Menambah titik bila cukup jauh dari titik terakhir. `min_gap` dalam point.
    pub fn push(&mut self, point: [f32; 2], min_gap: f32) -> bool {
        let far = self
            .points
            .last()
            .is_none_or(|l| (point[0] - l[0]).hypot(point[1] - l[1]) >= min_gap);
        if far {
            self.points.push(point);
        }
        far
    }
}

/// Palet warna yang berlaku untuk jenis anotasi ini.
pub fn palette(a: &Annotation) -> &'static [(&'static str, [u8; 3])] {
    match a.kind {
        Kind::Ink { .. } if !a.style.marker => &INKS,
        Kind::Sign { .. } | Kind::Art { .. } => &INKS,
        _ => &PALETTE,
    }
}
