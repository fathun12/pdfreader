use lopdf::{Dictionary, Document, Object, ObjectId};

pub(crate) fn resolve<'a>(doc: &'a Document, object: &'a Object) -> Option<&'a Object> {
    doc.dereference(object).ok().map(|(_, o)| o)
}

pub(crate) fn key<'a>(doc: &'a Document, dict: &'a Dictionary, name: &[u8]) -> Option<&'a Object> {
    resolve(doc, dict.get(name).ok()?)
}

pub(crate) fn dict_at<'a>(
    doc: &'a Document,
    dict: &'a Dictionary,
    name: &[u8],
) -> Option<&'a Dictionary> {
    key(doc, dict, name)?.as_dict().ok()
}

pub(crate) fn number(object: &Object) -> Option<f32> {
    object.as_float().ok()
}

pub(crate) fn number_at(doc: &Document, dict: &Dictionary, name: &[u8]) -> Option<f32> {
    key(doc, dict, name).and_then(number)
}

/// Nilai milik halaman atau yang diwarisi dari pohon halaman.
pub(crate) fn inherited<'a>(
    doc: &'a Document,
    mut id: ObjectId,
    name: &[u8],
) -> Option<&'a Object> {
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(name) {
            return resolve(doc, value);
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}
