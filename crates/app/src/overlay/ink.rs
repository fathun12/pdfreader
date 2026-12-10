use tiny_skia::{BlendMode, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::item;
use crate::app::OverlayItem;

/// Menggambar satu goresan ke `pixmap`. Titik dan `width` dalam piksel pixmap.
pub fn paint(
    pixmap: &mut Pixmap,
    points: &[(f32, f32)],
    width: f32,
    [r, g, b, a]: [u8; 4],
    blend: BlendMode,
) {
    let mut builder = PathBuilder::new();
    curve(&mut builder, points);
    let Some(path) = builder.finish() else { return };
    let mut color = Paint::default();
    color.set_color_rgba8(r, g, b, a);
    color.blend_mode = blend;
    color.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &color, &stroke, Transform::identity(), None);
}

/// Pratinjau goresan yang sedang digambar. Titik dalam koordinat konten logis,
/// `width` dalam piksel logis.
pub fn preview(points: &[[f32; 2]], width: f32, color: [u8; 4], dpr: f32) -> Option<OverlayItem> {
    if points.is_empty() {
        return None;
    }
    let scaled: Vec<(f32, f32)> = points.iter().map(|p| (p[0] * dpr, p[1] * dpr)).collect();
    let init = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let (x0, y0, x1, y1) = scaled.iter().fold(init, |a, &(x, y)| {
        (a.0.min(x), a.1.min(y), a.2.max(x), a.3.max(y))
    });
    let pad = width * dpr / 2.0 + 1.0;
    let (bx, by) = ((x0 - pad).floor(), (y0 - pad).floor());
    let w = ((x1 + pad).ceil() - bx).max(1.0) as u32;
    let h = ((y1 + pad).ceil() - by).max(1.0) as u32;
    let mut pixmap = Pixmap::new(w, h)?;
    let local: Vec<(f32, f32)> = scaled.iter().map(|&(x, y)| (x - bx, y - by)).collect();
    paint(
        &mut pixmap,
        &local,
        width * dpr,
        color,
        BlendMode::SourceOver,
    );
    Some(item(&pixmap, bx, by, dpr))
}

// Kurva kuadratik lewat titik tengah: mulus dan tidak menyimpang jauh dari titik asli.
fn curve(builder: &mut PathBuilder, points: &[(f32, f32)]) {
    let Some(&(x0, y0)) = points.first() else {
        return;
    };
    builder.move_to(x0, y0);
    if points.len() == 1 {
        builder.line_to(x0 + 0.01, y0);
        return;
    }
    for pair in points[1..].windows(2) {
        let ((cx, cy), (nx, ny)) = (pair[0], pair[1]);
        builder.quad_to(cx, cy, (cx + nx) / 2.0, (cy + ny) / 2.0);
    }
    if let Some(&(x, y)) = points.last() {
        builder.line_to(x, y);
    }
}
