use lopdf::{Document, Object, ObjectId};

use crate::model::Quad;

/// Kotak halaman di ruang PDF dan putarannya. Menghubungkan ruang tampil
/// (sudah dinormalkan rotasi, asal kiri-bawah) dengan ruang PDF asli.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    rotate: u32,
    left: f32,
    bottom: f32,
    width: f32,
    height: f32,
}

impl Frame {
    pub fn of(doc: &Document, page: ObjectId) -> Self {
        let [x0, y0, x1, y1] = rect(doc, page, b"CropBox")
            .or_else(|| rect(doc, page, b"MediaBox"))
            .unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let rotate = inherited(doc, page, b"Rotate")
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360) as u32;
        Self {
            rotate,
            left: x0.min(x1),
            bottom: y0.min(y1),
            width: (x1 - x0).abs(),
            height: (y1 - y0).abs(),
        }
    }

    /// Titik ruang tampil ke ruang PDF.
    pub fn to_user(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (w, h) = (self.width, self.height);
        let [ux, uy] = match self.rotate {
            90 => [w - y, x],
            180 => [w - x, h - y],
            270 => [y, h - x],
            _ => [x, y],
        };
        [self.left + ux, self.bottom + uy]
    }

    /// Titik ruang PDF ke ruang tampil.
    pub fn to_view(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let (w, h) = (self.width, self.height);
        let (ux, uy) = (x - self.left, y - self.bottom);
        match self.rotate {
            90 => [uy, w - ux],
            180 => [w - ux, h - uy],
            270 => [h - uy, ux],
            _ => [ux, uy],
        }
    }

    /// Kotak tampil ke kotak ruang PDF [kiri, bawah, kanan, atas].
    pub fn rect_to_user(&self, q: &Quad) -> [f32; 4] {
        let a = self.to_user([q.left, q.bottom]);
        let b = self.to_user([q.right, q.top]);
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[0].max(b[0]),
            a[1].max(b[1]),
        ]
    }

    /// Kotak ruang PDF [kiri, bawah, kanan, atas] ke kotak tampil.
    pub fn quad_to_view(&self, [l, b, r, t]: [f32; 4]) -> Quad {
        let (p, q) = (self.to_view([l, b]), self.to_view([r, t]));
        Quad {
            left: p[0].min(q[0]),
            bottom: p[1].min(q[1]),
            right: p[0].max(q[0]),
            top: p[1].max(q[1]),
        }
    }
}

pub(crate) fn number(doc: &Document, object: &Object) -> Option<f32> {
    doc.dereference(object).ok()?.1.as_float().ok()
}

pub(crate) fn numbers(doc: &Document, object: &Object) -> Option<Vec<f32>> {
    let array = doc.dereference(object).ok()?.1.as_array().ok()?;
    array.iter().map(|n| number(doc, n)).collect()
}

/// Isi /Annots halaman (array langsung atau lewat referensi).
pub(crate) fn entries(doc: &Document, page: ObjectId) -> Vec<Object> {
    let Ok(dict) = doc.get_dictionary(page) else {
        return Vec::new();
    };
    let Ok(annots) = dict.get(b"Annots") else {
        return Vec::new();
    };
    doc.dereference(annots)
        .ok()
        .and_then(|(_, o)| o.as_array().ok())
        .cloned()
        .unwrap_or_default()
}

fn rect(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    let mut n = numbers(doc, inherited(doc, page, key)?)?.into_iter();
    Some([n.next()?, n.next()?, n.next()?, n.next()?])
}

fn inherited<'a>(doc: &'a Document, mut id: ObjectId, key: &[u8]) -> Option<&'a Object> {
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key) {
            return doc.dereference(value).ok().map(|(_, o)| o);
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}
