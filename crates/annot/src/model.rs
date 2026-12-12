use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];

/// Nomor objek dan generasi di file PDF.
pub type ObjRef = (u32, u16);

/// Sisi ikon sticky note, dalam point.
pub const NOTE_SIZE: f32 = 20.0;

/// Kotak di ruang PDF: point, asal kiri-bawah halaman.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quad {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Highlight {
        quads: Vec<Quad>,
    },
    Underline {
        quads: Vec<Quad>,
    },
    /// Sudut kiri-atas ikon di ruang PDF.
    Note {
        point: [f32; 2],
    },
    /// Tanda tangan: titik [x, y, tebal] di ruang PDF (asal kiri-bawah), tebal berubah sepanjang goresan.
    Sign {
        strokes: Vec<Vec<[f32; 3]>>,
    },
    /// Goresan pena: deret titik di ruang PDF (asal kiri-bawah); `width` dalam point.
    Ink {
        strokes: Vec<Vec<[f32; 2]>>,
        width: f32,
    },
    /// Tanda tangan gambar, ketikan, atau berkas. `size` = ukuran ruang seni, `at` = letaknya di halaman.
    Art {
        art: Art,
        size: [f32; 2],
        at: Placement,
    },
}

/// Isi tanda tangan di ruang seni (asal kiri-atas, y ke bawah).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Art {
    /// Goresan: titik [x, y, tebal].
    Strokes(Vec<Vec<[f32; 3]>>),
    /// Kontur terisi, mis. huruf ketikan.
    Shapes(Vec<Vec<[f32; 2]>>),
    /// Topeng alfa 8 bit (zlib); warnanya mengikuti warna anotasi.
    Mask { w: u32, h: u32, z: Vec<u8> },
}

impl Art {
    pub fn mask(w: u32, h: u32, alpha: &[u8]) -> Option<Self> {
        let mut packer = ZlibEncoder::new(Vec::new(), Compression::fast());
        packer.write_all(alpha).ok()?;
        Some(Self::Mask {
            w,
            h,
            z: packer.finish().ok()?,
        })
    }

    /// Alfa mentah (w * h byte) dari topeng.
    pub fn alpha(&self) -> Option<Vec<u8>> {
        let Self::Mask { w, h, z } = self else {
            return None;
        };
        let want = (*w as usize) * (*h as usize);
        let mut out = Vec::with_capacity(want);
        ZlibDecoder::new(z.as_slice()).read_to_end(&mut out).ok()?;
        (out.len() == want).then_some(out)
    }
}

/// Letak tanda tangan di ruang anotasi (point, asal kiri-bawah).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    /// Derajat, searah jarum jam di layar.
    pub turn: f32,
    /// Cermin atas-bawah.
    pub flip: bool,
}

impl Placement {
    /// Titik ruang seni (asal kiri-atas) ke ruang anotasi (asal kiri-bawah).
    pub fn map(&self, size: [f32; 2], [ax, ay]: [f32; 2]) -> [f32; 2] {
        let k = self.width / size[0].max(1.0);
        let (lx, mut ly) = ((ax - size[0] / 2.0) * k, (ay - size[1] / 2.0) * k);
        if self.flip {
            ly = -ly;
        }
        let (s, c) = self.turn.to_radians().sin_cos();
        [self.x + lx * c - ly * s, self.y - (lx * s + ly * c)]
    }

    /// Matriks [a b c d e f] dari ruang seni ke ruang tujuan `to`.
    pub fn matrix(&self, size: [f32; 2], to: impl Fn([f32; 2]) -> [f32; 2]) -> [f32; 6] {
        let at = |p: [f32; 2]| to(self.map(size, p));
        let (o, x, y) = (at([0.0, 0.0]), at([1.0, 0.0]), at([0.0, 1.0]));
        [
            x[0] - o[0],
            x[1] - o[1],
            y[0] - o[0],
            y[1] - o[1],
            o[0],
            o[1],
        ]
    }
}

fn art_bounds(size: [f32; 2], at: &Placement) -> Vec<Quad> {
    let corners = [
        [0.0, 0.0],
        [size[0], 0.0],
        [0.0, size[1]],
        [size[0], size[1]],
    ];
    let mut it = corners.map(|p| at.map(size, p)).into_iter();
    let Some(first) = it.next() else {
        return Vec::new();
    };
    let mut q = Quad {
        left: first[0],
        bottom: first[1],
        right: first[0],
        top: first[1],
    };
    for [x, y] in it {
        q.left = q.left.min(x);
        q.bottom = q.bottom.min(y);
        q.right = q.right.max(x);
        q.top = q.top.max(y);
    }
    vec![q]
}

impl Kind {
    /// Kotak yang ditempati anotasi, di ruang PDF.
    pub fn bounds(&self) -> Vec<Quad> {
        match self {
            Self::Highlight { quads } | Self::Underline { quads } => quads.clone(),
            Self::Note { point: [x, y] } => vec![Quad {
                left: *x,
                bottom: y - NOTE_SIZE,
                right: x + NOTE_SIZE,
                top: *y,
            }],
            Self::Ink { strokes, width } => ink_bounds(strokes, *width),
            Self::Sign { strokes } => sign_bounds(strokes),
            Self::Art { size, at, .. } => art_bounds(*size, at),
        }
    }
}

fn sign_bounds(strokes: &[Vec<[f32; 3]>]) -> Vec<Quad> {
    let mut points = strokes.iter().flatten();
    let Some(&[x0, y0, w0]) = points.next() else {
        return Vec::new();
    };
    let (mut left, mut bottom) = (x0 - w0 / 2.0, y0 - w0 / 2.0);
    let (mut right, mut top) = (x0 + w0 / 2.0, y0 + w0 / 2.0);
    for &[x, y, w] in points {
        left = left.min(x - w / 2.0);
        bottom = bottom.min(y - w / 2.0);
        right = right.max(x + w / 2.0);
        top = top.max(y + w / 2.0);
    }
    vec![Quad {
        left,
        bottom,
        right,
        top,
    }]
}

// Kotak pembungkus semua titik, diperbesar setengah tebal garis.
fn ink_bounds(strokes: &[Vec<[f32; 2]>], width: f32) -> Vec<Quad> {
    let mut points = strokes.iter().flatten();
    let Some(&[x0, y0]) = points.next() else {
        return Vec::new();
    };
    let (mut left, mut bottom, mut right, mut top) = (x0, y0, x0, y0);
    for &[x, y] in points {
        left = left.min(x);
        bottom = bottom.min(y);
        right = right.max(x);
        top = top.max(y);
    }
    let pad = width / 2.0;
    vec![Quad {
        left: left - pad,
        bottom: bottom - pad,
        right: right + pad,
        top: top + pad,
    }]
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// Persen, 1-100.
    pub opacity: u8,
    /// Goresan stabilo (Ink dengan Multiply).
    pub marker: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            opacity: 100,
            marker: false,
        }
    }
}

impl Style {
    pub fn alpha(self) -> u8 {
        (u16::from(self.opacity.min(100)) * 255 / 100) as u8
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    #[serde(default)]
    pub style: Style,
    pub id: u64,
    /// Halaman dari 0.
    pub page: usize,
    pub kind: Kind,
    pub color: Rgb,
    pub author: String,
    /// Detik sejak epoch Unix.
    pub created: u64,
    pub modified: u64,
    pub note: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_center_corner_and_flip() {
        let at = Placement {
            x: 100.0,
            y: 200.0,
            width: 50.0,
            turn: 0.0,
            flip: false,
        };
        let size = [40.0, 20.0];
        let c = at.map(size, [20.0, 10.0]);
        assert!((c[0] - 100.0).abs() < 1e-3 && (c[1] - 200.0).abs() < 1e-3);
        let corner = at.map(size, [0.0, 0.0]);
        assert!(corner[0] < 100.0 && corner[1] > 200.0);
        let flipped = Placement { flip: true, ..at }.map(size, [0.0, 0.0]);
        assert!(flipped[1] < 200.0);
    }
}
