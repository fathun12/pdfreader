use crate::model::{Annotation, Art, Kind, Placement, Quad};
use crate::page::Frame;

pub struct Appearance {
    pub rect: [f32; 4],
    pub content: String,
    /// Sorotan dan garis bawah memakai Multiply, seperti di layar.
    pub multiply: bool,
}

// Radius sorotan relatif terhadap sisi pendek kotak (tinggi baris).
const RADIUS: f32 = 0.35;
const KAPPA: f32 = 0.552_284_8;
// Tebal garis bawah relatif terhadap tinggi baris, minimal 1 pt.
const UNDERLINE: f32 = 0.08;

pub fn build(a: &Annotation, frame: &Frame) -> Option<Appearance> {
    let rgb = a.color.map(|c| f32::from(c) / 255.0);
    match &a.kind {
        Kind::Highlight { quads } => {
            let rects: Vec<[f32; 4]> = quads.iter().map(|q| frame.rect_to_user(q)).collect();
            Some(Appearance {
                rect: union(&rects, 0.0)?,
                content: highlight(&rects, rgb),
                multiply: true,
            })
        }
        Kind::Underline { quads } => underline(quads, frame, rgb),
        Kind::Note { .. } => {
            let rect = frame.rect_to_user(a.kind.bounds().first()?);
            Some(Appearance {
                rect,
                content: note(rect, rgb),
                multiply: false,
            })
        }
        Kind::Ink { strokes, width } => ink(strokes, *width, frame, rgb),
        Kind::Sign { strokes } => sign(strokes, frame, rgb),
        Kind::Art { art, size, at } => art_look(art, *size, at, frame, rgb),
    }
}

fn highlight(rects: &[[f32; 4]], rgb: [f32; 3]) -> String {
    let mut out = format!("/GS gs\n{} rg\n", nums(&rgb));
    for &[l, b, r, t] in rects {
        out += &round_rect(l, b, r - l, t - b, RADIUS * (r - l).min(t - b));
        out += "f\n";
    }
    out
}

fn underline(quads: &[Quad], frame: &Frame, rgb: [f32; 3]) -> Option<Appearance> {
    let mut content = format!("/GS gs\n{} RG\n1 J\n", nums(&rgb));
    let mut rects = Vec::new();
    let mut widest: f32 = 1.0;
    for q in quads {
        let lw = ((q.top - q.bottom) * UNDERLINE).max(1.0);
        let y = q.bottom + lw;
        let x0 = q.left + lw / 2.0;
        let x1 = (q.right - lw / 2.0).max(x0);
        let (a, b) = (frame.to_user([x0, y]), frame.to_user([x1, y]));
        content += &format!("{} w\n{} m\n{} l\nS\n", num(lw), nums(&a), nums(&b));
        rects.push([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[0].max(b[0]),
            a[1].max(b[1]),
        ]);
        widest = widest.max(lw);
    }
    Some(Appearance {
        rect: union(&rects, widest)?,
        content,
        multiply: true,
    })
}

fn note(rect: [f32; 4], rgb: [f32; 3]) -> String {
    let [l, b, r, t] = rect;
    let (w, h) = (r - l, t - b);
    let edge = rgb.map(|c| c * 0.6);
    let mut out = format!("{} rg\n{} RG\n0.75 w\n", nums(&rgb), nums(&edge));
    out += &round_rect(l + 0.5, b + 0.5, w - 1.0, h - 1.0, w * 0.2);
    out += "B\n1 1 1 RG\n1.2 w\n1 J\n";
    for k in 1..=3 {
        let y = b + h * (0.2 + 0.18 * k as f32);
        out += &format!(
            "{} m\n{} l\nS\n",
            nums(&[l + w * 0.25, y]),
            nums(&[r - w * 0.25, y])
        );
    }
    out
}

fn ink(strokes: &[Vec<[f32; 2]>], width: f32, frame: &Frame, rgb: [f32; 3]) -> Option<Appearance> {
    let mut content = format!("{} RG\n{} w\n1 J\n1 j\n", nums(&rgb), num(width));
    let mut rects = Vec::new();
    for stroke in strokes {
        let points: Vec<[f32; 2]> = stroke.iter().map(|&p| frame.to_user(p)).collect();
        content += &ink_path(&points);
        content += "S\n";
        rects.extend(points.iter().map(|&[x, y]| [x, y, x, y]));
    }
    Some(Appearance {
        rect: union(&rects, width / 2.0 + 1.0)?,
        content,
        multiply: false,
    })
}

fn art_look(
    art: &Art,
    size: [f32; 2],
    at: &Placement,
    frame: &Frame,
    rgb: [f32; 3],
) -> Option<Appearance> {
    match art {
        Art::Strokes(strokes) => {
            let k = at.width / size[0].max(1.0);
            let mapped: Vec<Vec<[f32; 3]>> = strokes
                .iter()
                .map(|s| {
                    s.iter()
                        .map(|&[x, y, w]| {
                            let [mx, my] = at.map(size, [x, y]);
                            [mx, my, w * k]
                        })
                        .collect()
                })
                .collect();
            sign(&mapped, frame, rgb)
        }
        Art::Shapes(shapes) => {
            let mut content = format!("{} rg\n", nums(&rgb));
            let mut points = Vec::new();
            for shape in shapes {
                for (i, &p) in shape.iter().enumerate() {
                    let u = frame.to_user(at.map(size, p));
                    let op = if i == 0 { "m" } else { "l" };
                    content += &format!("{} {op}\n", nums(&u));
                    points.push([u[0], u[1], u[0], u[1]]);
                }
                content += "h\n";
            }
            content += "f\n";
            Some(Appearance {
                rect: union(&points, 1.0)?,
                content,
                multiply: false,
            })
        }
        Art::Mask { .. } => {
            let [w, h] = size;
            let unit = |u: f32, v: f32| frame.to_user(at.map(size, [u * w, (1.0 - v) * h]));
            let (o, x, y) = (unit(0.0, 0.0), unit(1.0, 0.0), unit(0.0, 1.0));
            let m = [
                x[0] - o[0],
                x[1] - o[1],
                y[0] - o[0],
                y[1] - o[1],
                o[0],
                o[1],
            ];
            let corners = [
                unit(0.0, 0.0),
                unit(1.0, 0.0),
                unit(0.0, 1.0),
                unit(1.0, 1.0),
            ]
            .map(|c| [c[0], c[1], c[0], c[1]]);
            Some(Appearance {
                rect: union(&corners, 1.0)?,
                content: format!("q {} cm /Im0 Do Q\n", nums(&m)),
                multiply: false,
            })
        }
    }
}

// Tiap ruas digores sendiri dengan rata-rata tebal ujungnya, ujung bulat.
fn sign(strokes: &[Vec<[f32; 3]>], frame: &Frame, rgb: [f32; 3]) -> Option<Appearance> {
    let mut content = format!("{} RG\n1 J\n1 j\n", nums(&rgb));
    let mut rects = Vec::new();
    let mut widest: f32 = 0.0;
    for stroke in strokes {
        let points: Vec<([f32; 2], f32)> = stroke
            .iter()
            .map(|&[x, y, w]| (frame.to_user([x, y]), w))
            .collect();
        match points.as_slice() {
            [(p, w)] => {
                content += &format!(
                    "{} w\n{} m\n{} l\nS\n",
                    num(*w),
                    nums(p),
                    nums(&[p[0] + 0.01, p[1]])
                );
            }
            _ => {
                for pair in points.windows(2) {
                    let ((a, wa), (b, wb)) = (pair[0], pair[1]);
                    content += &format!(
                        "{} w\n{} m\n{} l\nS\n",
                        num((wa + wb) / 2.0),
                        nums(&a),
                        nums(&b)
                    );
                }
            }
        }
        for &(p, w) in &points {
            rects.push([p[0], p[1], p[0], p[1]]);
            widest = widest.max(w);
        }
    }
    Some(Appearance {
        rect: union(&rects, widest / 2.0 + 1.0)?,
        content,
        multiply: false,
    })
}

// Kurva kuadratik lewat titik tengah, sama dengan pratinjau di layar.
fn ink_path(points: &[[f32; 2]]) -> String {
    let Some(&first) = points.first() else {
        return String::new();
    };
    let mut out = format!("{} m\n", nums(&first));
    if points.len() == 1 {
        out += &format!("{} l\n", nums(&[first[0] + 0.01, first[1]]));
        return out;
    }
    let mut current = first;
    for w in points.windows(3) {
        let end = [(w[1][0] + w[2][0]) / 2.0, (w[1][1] + w[2][1]) / 2.0];
        out += &curve(current, w[1], end);
        current = end;
    }
    if let Some(last) = points.last() {
        out += &format!("{} l\n", nums(last));
    }
    out
}

fn curve(from: [f32; 2], ctrl: [f32; 2], to: [f32; 2]) -> String {
    let lift = |a: [f32; 2]| {
        [
            a[0] + 2.0 / 3.0 * (ctrl[0] - a[0]),
            a[1] + 2.0 / 3.0 * (ctrl[1] - a[1]),
        ]
    };
    format!(
        "{} {} {} c\n",
        nums(&lift(from)),
        nums(&lift(to)),
        nums(&to)
    )
}

fn round_rect(x: f32, y: f32, w: f32, h: f32, radius: f32) -> String {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let c = r * KAPPA;
    let (x1, y1) = (x + w, y + h);
    let p = |v: [f32; 6]| nums(&v);
    format!(
        "{} m\n{} l\n{} c\n{} l\n{} c\n{} l\n{} c\n{} l\n{} c\nh\n",
        nums(&[x + r, y]),
        nums(&[x1 - r, y]),
        p([x1 - r + c, y, x1, y + r - c, x1, y + r]),
        nums(&[x1, y1 - r]),
        p([x1, y1 - r + c, x1 - r + c, y1, x1 - r, y1]),
        nums(&[x + r, y1]),
        p([x + r - c, y1, x, y1 - r + c, x, y1 - r]),
        nums(&[x, y + r]),
        p([x, y + r - c, x + r - c, y, x + r, y]),
    )
}

fn union(rects: &[[f32; 4]], pad: f32) -> Option<[f32; 4]> {
    let first = *rects.first()?;
    let [l, b, r, t] = rects.iter().fold(first, |u, q| {
        [
            u[0].min(q[0]),
            u[1].min(q[1]),
            u[2].max(q[2]),
            u[3].max(q[3]),
        ]
    });
    Some([l - pad, b - pad, r + pad, t + pad])
}

fn num(v: f32) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn nums(v: &[f32]) -> String {
    v.iter().map(|&x| num(x)).collect::<Vec<_>>().join(" ")
}
