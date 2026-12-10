use std::path::Path;

use lopdf::{Document, LoadOptions, Object, ObjectId};

use crate::error::Error;

/// Jumlah halaman. Isi stream dibuang saat memuat supaya RAM tidak penuh oleh gambar.
pub fn page_count(path: &Path) -> Result<usize, Error> {
    let doc = Document::load_with_options(path, LoadOptions::with_filter(strip))?;
    if doc.is_encrypted() {
        return Err(Error::Encrypted);
    }
    match doc.get_pages().len() {
        0 => Err(Error::Empty),
        count => Ok(count),
    }
}

fn strip(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    if let Object::Stream(stream) = object {
        let kind = stream
            .dict
            .get(b"Type")
            .and_then(Object::as_name)
            .unwrap_or_default();
        if kind != b"ObjStm" && kind != b"XRef" {
            stream.content = Vec::new();
        }
    }
    Some((id, std::mem::replace(object, Object::Null)))
}
