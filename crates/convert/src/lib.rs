//! Konversi PDF ke format lain. Tidak tahu Slint maupun pdfium: menerima teks dan gambar halaman.

mod docx;
mod jpeg;
mod pptx;
mod rtf;
mod text;
mod xlsx;
mod zip;

use std::io;

pub use docx::write_docx;
pub use jpeg::encode_jpeg;
pub use pptx::Deck;
pub use rtf::write_rtf;
pub use text::is_rtl;
pub use xlsx::write_xlsx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Docx,
    Pptx,
    Xlsx,
    Jpeg,
    Rtf,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Pptx => "pptx",
            Self::Xlsx => "xlsx",
            Self::Jpeg => "jpg",
            Self::Rtf => "rtf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Docx => "Word",
            Self::Pptx => "PowerPoint",
            Self::Xlsx => "Excel",
            Self::Jpeg => "JPEG",
            Self::Rtf => "RTF",
        }
    }
}

/// Potongan teks satu sel; `x` adalah tepi kirinya dalam point.
#[derive(Clone)]
pub struct Cell {
    pub text: String,
    pub x: f32,
}

#[derive(Clone)]
pub struct Line {
    pub text: String,
    /// x, y, lebar, tinggi dalam point, asal kiri-atas halaman.
    pub rect: [f32; 4],
    pub rtl: bool,
    pub cells: Vec<Cell>,
}

#[derive(Clone)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<Line>,
}

/// Gambar halaman RGBA 8-bit.
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("JPEG gagal dibuat: {0}")]
    Image(#[from] image::ImageError),
    #[error("Ukuran halaman tidak valid")]
    Size,
    #[error("Tidak ada halaman untuk dikonversi")]
    Empty,
    #[error("Hasil terlalu besar untuk satu file")]
    TooBig,
}
