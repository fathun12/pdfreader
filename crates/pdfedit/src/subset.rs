use std::collections::BTreeSet;

use ttf_parser::{Face, Tag};

use crate::error::Error;

const TAGS: [&[u8; 4]; 9] = [
    b"cvt ", b"fpgm", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"prep",
];

fn be16(data: &[u8], at: usize) -> Option<u16> {
    let b = data.get(at..at + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn offsets(loca: &[u8], long: bool, count: usize) -> Option<Vec<usize>> {
    (0..=count)
        .map(|i| {
            if long {
                be32(loca, i * 4).map(|v| v as usize)
            } else {
                be16(loca, i * 2).map(|v| usize::from(v) * 2)
            }
        })
        .collect()
}

fn glyph<'a>(glyf: &'a [u8], offsets: &[usize], g: usize) -> &'a [u8] {
    match (offsets.get(g), offsets.get(g + 1)) {
        (Some(&a), Some(&b)) => glyf.get(a..b).unwrap_or(&[]),
        _ => &[],
    }
}

/// Glyph yang dirujuk glyph komposit.
fn components(data: &[u8]) -> Vec<u16> {
    let mut out = Vec::new();
    if !be16(data, 0).is_some_and(|n| n >= 0x8000) {
        return out;
    }
    let mut at = 10;
    while let (Some(flags), Some(gid)) = (be16(data, at), be16(data, at + 2)) {
        out.push(gid);
        at += 4 + if flags & 1 != 0 { 4 } else { 2 };
        at += match flags {
            f if f & 0x08 != 0 => 2,
            f if f & 0x40 != 0 => 4,
            f if f & 0x80 != 0 => 8,
            _ => 0,
        };
        if flags & 0x20 == 0 {
            break;
        }
    }
    out
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0u8; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Font TrueType baru yang hanya berisi glyph terpakai; nomor glyph tidak berubah.
pub(crate) fn subset(face: &Face, used: &BTreeSet<u16>) -> Result<Vec<u8>, Error> {
    let bad = || Error::Font("tabel TrueType tidak lengkap".into());
    let table = |tag: &[u8; 4]| face.raw_face().table(Tag::from_bytes(tag));
    let head = table(b"head").filter(|h| h.len() >= 54).ok_or_else(bad)?;
    let glyf = table(b"glyf").ok_or_else(bad)?;
    let loca = table(b"loca").ok_or_else(bad)?;
    let count = usize::from(face.number_of_glyphs());
    let long = be16(head, 50).ok_or_else(bad)? != 0;
    let offsets = offsets(loca, long, count).ok_or_else(bad)?;

    let mut keep = used.clone();
    keep.insert(0);
    let mut todo: Vec<u16> = keep.iter().copied().collect();
    while let Some(g) = todo.pop() {
        for c in components(glyph(glyf, &offsets, usize::from(g))) {
            if usize::from(c) < count && keep.insert(c) {
                todo.push(c);
            }
        }
    }
    let mut new_glyf: Vec<u8> = Vec::new();
    let mut new_loca: Vec<u8> = Vec::with_capacity((count + 1) * 4);
    for g in 0..count {
        new_loca.extend((new_glyf.len() as u32).to_be_bytes());
        if keep.contains(&(g as u16)) {
            new_glyf.extend_from_slice(glyph(glyf, &offsets, g));
            while !new_glyf.len().is_multiple_of(4) {
                new_glyf.push(0);
            }
        }
    }
    new_loca.extend((new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    new_head[8..12].fill(0);
    new_head[50] = 0;
    new_head[51] = 1;

    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
    for tag in TAGS {
        let data = match tag {
            b"glyf" => new_glyf.clone(),
            b"loca" => new_loca.clone(),
            b"head" => new_head.clone(),
            _ => match table(tag) {
                Some(d) => d.to_vec(),
                None => continue,
            },
        };
        tables.push((tag, data));
    }
    for need in [b"hhea", b"hmtx", b"maxp"] {
        if !tables.iter().any(|(t, _)| *t == need) {
            return Err(bad());
        }
    }
    Ok(assemble(&tables))
}

fn assemble(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let n = tables.len() as u16;
    let (mut power, mut log) = (1u16, 0u16);
    while power * 2 <= n {
        power *= 2;
        log += 1;
    }
    let search = power * 16;
    let mut out = Vec::new();
    out.extend(0x0001_0000u32.to_be_bytes());
    for v in [n, search, log, n * 16 - search] {
        out.extend(v.to_be_bytes());
    }
    let start = 12 + 16 * tables.len();
    let mut body: Vec<u8> = Vec::new();
    for (tag, data) in tables {
        out.extend(*tag);
        out.extend(checksum(data).to_be_bytes());
        out.extend(((start + body.len()) as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
    }
    out.extend(body);
    out
}
