//! Mencetak semua anotasi di sebuah PDF dan memeriksa hal yang dibutuhkan pembaca seperti Acrobat.
//! Pakai: cargo run -p annot --example dump -- <berkas.pdf>

use std::error::Error;

use lopdf::{Dictionary, Document, Object};

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("pakai: dump <pdf>")?;
    let bytes = std::fs::read(&path)?;
    println!("berkas: {path} ({} byte)", bytes.len());
    sections(&bytes);

    let doc = Document::load(&path)?;
    if doc.is_encrypted() {
        println!("TERENKRIPSI: isi tidak dibaca");
        return Ok(());
    }
    let mut total = 0;
    let mut problems = 0;
    for (number, page_id) in doc.get_pages() {
        let page = doc.get_dictionary(page_id)?;
        let Ok((_, annots)) = page.get(b"Annots").and_then(|o| doc.dereference(o)) else {
            continue;
        };
        let Ok(list) = annots.as_array() else {
            continue;
        };
        println!("\nhalaman {number}: {} anotasi", list.len());
        for entry in list {
            total += 1;
            describe(&doc, entry, &mut problems);
        }
    }
    println!("\nringkasan: {total} anotasi, {problems} temuan");
    Ok(())
}

// Jenis tiap bagian xref: file yang diubah bertahap punya beberapa startxref.
fn sections(bytes: &[u8]) {
    let key = b"startxref";
    let mut from = 0;
    let mut count = 0;
    while let Some(at) = find(&bytes[from..], key) {
        let start = from + at + key.len();
        let digits: String = bytes[start..]
            .iter()
            .skip_while(|b| b.is_ascii_whitespace())
            .take_while(|b| b.is_ascii_digit())
            .map(|&b| char::from(b))
            .collect();
        count += 1;
        let kind = digits
            .parse::<usize>()
            .ok()
            .and_then(|offset| bytes.get(offset..))
            .map_or("offset di luar berkas", |rest| {
                if rest.starts_with(b"xref") {
                    "tabel"
                } else if rest.first().is_some_and(|b| b.is_ascii_digit()) {
                    "stream"
                } else {
                    "TIDAK DIKENALI"
                }
            });
        println!("startxref #{count}: offset {digits}, jenis {kind}");
        from = start;
    }
    if count == 0 {
        println!("startxref: tidak ditemukan");
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn describe(doc: &Document, entry: &Object, problems: &mut usize) {
    let Ok((id, object)) = doc.dereference(entry) else {
        flag(problems, "entri anotasi tidak bisa dibaca");
        return;
    };
    let Ok(d) = object.as_dict() else {
        flag(problems, "entri anotasi bukan dictionary");
        return;
    };
    let kind = name(d, b"Subtype").unwrap_or_else(|| "?".to_string());
    let at = id.map_or_else(|| "langsung".to_string(), |(n, g)| format!("{n} {g} R"));
    println!("  {kind} ({at})");
    if kind != "Link" {
        println!("    raw {d:?}");
    }

    match numbers(d, b"Rect") {
        Some(r) if r.len() == 4 && r[2] > r[0] && r[3] > r[1] => println!("    Rect {r:?}"),
        other => {
            println!("    Rect {other:?}");
            flag(problems, "Rect hilang atau tidak punya luas");
        }
    }
    println!("    F {:?}", d.get(b"F").and_then(Object::as_i64).ok());
    if let Some(color) = numbers(d, b"C") {
        println!("    C {color:?}");
    }
    if let Some(icon) = name(d, b"Name") {
        println!("    Name {icon}");
    }
    let keys: [&[u8]; 3] = [b"T", b"M", b"CreationDate"];
    for key in keys {
        if let Some((value, _)) = d.get(key).ok().and_then(text) {
            println!("    {} {value:?}", String::from_utf8_lossy(key));
        }
    }
    match d.get(b"Contents").ok().and_then(text) {
        Some((value, bom)) => {
            println!(
                "    Contents {:?} (UTF-16BE dengan BOM: {})",
                shorten(&value),
                yes(bom)
            );
            if !value.is_ascii() && !bom {
                flag(problems, "Contents bukan ASCII tetapi tanpa BOM UTF-16BE");
            }
        }
        None => println!("    Contents -"),
    }
    if matches!(
        kind.as_str(),
        "Highlight" | "Underline" | "StrikeOut" | "Squiggly"
    ) {
        match numbers(d, b"QuadPoints") {
            Some(q) if !q.is_empty() && matches!(q.len() % 8, 0) => {
                println!("    QuadPoints {} kotak", q.len() / 8);
            }
            _ => flag(problems, "QuadPoints hilang atau bukan kelipatan 8"),
        }
    }
    if !matches!(kind.as_str(), "Popup" | "Link") {
        match appearance_size(doc, d) {
            Some(len) => println!("    AP/N: ada ({len} byte)"),
            None => {
                println!("    AP/N: tidak ada");
                flag(problems, "tanpa appearance stream");
            }
        }
    }
    if kind == "Popup" {
        let parent = d.get(b"Parent").and_then(Object::as_reference).ok();
        println!("    Parent {parent:?}");
    } else if let Ok(popup) = d.get(b"Popup").and_then(Object::as_reference) {
        let back = doc
            .get_dictionary(popup)
            .ok()
            .and_then(|p| p.get(b"Parent").and_then(Object::as_reference).ok());
        println!(
            "    Popup {} {} R, induknya kembali ke anotasi ini: {}",
            popup.0,
            popup.1,
            yes(back == id)
        );
        if back != id {
            flag(problems, "Popup menunjuk induk yang berbeda");
        }
    } else if d.has(b"Contents") {
        println!("    Popup: tidak ada");
    }
}

fn appearance_size(doc: &Document, d: &Dictionary) -> Option<usize> {
    let (_, ap) = doc.dereference(d.get(b"AP").ok()?).ok()?;
    let (_, normal) = doc.dereference(ap.as_dict().ok()?.get(b"N").ok()?).ok()?;
    match normal {
        Object::Stream(s) => Some(s.content.len()),
        _ => None,
    }
}

fn name(d: &Dictionary, key: &[u8]) -> Option<String> {
    let value = d.get(key).and_then(Object::as_name).ok()?;
    Some(String::from_utf8_lossy(value).into_owned())
}

fn numbers(d: &Dictionary, key: &[u8]) -> Option<Vec<f32>> {
    let list = d.get(key).ok()?.as_array().ok()?;
    Some(list.iter().filter_map(|o| o.as_float().ok()).collect())
}

// Teks PDF: UTF-16BE bila diawali BOM, selain itu dibaca bita per bita.
fn text(object: &Object) -> Option<(String, bool)> {
    let bytes = object.as_str().ok()?;
    if let Some(rest) = bytes.strip_prefix(&[0xFE_u8, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes(*p))
            .collect();
        return Some((String::from_utf16_lossy(&units), true));
    }
    Some((bytes.iter().map(|&b| char::from(b)).collect(), false))
}

fn shorten(value: &str) -> String {
    let mut out: String = value.chars().take(60).collect();
    if value.chars().count() > 60 {
        out.push('…');
    }
    out
}

fn yes(value: bool) -> &'static str {
    if value {
        "ya"
    } else {
        "tidak"
    }
}

fn flag(problems: &mut usize, message: &str) {
    println!("    PERIKSA: {message}");
    *problems += 1;
}
