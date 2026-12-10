use engine::PageBitmap;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{
    BlendMode, FillRule, IntSize, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::app::OverlayItem;

pub mod ink;

const HIGHLIGHT_ROUND: f32 = 0.4;
// Tebal garis bawah: pecahan tinggi baris, minimal dalam point.
const UNDERLINE_RATIO: f32 = 0.08;
const UNDERLINE_MIN: f32 = 1.0;

#[derive(Clone, Copy)]
pub struct Style {
    rgba: [u8; 4],
    /// Radius sudut sebagai pecahan tinggi kotak.
    round: f32,
    /// Tebal garis tepi dalam piksel logis; 0 berarti diisi penuh.
    stroke: f32,
}

pub const SELECTION: Style = Style {
    rgba: [47, 109, 246, 80],
    round: 0.25,
    stroke: 0.0,
};

pub const PICKED: Style = Style {
    rgba: [47, 109, 246, 220],
    round: 0.25,
    stroke: 1.5,
};

/// Tanda yang ditempel ke bitmap halaman. Kotak dalam point, asal kiri-atas.
pub enum Mark {
    Fill(Vec<[f32; 4]>),
    Line(Vec<[f32; 4]>),
    Note(Vec<[f32; 4]>),
    /// Ikon komentar bulat kecil. Kotak dalam point, asal kiri-atas.
    Badge(Vec<[f32; 4]>),
    /// Goresan pena: titik dalam point (asal kiri-atas), tebal dalam point.
    Ink {
        strokes: Vec<Vec<[f32; 2]>>,
        width: f32,
        marker: bool,
    },
}

/// Menggambar semua kotak (koordinat konten logis) jadi satu gambar transparan
/// seukuran area yang mencakup kotak-kotak itu, tepat di piksel fisik.
pub fn render(rects: &[[f32; 4]], dpr: f32, style: Style) -> Option<OverlayItem> {
    let (x0, y0, x1, y1) = extent(rects)?;
    let margin = (style.stroke * dpr).ceil();
    let (bx, by) = ((x0 * dpr).floor() - margin, (y0 * dpr).floor() - margin);
    let w = ((x1 * dpr).ceil() + margin - bx).max(1.0) as u32;
    let h = ((y1 * dpr).ceil() + margin - by).max(1.0) as u32;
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
    if style.stroke > 0.0 {
        let stroke = Stroke {
            width: style.stroke * dpr,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    } else {
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    Some(item(&pixmap, bx, by, dpr))
}

/// Pixmap yang berpangkal di (bx, by) piksel fisik jadi gambar overlay.
pub fn item(pixmap: &Pixmap, bx: f32, by: f32, dpr: f32) -> OverlayItem {
    let (w, h) = (pixmap.width(), pixmap.height());
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pixmap.data(), w, h);
    OverlayItem {
        x: bx / dpr,
        y: by / dpr,
        w: w as f32 / dpr,
        h: h as f32 / dpr,
        source: Image::from_rgba8_premultiplied(buffer),
    }
}

/// Menempel tanda ke salinan bitmap halaman dengan Multiply: teks tetap pekat.
/// `scale`: piksel per point.
pub fn composite(bitmap: &PageBitmap, marks: &[(Mark, [u8; 4])], scale: f32) -> Option<Pixmap> {
    if marks.is_empty() {
        return None;
    }
    let size = IntSize::from_wh(bitmap.width, bitmap.height)?;
    let mut pixmap = Pixmap::from_vec(bitmap.rgba.clone(), size)?;
    for (mark, [r, g, b, a]) in marks {
        let mut paint = Paint::default();
        paint.set_color_rgba8(*r, *g, *b, *a);
        paint.blend_mode = BlendMode::Multiply;
        paint.anti_alias = true;
        match mark {
            Mark::Fill(rects) => fill_rounded(&mut pixmap, rects, scale, &paint),
            Mark::Line(rects) => underline(&mut pixmap, rects, scale, &paint),
            Mark::Note(rects) => notes(&mut pixmap, rects, scale, [*r, *g, *b]),
            Mark::Badge(rects) => badges(&mut pixmap, rects, scale, [*r, *g, *b]),
            Mark::Ink {
                strokes,
                width,
                marker,
            } => {
                let blend = if *marker {
                    BlendMode::Multiply
                } else {
                    BlendMode::SourceOver
                };
                for stroke in strokes {
                    let points: Vec<(f32, f32)> = stroke
                        .iter()
                        .map(|p| (p[0] * scale, p[1] * scale))
                        .collect();
                    ink::paint(&mut pixmap, &points, width * scale, [*r, *g, *b, *a], blend);
                }
            }
        }
    }
    Some(pixmap)
}

fn fill_rounded(pixmap: &mut Pixmap, rects: &[[f32; 4]], scale: f32, paint: &Paint) {
    let mut builder = PathBuilder::new();
    for &[x, y, w, h] in rects {
        let rect = [x * scale, y * scale, w * scale, h * scale];
        rounded(&mut builder, rect, rect[3] * HIGHLIGHT_ROUND);
    }
    if let Some(path) = builder.finish() {
        pixmap.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
    }
}

// Satu path per baris supaya Multiply tidak menumpuk di titik temu.
fn underline(pixmap: &mut Pixmap, rects: &[[f32; 4]], scale: f32, paint: &Paint) {
    for &[x, y, w, h] in rects {
        let width = (h * UNDERLINE_RATIO).max(UNDERLINE_MIN) * scale;
        let base = (y + h) * scale - width / 2.0;
        let mut builder = PathBuilder::new();
        builder.move_to(x * scale + width / 2.0, base);
        builder.line_to((x + w) * scale - width / 2.0, base);
        let Some(path) = builder.finish() else {
            continue;
        };
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, paint, &stroke, Transform::identity(), None);
    }
}

// Ikon catatan digambar biasa (bukan Multiply) supaya tetap pekat di atas teks.
fn notes(pixmap: &mut Pixmap, rects: &[[f32; 4]], scale: f32, [r, g, b]: [u8; 3]) {
    const DARK: f32 = 0.55;
    let dark = |c: u8| (f32::from(c) * DARK) as u8;
    let mut fill = Paint::default();
    fill.set_color_rgba8(r, g, b, 255);
    fill.anti_alias = true;
    let mut ink = Paint::default();
    ink.set_color_rgba8(dark(r), dark(g), dark(b), 255);
    ink.anti_alias = true;
    for &[x, y, w, h] in rects {
        let rect = [x * scale, y * scale, w * scale, h * scale];
        let mut builder = PathBuilder::new();
        rounded(&mut builder, rect, rect[3] * 0.2);
        let Some(body) = builder.finish() else {
            continue;
        };
        pixmap.fill_path(&body, &fill, FillRule::Winding, Transform::identity(), None);
        let edge = Stroke {
            width: scale.max(1.0),
            ..Stroke::default()
        };
        pixmap.stroke_path(&body, &ink, &edge, Transform::identity(), None);
        let mut lines = PathBuilder::new();
        for frac in [0.35, 0.5, 0.65] {
            let ly = rect[1] + rect[3] * frac;
            lines.move_to(rect[0] + rect[2] * 0.25, ly);
            lines.line_to(rect[0] + rect[2] * 0.75, ly);
        }
        let Some(lines) = lines.finish() else {
            continue;
        };
        let pen = Stroke {
            width: (1.5 * scale).max(1.0),
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&lines, &ink, &pen, Transform::identity(), None);
    }
}

// Ikon komentar: bulat warna aksen, cincin putih, tiga titik putih. Digambar biasa agar pekat.
fn badges(pixmap: &mut Pixmap, rects: &[[f32; 4]], scale: f32, [r, g, b]: [u8; 3]) {
    let mut white = Paint::default();
    white.set_color_rgba8(255, 255, 255, 255);
    white.anti_alias = true;
    let mut body = Paint::default();
    body.set_color_rgba8(r, g, b, 255);
    body.anti_alias = true;
    for &[x, y, w, h] in rects {
        let (cx, cy) = ((x + w / 2.0) * scale, (y + h / 2.0) * scale);
        let radius = w.min(h) / 2.0 * scale;
        if let Some(ring) = PathBuilder::from_circle(cx, cy, radius) {
            pixmap.fill_path(&ring, &white, FillRule::Winding, Transform::identity(), None);
        }
        if let Some(disc) = PathBuilder::from_circle(cx, cy, radius * 0.82) {
            pixmap.fill_path(&disc, &body, FillRule::Winding, Transform::identity(), None);
        }
        let mut dots = PathBuilder::new();
        for step in [-1.0_f32, 0.0, 1.0] {
            dots.push_circle(cx + step * radius * 0.42, cy, radius * 0.13);
        }
        if let Some(dots) = dots.finish() {
            pixmap.fill_path(&dots, &white, FillRule::Winding, Transform::identity(), None);
        }
    }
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
