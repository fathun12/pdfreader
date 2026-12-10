use std::fmt::Write;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::Error;
use crate::glyphless;

const NAME: &str = "GlyphLessFont";

/// Font Type0 Identity-H: kode karakter = Unicode BMP, semua kode memakai glyph kosong 1.
pub(crate) fn add(doc: &mut Document) -> Result<ObjectId, Error> {
    let bytes = glyphless::font();
    let mut info = Dictionary::new();
    info.set("Length1", Object::Integer(bytes.len() as i64));
    let file = packed(doc, info, bytes)?;
    let map = packed(doc, Dictionary::new(), [0u8, 1].repeat(1 << 16))?;
    let cmap = packed(doc, Dictionary::new(), to_unicode().into_bytes())?;
    let descriptor = doc.try_add_object(dict(vec![
        ("Type", "FontDescriptor".into()),
        ("FontName", NAME.into()),
        ("Flags", Object::Integer(5)),
        ("FontBBox", ints(&[0, -200, 500, 800])),
        ("ItalicAngle", Object::Integer(0)),
        ("Ascent", Object::Integer(800)),
        ("Descent", Object::Integer(-200)),
        ("CapHeight", Object::Integer(800)),
        ("StemV", Object::Integer(80)),
        ("FontFile2", file.into()),
    ]))?;
    let system = dict(vec![
        ("Registry", Object::string_literal("Adobe")),
        ("Ordering", Object::string_literal("Identity")),
        ("Supplement", Object::Integer(0)),
    ]);
    let cid = doc.try_add_object(dict(vec![
        ("Type", "Font".into()),
        ("Subtype", "CIDFontType2".into()),
        ("BaseFont", NAME.into()),
        ("CIDSystemInfo", system.into()),
        ("FontDescriptor", descriptor.into()),
        ("DW", Object::Integer(500)),
        ("CIDToGIDMap", map.into()),
    ]))?;
    Ok(doc.try_add_object(dict(vec![
        ("Type", "Font".into()),
        ("Subtype", "Type0".into()),
        ("BaseFont", NAME.into()),
        ("Encoding", "Identity-H".into()),
        ("DescendantFonts", vec![Object::Reference(cid)].into()),
        ("ToUnicode", cmap.into()),
    ]))?)
}

fn packed(doc: &mut Document, info: Dictionary, content: Vec<u8>) -> Result<ObjectId, Error> {
    let mut stream = Stream::new(info, content);
    stream.compress()?;
    Ok(doc.try_add_object(stream)?)
}

fn dict(pairs: Vec<(&str, Object)>) -> Dictionary {
    let mut out = Dictionary::new();
    for (key, value) in pairs {
        out.set(key, value);
    }
    out
}

fn ints(values: &[i64]) -> Object {
    Object::Array(values.iter().map(|&v| Object::Integer(v)).collect())
}

const HEAD: &str = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n";
const TAIL: &str = "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";

// Rentang bfrange hanya boleh berbeda di byte terakhir; surrogate D800-DFFF dilewati.
fn to_unicode() -> String {
    let highs: Vec<u32> = (0..=0xFF_u32)
        .filter(|h| !(0xD8..=0xDF).contains(h))
        .collect();
    let mut out = String::from(HEAD);
    for block in highs.chunks(100) {
        let _ = writeln!(out, "{} beginbfrange", block.len());
        for h in block {
            let _ = writeln!(out, "<{h:02X}00> <{h:02X}FF> <{h:02X}00>");
        }
        out.push_str("endbfrange\n");
    }
    out.push_str(TAIL);
    out
}

#[cfg(test)]
mod tests {
    use super::to_unicode;

    #[test]
    fn maps_bmp_without_surrogates() {
        let text = to_unicode();
        let ranges = text.lines().filter(|l| l.matches('<').count() == 3).count();
        assert_eq!(ranges, 248);
        assert!(!text.contains("<D800>"));
    }
}
