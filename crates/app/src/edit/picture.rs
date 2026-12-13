use std::path::Path;
use std::sync::Arc;

use pdfedit::{Error, Id, ImageObject, ObjectKind, PageObject, PdfPageModel, RawImage, RectPt};

const MAX_PIXELS: u64 = 40_000_000;
const FILL: f32 = 0.6;
const PT_PER_PX: f32 = 0.75;

pub(super) fn decode(path: &Path, model: &PdfPageModel, id: Id) -> Result<PageObject, Error> {
    let rgba = image::open(path)
        .map_err(|e| Error::Io(e.to_string()))?
        .to_rgba8();
    let (w, h) = rgba.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Error::Unsupported("gambar terlalu besar".into()));
    }
    let count = w as usize * h as usize;
    let mut rgb = Vec::with_capacity(count * 3);
    let mut alpha = Vec::with_capacity(count);
    for pixel in rgba.pixels() {
        rgb.extend_from_slice(&pixel.0[..3]);
        alpha.push(pixel.0[3]);
    }
    let opaque = alpha.iter().all(|a| *a == 255);
    let data = RawImage {
        width: w,
        height: h,
        rgb,
        alpha: (!opaque).then_some(alpha),
    };
    let [left, bottom, right, top] = model.frame.crop();
    let (page_w, page_h) = (right - left, top - bottom);
    let natural = [w as f32 * PT_PER_PX, h as f32 * PT_PER_PX];
    let scale = (page_w * FILL / natural[0])
        .min(page_h * FILL / natural[1])
        .min(1.0);
    let (bw, bh) = (natural[0] * scale, natural[1] * scale);
    let bounds = RectPt {
        x: left + (page_w - bw) / 2.0,
        y: bottom + (page_h - bh) / 2.0,
        w: bw,
        h: bh,
    };
    Ok(PageObject {
        id,
        bounds,
        rotation_deg: 0.0,
        matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        source: Vec::new(),
        kind: ObjectKind::Image(ImageObject {
            key: 0,
            flip_h: false,
            flip_v: false,
            crop: None,
            opacity: 1.0,
            fresh: Some(Arc::new(data)),
        }),
    })
}
