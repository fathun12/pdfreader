use lopdf::{Document, Object, ObjectId};

/// Kotak halaman dan putarannya; logikanya sama dengan annot::page::Frame
/// (pdfops tidak bergantung ke annot). Ruang tampil: sudah diputar, asal kiri-bawah.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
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

    /// Tinggi halaman seperti tampil, setelah diputar.
    pub fn view_height(self) -> f32 {
        if self.rotate % 180 == 90 {
            self.width
        } else {
            self.height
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

    /// Arah sumbu x dan y ruang tampil di ruang PDF.
    pub fn axes(self) -> ([f32; 2], [f32; 2]) {
        match self.rotate {
            90 => ([0.0, 1.0], [-1.0, 0.0]),
            180 => ([-1.0, 0.0], [0.0, -1.0]),
            270 => ([0.0, -1.0], [1.0, 0.0]),
            _ => ([1.0, 0.0], [0.0, 1.0]),
        }
    }
}

fn number(doc: &Document, object: &Object) -> Option<f32> {
    doc.dereference(object).ok()?.1.as_float().ok()
}

fn rect(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    let array = inherited(doc, page, key)?.as_array().ok()?;
    let mut n = array.iter().map(|o| number(doc, o));
    Some([n.next()??, n.next()??, n.next()??, n.next()??])
}

pub(crate) fn inherited<'a>(doc: &'a Document, mut id: ObjectId, key: &[u8]) -> Option<&'a Object> {
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key) {
            return doc.dereference(value).ok().map(|(_, o)| o);
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}
