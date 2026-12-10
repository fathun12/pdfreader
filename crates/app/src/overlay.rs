use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::app::OverlayItem;

const HIGHLIGHT_ALPHA: u8 = 140;

#[derive(Clone, Copy)]
pub struct Style {
    rgba: [u8; 4],
    /// Radius sudut sebagai pecahan tinggi kotak.
    round: f32,
}

pub const SELECTION: Style = Style {
    rgba: [47, 109, 246, 80],
    round: 0.25,
};

pub fn highlight([r, g, b]: [u8; 3]) -> Style {
    Style {
        rgba: [r, g, b, HIGHLIGHT_ALPHA],
        round: 0.4,
    }
}

/// Menggambar semua kotak (koordinat konten logis) jadi satu gambar transparan
/// seukuran area yang mencakup kotak-kotak itu, tepat di piksel fisik.
pub fn render(rects: &[[f32; 4]], dpr: f32, style: Style) -> Option<OverlayItem> {
    let (x0, y0, x1, y1) = extent(rects)?;
    let (bx, by) = ((x0 * dpr).floor(), (y0 * dpr).floor());
    let w = ((x1 * dpr).ceil() - bx).max(1.0) as u32;
    let h = ((y1 * dpr).ceil() - by).max(1.0) as u32;
    let mut pixmap = Pixmap::new(w, h)?;
    let mut builder = PathBuilder::new();
    for &[x, y, rw, rh] in rects {
        rounded(
            &mut builder,
            [x * dpr - bx, y * dpr - by, rw * dpr, rh * dpr],
            rh * dpr * style.round,
        );
    }
    let path = builder.finish()?;
    let mut paint = Paint::default();
    let [r, g, b, a] = style.rgba;
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pixmap.data(), w, h);
    Some(OverlayItem {
        x: bx / dpr,
        y: by / dpr,
        w: w as f32 / dpr,
        h: h as f32 / dpr,
        source: Image::from_rgba8_premultiplied(buffer),
    })
}

fn extent(rects: &[[f32; 4]]) -> Option<(f32, f32, f32, f32)> {
    rects
        .iter()
        .map(|&[x, y, w, h]| (x, y, x + w, y + h))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

fn rounded(path: &mut PathBuilder, [x, y, w, h]: [f32; 4], radius: f32) {
    let r = radius.min(w / 2.0).min(h / 2.0);
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.quad_to(x + w, y, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.quad_to(x + w, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.quad_to(x, y + h, x, y + h - r);
    path.line_to(x, y + r);
    path.quad_to(x, y, x + r, y);
    path.close();
}
