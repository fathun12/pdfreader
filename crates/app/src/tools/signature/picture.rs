use std::path::Path;

use annot::Art;
use image::imageops::{self, FilterType};

const MAX_SIDE: u32 = 640;
// Kecerahan: gelap di bawah PAPER dianggap kertas, di atas INK dianggap tinta penuh.
const PAPER: f32 = 40.0;
const INK: f32 = 200.0;
const VISIBLE: u8 = 12;
const EDGE: u32 = 2;

/// Gambar tanda tangan jadi topeng alfa: latar terang dibuang, goresan gelap dipertahankan.
pub fn load(path: &Path) -> Result<(Art, [f32; 2]), String> {
    let mut img = image::open(path).map_err(|e| e.to_string())?.into_rgba8();
    let side = img.width().max(img.height());
    if side > MAX_SIDE {
        let k = MAX_SIDE as f32 / side as f32;
        let w = ((img.width() as f32 * k).round() as u32).max(1);
        let h = ((img.height() as f32 * k).round() as u32).max(1);
        img = imageops::resize(&img, w, h, FilterType::Triangle);
    }
    let (w, h) = img.dimensions();
    let alpha: Vec<u8> = img
        .pixels()
        .map(|p| {
            let [r, g, b, a] = p.0;
            let light = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
            let ink = ((255.0 - light - PAPER) / (INK - PAPER)).clamp(0.0, 1.0);
            (ink * f32::from(a)).round() as u8
        })
        .collect();

    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (i, &a) in alpha.iter().enumerate() {
        if a > VISIBLE {
            let (x, y) = (i as u32 % w, i as u32 / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x1 < x0 || y1 < y0 {
        return Err("tanda tangan tidak terbaca di gambar".into());
    }
    let (x0, y0) = (x0.saturating_sub(EDGE), y0.saturating_sub(EDGE));
    let (x1, y1) = ((x1 + EDGE).min(w - 1), (y1 + EDGE).min(h - 1));
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut cropped = Vec::with_capacity((cw * ch) as usize);
    for y in y0..=y1 {
        let row = (y * w + x0) as usize;
        cropped.extend_from_slice(&alpha[row..row + cw as usize]);
    }
    let art = Art::mask(cw, ch, &cropped).ok_or("gagal memampatkan gambar")?;
    Ok((art, [cw as f32, ch as f32]))
}
