use tiny_skia::{LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Satu goresan tanda tangan: titik [x, y, tebal]. Tiap ruas memakai rata-rata tebal kedua ujungnya,
/// ujung bulat, sehingga sambungannya tidak terlihat. `scale` = piksel per satuan titik.
pub fn paint(pixmap: &mut Pixmap, points: &[[f32; 3]], scale: f32, [r, g, b, a]: [u8; 4]) {
    let mut color = Paint::default();
    color.set_color_rgba8(r, g, b, a);
    color.anti_alias = true;
    match points {
        [] => {}
        [only] => line(
            pixmap,
            &color,
            [only[0], only[1]],
            [only[0] + 0.01, only[1]],
            only[2] * scale,
        ),
        _ => {
            for pair in points.windows(2) {
                let width = (pair[0][2] + pair[1][2]) / 2.0 * scale;
                let from = [pair[0][0] * scale, pair[0][1] * scale];
                let to = [pair[1][0] * scale, pair[1][1] * scale];
                line(pixmap, &color, from, to, width);
            }
        }
    }
}

fn line(pixmap: &mut Pixmap, color: &Paint, from: [f32; 2], to: [f32; 2], width: f32) {
    let mut builder = PathBuilder::new();
    builder.move_to(from[0], from[1]);
    builder.line_to(to[0], to[1]);
    let Some(path) = builder.finish() else { return };
    let stroke = Stroke {
        width: width.max(0.3),
        line_cap: LineCap::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, color, &stroke, Transform::identity(), None);
}
