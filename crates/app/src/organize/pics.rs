use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use engine::PageBitmap;
use slint::Image;

use crate::bridge;

/// Thumbnail per halaman sumber, beserta gambar yang sudah diputar.
#[derive(Default)]
pub struct Pics {
    bitmaps: HashMap<usize, Arc<PageBitmap>>,
    images: HashMap<(usize, i32), Image>,
}

impl Pics {
    pub fn has(&self, source: usize) -> bool {
        self.bitmaps.contains_key(&source)
    }

    pub fn add(&mut self, source: usize, bitmap: Arc<PageBitmap>) {
        self.images.retain(|&(s, _), _| s != source);
        self.bitmaps.insert(source, bitmap);
    }

    pub fn image(&mut self, source: usize, turn: i32) -> Option<Image> {
        if let Some(image) = self.images.get(&(source, turn)) {
            return Some(image.clone());
        }
        let bitmap = self.bitmaps.get(&source)?;
        let image = if turn == 0 {
            bridge::to_image(bitmap)
        } else {
            bridge::to_image(&turned(bitmap, turn))
        };
        self.images.insert((source, turn), image.clone());
        Some(image)
    }

    /// Membuang gambar halaman yang tidak lagi terlihat.
    pub fn keep(&mut self, shown: &HashSet<usize>) {
        self.bitmaps.retain(|source, _| shown.contains(source));
        self.images.retain(|(source, _), _| shown.contains(source));
    }
}

// Putaran searah jarum jam: 90, 180, atau 270 derajat.
fn turned(source: &PageBitmap, turn: i32) -> PageBitmap {
    let (w, h) = (source.width as usize, source.height as usize);
    let (nw, nh) = if turn % 180 == 0 { (w, h) } else { (h, w) };
    let mut rgba = vec![0_u8; nw * nh * 4];
    let (pixels, _) = source.rgba.as_chunks::<4>();
    for (i, pixel) in pixels.iter().take(w * h).enumerate() {
        let (x, y) = (i % w, i / w);
        let (nx, ny) = match turn {
            90 => (h - 1 - y, x),
            180 => (w - 1 - x, h - 1 - y),
            270 => (y, w - 1 - x),
            _ => (x, y),
        };
        let at = (ny * nw + nx) * 4;
        if let Some(slot) = rgba.get_mut(at..at + 4) {
            slot.copy_from_slice(pixel);
        }
    }
    PageBitmap {
        width: nw as u32,
        height: nh as u32,
        rgba,
    }
}
