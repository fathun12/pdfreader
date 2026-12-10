use std::path::Path;

use lopdf::{Dictionary, Document, Object, Stream};

// MediaBox sengaja hanya di simpul Pages: harus disalin ke tiap halaman hasil.
pub(crate) fn sample(path: &Path, pages: usize) {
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
