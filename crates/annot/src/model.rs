pub type Rgb = [u8; 3];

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
    Highlight { quads: Vec<Quad> },
    Underline { quads: Vec<Quad> },
}

impl Kind {
    pub fn quads(&self) -> &[Quad] {
        match self {
            Self::Highlight { quads } | Self::Underline { quads } => quads,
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
