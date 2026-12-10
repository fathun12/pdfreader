use crate::model::{Kind, Quad};

impl Quad {
    /// Titik ruang PDF berada di dalam kotak yang diperbesar `pad` point.
    pub fn contains(&self, x: f32, y: f32, pad: f32) -> bool {
        x >= self.left - pad
            && x <= self.right + pad
            && y >= self.bottom - pad
            && y <= self.top + pad
    }
}

impl Kind {
    /// Titik ruang PDF mengenai anotasi. Goresan diukur dari jarak ke garisnya,
    /// bukan dari kotak pembungkus.
    pub fn hit(&self, x: f32, y: f32, pad: f32) -> bool {
        match self {
            Self::Ink { strokes, width } => {
                let radius = width / 2.0 + pad;
                strokes.iter().any(|s| near(s, [x, y], radius))
            }
            _ => self.bounds().iter().any(|q| q.contains(x, y, pad)),
        }
    }
}

fn near(points: &[[f32; 2]], p: [f32; 2], radius: f32) -> bool {
    if let [only] = points {
        return segment_distance(p, *only, *only) <= radius;
    }
    points
        .windows(2)
        .any(|w| segment_distance(p, w[0], w[1]) <= radius)
}

fn segment_distance([px, py]: [f32; 2], [ax, ay]: [f32; 2], [bx, by]: [f32; 2]) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

/// Kotak [x, y, lebar, tinggi] (asal kiri-atas halaman tampil) ke ruang PDF.
pub fn from_view([x, y, w, h]: [f32; 4], page_height: f32) -> Quad {
    Quad {
        left: x,
        bottom: page_height - y - h,
        right: x + w,
        top: page_height - y,
    }
}

/// Kebalikan `from_view`.
pub fn to_view(quad: &Quad, page_height: f32) -> [f32; 4] {
    [
        quad.left,
        page_height - quad.top,
        quad.right - quad.left,
        quad.top - quad.bottom,
    ]
}
