use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::error::Error;
use crate::pages::{prepare, write};

/// Halaman yang diambil dari satu file sumber, dalam urutan hasil. Indeks dari 0.
#[derive(Clone, Debug)]
pub struct Part {
    pub path: PathBuf,
    pub pages: Vec<usize>,
}

/// Menggabungkan halaman terpilih dari beberapa file ke `dest` (boleh sama dengan salah satu
/// sumber). Bookmark dan isian form sumber tidak ikut. Hasil dibaca ulang sebelum
/// menggantikan `dest`.
pub fn merge(parts: &[Part], dest: &Path) -> Result<(), Error> {
    let mut out = Document::with_version("1.5");
    let mut next = 1;
    let mut chosen: Vec<ObjectId> = Vec::new();
    for part in parts.iter().filter(|p| !p.pages.is_empty()) {
        let mut doc = Document::load(&part.path)?;
        if doc.is_encrypted() {
            return Err(Error::Encrypted);
        }
        doc.renumber_objects_with(next);
        next = doc.max_id + 1;
        let sources: Vec<ObjectId> = doc.get_pages().values().copied().collect();
        let picked = pick(&sources, &part.pages)?;
        // Halaman yang tidak dipilih dibuang dulu supaya isinya ikut terpangkas.
        for id in sources.iter().filter(|id| !picked.contains(id)) {
            doc.objects.remove(id);
        }
        chosen.extend(picked);
        out.objects.extend(doc.objects);
    }
    if chosen.is_empty() {
        return Err(Error::Empty);
    }
    let root: ObjectId = (next, 0);
    let catalog: ObjectId = (next + 1, 0);
    for &id in &chosen {
        prepare(&mut out, id, root, 0)?;
    }
    let kids: Vec<Object> = chosen.iter().copied().map(Object::Reference).collect();
    let mut pages = Dictionary::new();
    pages.set("Type", "Pages");
    pages.set("Count", Object::Integer(kids.len() as i64));
    pages.set("Kids", kids);
    let mut head = Dictionary::new();
    head.set("Type", "Catalog");
    head.set("Pages", root);
    out.objects.insert(root, Object::Dictionary(pages));
    out.objects.insert(catalog, Object::Dictionary(head));
    out.trailer.set("Root", catalog);
    out.max_id = catalog.0;
    out.prune_objects();
    write(&mut out, dest, chosen.len())
}

fn pick(sources: &[ObjectId], wanted: &[usize]) -> Result<Vec<ObjectId>, Error> {
    let mut seen = BTreeSet::new();
    wanted
        .iter()
        .map(|&index| {
            let id = *sources.get(index).ok_or(Error::Missing(index + 1))?;
            if seen.insert(index) {
                Ok(id)
            } else {
                Err(Error::Duplicate(index + 1))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lopdf::Stream;

    use super::*;

    // MediaBox sengaja hanya di simpul Pages: harus disalin ke tiap halaman hasil.
    fn sample(path: &Path, pages: usize) {
        let mut doc = Document::with_version("1.5");
        let root = doc.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..pages {
            let content = doc.add_object(Stream::new(Dictionary::new(), Vec::new()));
            let mut page = Dictionary::new();
            page.set("Type", "Page");
            page.set("Parent", root);
            page.set("Contents", content);
            kids.push(Object::Reference(doc.add_object(page)));
        }
        let size = vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(100),
            Object::Integer(100),
        ];
        let mut tree = Dictionary::new();
        tree.set("Type", "Pages");
        tree.set("Count", Object::Integer(pages as i64));
        tree.set("Kids", kids);
        tree.set("MediaBox", size);
        doc.objects.insert(root, Object::Dictionary(tree));
        let mut head = Dictionary::new();
        head.set("Type", "Catalog");
        head.set("Pages", root);
        let catalog = doc.add_object(head);
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    #[test]
    fn merges_selected_pages_in_order() {
        let dir = std::env::temp_dir().join("pdfreader-merge-test");
        fs::create_dir_all(&dir).unwrap();
        let (a, b, out) = (dir.join("a.pdf"), dir.join("b.pdf"), dir.join("out.pdf"));
        sample(&a, 3);
        sample(&b, 2);
        let parts = [
            Part {
                path: a,
                pages: vec![2, 0],
            },
            Part {
                path: b,
                pages: vec![0, 1],
            },
        ];
        merge(&parts, &out).unwrap();
        let doc = Document::load(&out).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 4);
        for id in pages.values() {
            assert!(doc.get_dictionary(*id).unwrap().has(b"MediaBox"));
        }
        let duplicate = [Part {
            path: dir.join("a.pdf"),
            pages: vec![1, 1],
        }];
        assert!(merge(&duplicate, &out).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
