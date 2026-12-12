use std::path::PathBuf;

use annot::Art;
use ttf_parser::{Face, OutlineBuilder};

/// Nama tampil dan berkas font Windows; yang tidak terpasang dilewati.
pub const FONTS: [(&str, &str); 6] = [
    ("Times New Roman", "times.ttf"),
    ("Arial", "arial.ttf"),
    ("Georgia", "georgia.ttf"),
    ("Garamond", "GARA.TTF"),
    ("Palatino", "pala.ttf"),
    ("Calibri", "calibri.ttf"),
];

const EM: f32 = 100.0;
const MARGIN: f32 = 6.0;
const STEPS: usize = 8;

fn folder() -> PathBuf {
    std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts")
}

/// Indeks `FONTS` yang berkasnya ada.
pub fn available() -> Vec<usize> {
    let dir = folder();
    (0..FONTS.len())
        .filter(|&i| dir.join(FONTS[i].1).is_file())
        .collect()
}

/// Teks jadi kontur terisi. Mengembalikan isi dan ukuran ruang seninya.
pub fn render(text: &str, font: usize) -> Option<(Art, [f32; 2])> {
    let (_, file) = FONTS.get(font)?;
    let data = std::fs::read(folder().join(file)).ok()?;
    let face = Face::parse(&data, 0).ok()?;
    let k = EM / f32::from(face.units_per_em());
    let mut out = Outline {
        shapes: Vec::new(),
        cur: Vec::new(),
        x: 0.0,
        k,
        top: f32::from(face.ascender()) * k,
    };
    for ch in text.chars() {
        let Some(id) = face.glyph_index(ch) else {
            continue;
        };
        let _ = face.outline_glyph(id, &mut out);
        out.flush();
        out.x += f32::from(face.glyph_hor_advance(id).unwrap_or(0)) * k;
    }
    out.flush();

    let mut points = out.shapes.iter().flatten();
    let first = *points.next()?;
    let (mut lo, mut hi) = (first, first);
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let shapes = out
        .shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|p| [p[0] - lo[0] + MARGIN, p[1] - lo[1] + MARGIN])
                .collect()
        })
        .collect();
    let size = [hi[0] - lo[0] + 2.0 * MARGIN, hi[1] - lo[1] + 2.0 * MARGIN];
    Some((Art::Shapes(shapes), size))
}

struct Outline {
    shapes: Vec<Vec<[f32; 2]>>,
    cur: Vec<[f32; 2]>,
    x: f32,
    k: f32,
    top: f32,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> [f32; 2] {
        [self.x + x * self.k, self.top - y * self.k]
    }

    fn flush(&mut self) {
        if self.cur.len() > 2 {
            self.shapes.push(std::mem::take(&mut self.cur));
        } else {
            self.cur.clear();
        }
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        let p = self.at(x, y);
        self.cur.push(p);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.cur.push(p);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let Some(&p0) = self.cur.last() else { return };
        let (c, p2) = (self.at(x1, y1), self.at(x, y));
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            self.cur.push([
                u * u * p0[0] + 2.0 * u * t * c[0] + t * t * p2[0],
                u * u * p0[1] + 2.0 * u * t * c[1] + t * t * p2[1],
            ]);
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let Some(&p0) = self.cur.last() else { return };
        let (c1, c2, p3) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.cur.push([
                a * p0[0] + b * c1[0] + c * c2[0] + d * p3[0],
                a * p0[1] + b * c1[1] + c * c2[1] + d * p3[1],
            ]);
        }
    }

    fn close(&mut self) {
        self.flush();
    }
}
