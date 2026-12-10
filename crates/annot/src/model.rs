pub type Rgb = [u8; 3];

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
        }
    }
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
}
