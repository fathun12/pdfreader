use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use lopdf::Document;

use crate::error::Error;
use crate::pages;

/// Ukuran file dalam byte, sebelum dan sesudah dipadatkan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub before: u64,
    pub after: u64,
}

/// Memadatkan struktur `src` ke `dest` (harus berbeda): objek yatim dibuang, nomor objek
/// dirapatkan, stream tanpa filter dikompres, objek kecil dikumpulkan dalam object stream.
/// Gambar tidak diubah. Hasil dibaca ulang dan jumlah halamannya dicek.
pub fn compress(src: &Path, dest: &Path) -> Result<Sizes, Error> {
    let before = fs::metadata(src)?.len();
    let mut doc = Document::load(src)?;
    if doc.is_encrypted() {
        return Err(Error::Encrypted);
    }
    let expected = doc.get_pages().len();
    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    let written = save(&mut doc, dest).and_then(|()| pages::check(dest, expected));
    if let Err(e) = written {
        let _ = fs::remove_file(dest);
        return Err(e);
    }
    let after = fs::metadata(dest)?.len();
    Ok(Sizes { before, after })
}

fn save(doc: &mut Document, path: &Path) -> Result<(), Error> {
    let mut out = BufWriter::new(File::create(path)?);
    doc.save_modern(&mut out)?;
    out.flush()?;
    Ok(())
}
