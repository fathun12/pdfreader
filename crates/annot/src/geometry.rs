use crate::model::Quad;

impl Quad {
    /// Titik ruang PDF berada di dalam kotak yang diperbesar `pad` point.
    pub fn contains(&self, x: f32, y: f32, pad: f32) -> bool {
        x >= self.left - pad
            && x <= self.right + pad
            && y >= self.bottom - pad
            && y <= self.top + pad
    }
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
