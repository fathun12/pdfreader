mod bidi;
mod cache;
mod detect;
mod error;
mod fetch;
mod input;
mod layout;
mod model_pack;
mod pipeline;
mod recognize;
mod source;
mod worker;

use serde::{Deserialize, Serialize};

pub use cache::{cached_key, carry, file_key, forget};
pub use error::Error;
pub use fetch::install as install_pack;
pub use model_pack::Pack;
pub use source::BYTES as PACK_BYTES;
pub use worker::{Event, Worker};

/// Lebar render halaman (px) yang dipakai untuk OCR.
pub const RENDER_WIDTH: u32 = 1600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Latin,
    Arabic,
}

impl Lang {
    pub fn id(self) -> &'static str {
        match self {
            Self::Latin => "latin",
            Self::Arabic => "arabic",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "latin" => Some(Self::Latin),
            "arabic" => Some(Self::Arabic),
            _ => None,
        }
    }
}

/// Gambar satu halaman yang akan dikenali.
pub struct Scan {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Piksel per point.
    pub scale: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Line {
    /// Teks dalam urutan logis.
    pub text: String,
    /// x, y, lebar, tinggi dalam point, asal kiri-atas halaman.
    pub rect: [f32; 4],
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Page {
    /// Urut baca.
    pub lines: Vec<Line>,
}
