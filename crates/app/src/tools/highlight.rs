use annot::Quad;
use engine::PageText;

use super::select;

pub const DEFAULT: usize = 0;

pub const PALETTE: [(&str, [u8; 3]); 6] = [
    ("Kuning", [0xFF, 0xE5, 0x8A]),
    ("Hijau", [0xB8, 0xEB, 0xC5]),
    ("Biru", [0xBB, 0xD8, 0xFF]),
    ("Pink", [0xFF, 0xC4, 0xD6]),
    ("Ungu", [0xD9, 0xC7, 0xFF]),
    ("Oranye", [0xFF, 0xD3, 0xA8]),
];

/// Satu kotak per baris dari karakter `from..=to`, di ruang PDF.
pub fn quads(text: &PageText, from: usize, to: usize, page_height: f32) -> Vec<Quad> {
    select::line_rects(text, from, to)
        .into_iter()
        .map(|rect| annot::from_view(rect, page_height))
        .collect()
}
