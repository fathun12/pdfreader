use annot::Art;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

use super::sign;

/// Menggambar isi tanda tangan. `m` = [a b c d e f]: ruang seni ke piksel `pixmap`.
pub fn paint(pixmap: &mut Pixmap, art: &Art, m: [f32; 6], [r, g, b, a]: [u8; 4]) {
    let [ma, mb, mc, md, me, mf] = m;
    let at = |x: f32, y: f32| [ma * x + mc * y + me, mb * x + md * y + mf];
    match art {
        Art::Strokes(strokes) => {
            let k = (ma * md - mb * mc).abs().sqrt();
            for stroke in strokes {
                let points: Vec<[f32; 3]> = stroke
                    .iter()
                    .map(|&[x, y, w]| {
                        let [px, py] = at(x, y);
                        [px, py, w * k]
                    })
                    .collect();
                sign::paint(pixmap, &points, 1.0, [r, g, b, a]);
            }
        }
        Art::Shapes(shapes) => {
            let mut builder = PathBuilder::new();
            for shape in shapes {
                let mut points = shape.iter().map(|&[x, y]| at(x, y));
                let Some([x, y]) = points.next() else {
                    continue;
                };
                builder.move_to(x, y);
                for [x, y] in points {
                    builder.line_to(x, y);
                }
                builder.close();
            }
            let Some(path) = builder.finish() else { return };
            let mut color = Paint::default();
            color.set_color_rgba8(r, g, b, a);
            color.anti_alias = true;
            pixmap.fill_path(
                &path,
                &color,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        Art::Mask { w, h, .. } => {
            let Some(alpha) = art.alpha() else { return };
            let Some(mut tile) = Pixmap::new(*w, *h) else {
                return;
            };
            let tint = |c: u8, al: u8| (u16::from(c) * u16::from(al) / 255) as u8;
            let (cells, _) = tile.data_mut().as_chunks_mut::<4>();
            for (cell, &al) in cells.iter_mut().zip(&alpha) {
                *cell = [tint(r, al), tint(g, al), tint(b, al), al];
            }
            let paint = PixmapPaint {
                opacity: f32::from(a) / 255.0,
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            let transform = Transform::from_row(ma, mb, mc, md, me, mf);
            pixmap.draw_pixmap(0, 0, tile.as_ref(), &paint, transform, None);
        }
    }
}

/// Pratinjau seukuran paling besar yang muat di `max` piksel.
pub fn preview(art: &Art, size: [f32; 2], [r, g, b]: [u8; 3], max: [f32; 2]) -> Option<Image> {
    let fit = (max[0] / size[0].max(1.0)).min(max[1] / size[1].max(1.0));
    let w = (size[0] * fit).ceil().max(1.0) as u32;
    let h = (size[1] * fit).ceil().max(1.0) as u32;
    let mut pixmap = Pixmap::new(w, h)?;
    paint(
        &mut pixmap,
        art,
        [fit, 0.0, 0.0, fit, 0.0, 0.0],
        [r, g, b, 255],
    );
    Some(Image::from_rgba8_premultiplied(SharedPixelBuffer::<
        Rgba8Pixel,
    >::clone_from_slice(
        pixmap.data(), w, h
    )))
}
