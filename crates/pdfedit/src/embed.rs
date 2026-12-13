use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use ttf_parser::{Face, GlyphId};

use crate::error::{pdf, Error};
use crate::subset::subset;

const HEAD: &str = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n";
const TAIL: &str = "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";

/// Tag subset 6 huruf besar, tetap untuk isi yang sama.
pub(crate) fn tag(family: &str, used: &BTreeMap<u16, char>) -> String {
    let mut h: u32 = 2_166_136_261;
    for b in family
        .bytes()
        .chain(used.keys().flat_map(|g| g.to_be_bytes()))
    {
        h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
    }
    (0..6)
        .map(|_| {
            let c = char::from(b'A' + (h % 26) as u8);
            h /= 26;
            c
        })
        .collect()
}

/// Menanam font sebagai Type0 Identity-H (CIDFontType2) berisi glyph terpakai, dengan ToUnicode.
pub(crate) fn embed(
    doc: &mut Document,
    face: &Face,
    family: &str,
    used: &BTreeMap<u16, char>,
) -> Result<ObjectId, Error> {
    let gids: BTreeSet<u16> = used.keys().copied().collect();
    let bytes = subset(face, &gids)?;
    let clean: String = family
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let base = Object::Name(format!("{}+{clean}", tag(family, used)).into_bytes());
    let mut file = Stream::new(dictionary! { "Length1" => bytes.len() as i64 }, bytes);
    file.compress().map_err(pdf)?;
    let file = doc.add_object(file);

    let upem = f32::from(face.units_per_em()).max(1.0);
    let milli = |v: i16| (f32::from(v) * 1000.0 / upem).round() as i64;
    let bbox = face.global_bounding_box();
    let ascent = milli(face.ascender());
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => base.clone(),
        "Flags" => 4,
        "FontBBox" => vec![
            milli(bbox.x_min).into(),
            milli(bbox.y_min).into(),
            milli(bbox.x_max).into(),
            milli(bbox.y_max).into(),
        ],
        "ItalicAngle" => 0,
        "Ascent" => ascent,
        "Descent" => milli(face.descender()),
        "CapHeight" => ascent,
        "StemV" => 80,
        "FontFile2" => file,
    });
    let mut widths: Vec<Object> = Vec::new();
    for &gid in &gids {
        let advance = face.glyph_hor_advance(GlyphId(gid)).unwrap_or(0);
        widths.push(i64::from(gid).into());
        let w = (f32::from(advance) * 1000.0 / upem).round() as i64;
        widths.push(vec![Object::Integer(w)].into());
    }
    let cid = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => base.clone(),
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0,
        },
        "FontDescriptor" => descriptor,
        "DW" => 1000,
        "W" => widths,
        "CIDToGIDMap" => "Identity",
    });
    let mut map = Stream::new(dictionary! {}, to_unicode(used).into_bytes());
    map.compress().map_err(pdf)?;
    let map = doc.add_object(map);
    Ok(doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => base,
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![Object::Reference(cid)],
        "ToUnicode" => map,
    }))
}

fn to_unicode(used: &BTreeMap<u16, char>) -> String {
    let mut out = String::from(HEAD);
    let entries: Vec<_> = used.iter().collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(out, "{} beginbfchar", chunk.len());
        for (gid, ch) in chunk {
            let mut units = [0u16; 2];
            let hex: String = ch
                .encode_utf16(&mut units)
                .iter()
                .map(|u| format!("{u:04X}"))
                .collect();
            let _ = writeln!(out, "<{gid:04X}> <{hex}>");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str(TAIL);
    out
}
