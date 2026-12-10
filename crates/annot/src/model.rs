pub type Rgb = [u8; 3];

/// Nomor objek dan generasi di file PDF.
pub type ObjRef = (u32, u16);

/// Sisi ikon sticky note, dalam point.
pub const NOTE_SIZE: f32 = 20.0;

/// Kotak di ruang PDF: point, asal kiri-bawah halaman.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
}

#[derive(Clone, Debug)]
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
    /// Goresan pena: deret titik di ruang PDF (asal kiri-bawah); `width` dalam point.
    Ink {
        strokes: Vec<Vec<[f32; 2]>>,
        width: f32,
    },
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
        }
    }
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

#[derive(Clone, Debug)]
pub struct Annotation {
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
    /// Objek anotasi ini di file; None bila belum pernah disimpan.
    pub origin: Option<ObjRef>,
    /// Belum sama dengan isi file.
    pub dirty: bool,
}
