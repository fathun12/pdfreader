use lopdf::{Document, Object};

use crate::obj::resolve;

/// PDF bertanda tangan digital: ada kolom Sig di AcroForm yang punya /V.
pub(crate) fn signed(doc: &Document) -> bool {
    let Ok(catalog) = doc.catalog() else {
        return false;
    };
    let fields = catalog
        .get(b"AcroForm")
        .ok()
        .and_then(|o| resolve(doc, o))
        .and_then(|o| o.as_dict().ok())
        .and_then(|form| form.get(b"Fields").ok())
        .and_then(|o| resolve(doc, o))
        .and_then(|o| o.as_array().ok());
    fields.is_some_and(|list| list.iter().any(|f| field_signed(doc, f, 0)))
}

fn field_signed(doc: &Document, field: &Object, depth: u8) -> bool {
    if depth > 12 {
        return false;
    }
    let Some(dict) = resolve(doc, field).and_then(|o| o.as_dict().ok()) else {
        return false;
    };
    let sig = matches!(dict.get(b"FT"), Ok(Object::Name(n)) if n.as_slice() == b"Sig");
    if sig && dict.get(b"V").is_ok() {
        return true;
    }
    let kids = dict
        .get(b"Kids")
        .ok()
        .and_then(|o| resolve(doc, o))
        .and_then(|o| o.as_array().ok());
    kids.is_some_and(|list| list.iter().any(|k| field_signed(doc, k, depth + 1)))
}

#[cfg(test)]
mod tests {
    use lopdf::{Dictionary, Document, Object};

    use super::signed;

    fn form(field: Dictionary) -> Document {
        let mut doc = Document::with_version("1.5");
        let field = doc.add_object(Object::Dictionary(field));
        let mut acro = Dictionary::new();
        acro.set("Fields", Object::Array(vec![Object::Reference(field)]));
        let mut root = Dictionary::new();
        root.set("AcroForm", Object::Dictionary(acro));
        let root = doc.add_object(Object::Dictionary(root));
        doc.trailer.set("Root", Object::Reference(root));
        doc
    }

    fn sig(value: bool) -> Dictionary {
        let mut field = Dictionary::new();
        field.set("FT", Object::Name(b"Sig".to_vec()));
        if value {
            field.set("V", Object::Integer(1));
        }
        field
    }

    #[test]
    fn filled_signature_field_is_detected() {
        assert!(signed(&form(sig(true))));
    }

    #[test]
    fn empty_signature_field_is_not_a_signature() {
        assert!(!signed(&form(sig(false))));
    }

    #[test]
    fn document_without_form_is_not_signed() {
        assert!(!signed(&Document::with_version("1.5")));
    }
}
