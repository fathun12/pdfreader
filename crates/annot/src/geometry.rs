use crate::model::Quad;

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
