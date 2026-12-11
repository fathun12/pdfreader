use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;

use crate::{Error, Shot};

/// RGBA menjadi JPEG (alpha dibuang; halaman PDF dirender di atas putih).
pub fn encode_jpeg(shot: &Shot, quality: u8) -> Result<Vec<u8>, Error> {
    let pixels = (shot.width as usize) * (shot.height as usize);
    if pixels == 0 || shot.rgba.len() != pixels * 4 {
        return Err(Error::Size);
    }
    let (chunks, _) = shot.rgba.as_chunks::<4>();
    let rgb: Vec<u8> = chunks.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::new();
    {
        let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
        encoder.encode(&rgb, shot.width, shot.height, ExtendedColorType::Rgb8)?;
    }
    Ok(out)
}
