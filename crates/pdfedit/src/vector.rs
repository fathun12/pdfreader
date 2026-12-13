use lopdf::content::Content;
use lopdf::{Document, ObjectId};

use crate::diff::{fresh_state, Edit};
use crate::error::{pdf, Error};
use crate::image::{invert, ImageOp};
use crate::matrix::{apply, mul, Matrix, IDENTITY};
use crate::model::{Id, ObjectKind, PageObject, RectPt, SourceOp};
use crate::obj::number;
use crate::patch::Target;

const SAMPLES: usize = 12;
const MIN_SIZE: f32 = 0.3;
const MAX_PATHS: usize = 2000;

fn cubic(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2], out: &mut Vec<[f32; 2]>) {
    for step in 1..=SAMPLES {
        let t = step as f32 / SAMPLES as f32;
        let u = 1.0 - t;
        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        out.push([0, 1].map(|k| w[0] * a[k] + w[1] * b[k] + w[2] * c[k] + w[3] * d[k]));
    }
}

#[derive(Default)]
struct Pen {
    points: Vec<[f32; 2]>,
    cur: [f32; 2],
    home: [f32; 2],
    start: Option<usize>,
    ctm: Matrix,
    clipped: bool,
}

impl Pen {
    fn add(&mut self, op: &str, n: &[f32], index: usize, ctm: Matrix) {
        if self.start.is_none() {
            self.start = Some(index);
            self.ctm = ctm;
            self.points.clear();
            self.clipped = false;
        }
        let pt = |k: usize| -> Option<[f32; 2]> { Some(apply(ctm, *n.get(k)?, *n.get(k + 1)?)) };
        match op {
            "m" => {
                if let Some(p) = pt(0) {
                    self.points.push(p);
                    (self.cur, self.home) = (p, p);
                }
            }
            "l" => {
                if let Some(p) = pt(0) {
                    self.points.push(p);
                    self.cur = p;
                }
            }
            "c" => {
                if let (Some(a), Some(b), Some(c)) = (pt(0), pt(2), pt(4)) {
                    cubic(self.cur, a, b, c, &mut self.points);
                    self.cur = c;
                }
            }
            "v" => {
                if let (Some(b), Some(c)) = (pt(0), pt(2)) {
                    cubic(self.cur, self.cur, b, c, &mut self.points);
                    self.cur = c;
                }
            }
            "y" => {
                if let (Some(a), Some(c)) = (pt(0), pt(2)) {
                    cubic(self.cur, a, c, c, &mut self.points);
                    self.cur = c;
                }
            }
            "re" => {
                if let [x, y, w, h] = n[..] {
                    let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
                        .map(|[a, b]| apply(ctm, a, b));
                    self.points.extend(corners);
                    (self.cur, self.home) = (corners[0], corners[0]);
                }
            }
            _ => self.cur = self.home,
        }
    }

    fn finish(&mut self, op: &str, width: f32) -> Option<(usize, RectPt, Matrix)> {
        let first = self.start.take()?;
        let points = std::mem::take(&mut self.points);
        let clipped = std::mem::take(&mut self.clipped);
        if op == "n" || clipped || points.is_empty() {
            return None;
        }
        let stroke = matches!(op, "S" | "s" | "B" | "B*" | "b" | "b*");
        let m = self.ctm;
        let grow = if stroke {
            width * (m[0] * m[3] - m[1] * m[2]).abs().sqrt() / 2.0
        } else {
            0.0
        };
        let (mut left, mut low, mut right, mut high) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for [x, y] in &points {
            left = left.min(*x);
            right = right.max(*x);
            low = low.min(*y);
            high = high.max(*y);
        }
        let bounds = RectPt {
            x: left - grow,
            y: low - grow,
            w: right - left + 2.0 * grow,
            h: high - low + 2.0 * grow,
        };
        (bounds.w >= MIN_SIZE && bounds.h >= MIN_SIZE).then_some((first, bounds, m))
    }
}

/// Path halaman menjadi objek: sumbernya dua operator, awal dan akhir (paint) path.
pub(crate) fn append(
    doc: &Document,
    page: ObjectId,
    objects: &mut Vec<PageObject>,
) -> Result<(), Error> {
    let content = Content::decode(&doc.get_page_content(page)).map_err(pdf)?;
    let mut next = objects.iter().map(|o| o.id.0).max().unwrap_or(0);
    let (mut ctm, mut width) = (IDENTITY, 1.0_f32);
    let mut saved: Vec<(Matrix, f32)> = Vec::new();
    let mut pen = Pen::default();
    let mut found = 0;
    for (index, op) in content.operations.iter().enumerate() {
        let n: Vec<f32> = op.operands.iter().filter_map(number).collect();
        let name = op.operator.as_str();
        match name {
            "q" => saved.push((ctm, width)),
            "Q" => (ctm, width) = saved.pop().unwrap_or((ctm, width)),
            "cm" => {
                if let Ok(m) = Matrix::try_from(n.as_slice()) {
                    ctm = mul(m, ctm);
                }
            }
            "w" => width = n.first().copied().unwrap_or(width),
            "m" | "l" | "c" | "v" | "y" | "re" | "h" => pen.add(name, &n, index, ctm),
            "W" | "W*" => pen.clipped = true,
            "S" | "s" | "B" | "B*" | "b" | "b*" | "f" | "F" | "f*" | "n" => {
                let done = pen.finish(name, width);
                if let Some((first, bounds, matrix)) = done.filter(|_| found < MAX_PATHS) {
                    found += 1;
                    next += 1;
                    let at = |i: usize| SourceOp {
                        form: None,
                        index: i,
                        state: fresh_state(),
                        key: None,
                    };
                    objects.push(PageObject {
                        id: Id(next),
                        bounds,
                        rotation_deg: 0.0,
                        matrix,
                        source: vec![at(first), at(index)],
                        kind: ObjectKind::Path,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn edit(
    page: ObjectId,
    old: &PageObject,
    new: Option<&PageObject>,
) -> Result<Edit, Error> {
    let op = match new {
        None => ImageOp::Clear,
        Some(new) => {
            if new.rotation_deg != old.rotation_deg {
                return Err(Error::Unsupported(
                    "putar objek vektor belum bisa ditulis".into(),
                ));
            }
            let (a, b) = (old.bounds, new.bounds);
            let (sx, sy) = (b.w / a.w, b.h / a.h);
            let t = [sx, 0.0, 0.0, sy, b.x - a.x * sx, b.y - a.y * sy];
            let back = invert(old.matrix)
                .ok_or_else(|| Error::Unsupported("matriks path tidak bisa dibalik".into()))?;
            ImageOp::Place(mul(mul(old.matrix, t), back))
        }
    };
    Ok(Edit {
        id: old.id,
        target: Target::Page(page),
        sources: old.source.clone(),
        new: None,
        tweak: None,
        image: Some(op),
    })
}
