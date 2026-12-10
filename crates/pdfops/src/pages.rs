use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::Error;

/// Satu halaman hasil, dalam urutan akhir.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    /// Halaman file sumber (dari 0), diputar `turn` derajat searah jarum jam.
    Source { index: usize, turn: i32 },
    /// Halaman kosong; ukuran dalam point.
    Blank { width: f32, height: f32 },
}

// Atribut yang boleh diwarisi dari simpul /Pages di atas halaman.
const INHERITED: [&str; 3] = ["MediaBox", "CropBox", "Resources"];

/// Menulis `pages` sebagai isi baru `src` ke `dest` (boleh sama). Halaman sumber yang
/// tidak disebut dibuang beserta isinya. Hasil dibaca ulang sebelum menggantikan `dest`.
pub fn rearrange(src: &Path, dest: &Path, pages: &[Page]) -> Result<(), Error> {
    if pages.is_empty() {
        return Err(Error::Empty);
    }
    let mut doc = Document::load(src)?;
    if doc.is_encrypted() {
        return Err(Error::Encrypted);
    }
    let sources: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    let root = pages_root(&doc)?;
    let mut kids = Vec::with_capacity(pages.len());
    let mut kept = BTreeSet::new();
    for page in pages {
        let id = match *page {
            Page::Source { index, turn } => {
                let id = *sources.get(index).ok_or(Error::Missing(index + 1))?;
                if !kept.insert(id) {
                    return Err(Error::Duplicate(index + 1));
                }
                prepare(&mut doc, id, root, turn)?;
                id
            }
            Page::Blank { width, height } => blank(&mut doc, root, width, height)?,
        };
        kids.push(Object::Reference(id));
    }
    // Objek halaman dibuang dulu supaya isinya ikut terpangkas.
    for id in sources.iter().filter(|id| !kept.contains(*id)) {
        doc.objects.remove(id);
    }
    let count = kids.len() as i64;
    let top = doc.get_object_mut(root)?.as_dict_mut()?;
    top.set("Count", Object::Integer(count));
    top.set("Kids", kids);
    doc.prune_objects();
    write(&mut doc, dest, pages.len())
}

fn pages_root(doc: &Document) -> Result<ObjectId, Error> {
    let catalog = doc.trailer.get(b"Root").and_then(Object::as_reference)?;
    Ok(doc
        .get_dictionary(catalog)?
        .get(b"Pages")
        .and_then(Object::as_reference)?)
}

// Halaman dipindah ke simpul akar, jadi atribut dari simpul perantara disalin ke halaman.
pub(crate) fn prepare(
    doc: &mut Document,
    id: ObjectId,
    root: ObjectId,
    turn: i32,
) -> Result<(), Error> {
    let mut copies = Vec::new();
    for key in INHERITED {
        if let Some((owner, value)) = lookup(doc, id, key) {
            if owner != id && owner != root {
                copies.push((key, value));
            }
        }
    }
    let current = lookup(doc, id, "Rotate")
        .and_then(|(_, value)| doc.dereference(&value).ok()?.1.as_i64().ok())
        .unwrap_or(0);
    let page = doc.get_object_mut(id)?.as_dict_mut()?;
    for (key, value) in copies {
        page.set(key, value);
    }
    page.set("Parent", root);
    let rotation = (current + i64::from(turn)).rem_euclid(360);
    page.set("Rotate", Object::Integer(rotation));
    Ok(())
}

fn lookup(doc: &Document, mut id: ObjectId, key: &str) -> Option<(ObjectId, Object)> {
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(value) = dict.get(key.as_bytes()) {
            return Some((id, value.clone()));
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

fn blank(doc: &mut Document, root: ObjectId, width: f32, height: f32) -> Result<ObjectId, Error> {
    let content = doc.try_add_object(Stream::new(Dictionary::new(), Vec::new()))?;
    let mut page = Dictionary::new();
    page.set("Type", "Page");
    page.set("Parent", root);
    let size = vec![
        Object::Integer(0),
        Object::Integer(0),
        Object::from(width),
        Object::from(height),
    ];
    page.set("MediaBox", size);
    page.set("Resources", Dictionary::new());
    page.set("Contents", content);
    Ok(doc.try_add_object(page)?)
}

pub(crate) fn write(doc: &mut Document, dest: &Path, expected: usize) -> Result<(), Error> {
    let tmp = dest.with_extension("pdf.tmp");
    let built = save(doc, &tmp).and_then(|()| check(&tmp, expected));
    if let Err(e) = built {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, dest).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(())
}

fn save(doc: &mut Document, path: &Path) -> Result<(), Error> {
    doc.save(path).map_err(Error::from)?;
    Ok(())
}

pub(crate) fn check(path: &Path, expected: usize) -> Result<(), Error> {
    let found = Document::load(path)?.get_pages().len();
    if found == expected {
        Ok(())
    } else {
        Err(Error::Mismatch { found, expected })
    }
}
