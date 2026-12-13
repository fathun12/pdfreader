use std::collections::{HashMap, HashSet};

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::{pdf, Error};
use crate::mark::RULES;
use crate::obj::{dict_at, inherited};

/// Tempat operator berada: konten halaman atau satu Form XObject.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Target {
    Page(ObjectId),
    Form(ObjectId),
}

pub(crate) struct Rewrite {
    /// Indeks operator tampil lama; semuanya dibuang.
    pub sources: Vec<usize>,
    /// Ditaruh di tempat operator pertama.
    pub insert: Vec<Operation>,
    /// Operator yang dipertahankan, diapit operator sebelum dan sesudahnya.
    pub around: Vec<(usize, Vec<Operation>, Vec<Operation>)>,
    /// `around` mengubah lebar teks.
    pub resized: bool,
    pub strip: Vec<i64>,
}

fn unsupported(message: &str) -> Error {
    Error::Unsupported(message.into())
}

pub(crate) fn operations(doc: &Document, target: Target) -> Result<Vec<Operation>, Error> {
    let bytes = match target {
        Target::Page(id) => doc.get_page_content(id),
        Target::Form(id) => doc
            .get_object(id)
            .and_then(Object::as_stream)
            .map_err(pdf)?
            .get_plain_content()
            .map_err(pdf)?,
    };
    Ok(Content::decode(&bytes).map_err(pdf)?.operations)
}

/// Efek samping posisi dari operator tampil yang dibuang.
fn residue(op: &Operation) -> Vec<Operation> {
    let next = || Operation::new("T*", Vec::new());
    match (op.operator.as_str(), op.operands.as_slice()) {
        ("'", _) => vec![next()],
        ("\"", [word, chars, _]) => vec![
            Operation::new("Tw", vec![word.clone()]),
            Operation::new("Tc", vec![chars.clone()]),
            next(),
        ],
        _ => Vec::new(),
    }
}

fn is_rule(op: &Operation, keys: &HashSet<i64>) -> bool {
    let named = op.operands.first().and_then(|o| o.as_name().ok()) == Some(RULES);
    let key = match op.operands.get(1) {
        Some(Object::Dictionary(d)) => d.get(b"K").ok().and_then(|k| k.as_i64().ok()),
        _ => None,
    };
    named && key.is_some_and(|k| keys.contains(&k))
}

fn rule_ops(ops: &[Operation], keys: &HashSet<i64>) -> HashSet<usize> {
    let mut out = HashSet::new();
    let mut from = None;
    for (i, op) in ops.iter().enumerate() {
        match (op.operator.as_str(), from) {
            ("BDC", None) if is_rule(op, keys) => from = Some(i),
            ("EMC", Some(start)) => {
                out.extend(start..=i);
                from = None;
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn rewrite(ops: Vec<Operation>, edits: &[Rewrite]) -> Result<Vec<Operation>, Error> {
    let mut gone: HashSet<usize> = HashSet::new();
    let mut firsts: HashMap<usize, &[Operation]> = HashMap::new();
    let mut wrapped: HashMap<usize, (Vec<Operation>, Vec<Operation>)> = HashMap::new();
    let mut shifted: HashSet<usize> = HashSet::new();
    for edit in edits {
        if let Some(&first) = edit.sources.iter().min() {
            firsts.insert(first, edit.insert.as_slice());
        }
        gone.extend(edit.sources.iter().copied());
        for (i, before, after) in &edit.around {
            let slot = wrapped.entry(*i).or_default();
            slot.0.extend(before.iter().cloned());
            let tail = std::mem::take(&mut slot.1);
            slot.1 = after.iter().cloned().chain(tail).collect();
            if edit.resized {
                shifted.insert(*i);
            }
        }
    }
    shifted.extend(gone.iter().copied());
    if shifted
        .iter()
        .chain(wrapped.keys())
        .any(|&i| i >= ops.len())
    {
        return Err(unsupported("operator sumber tidak cocok dengan isi file"));
    }
    for &i in &shifted {
        for (j, op) in ops.iter().enumerate().skip(i + 1) {
            match op.operator.as_str() {
                "Tj" | "TJ" if !shifted.contains(&j) => {
                    return Err(unsupported(
                        "teks kotak lain bersambung di baris yang sama (posisinya ikut bergeser)",
                    ));
                }
                "Td" | "TD" | "Tm" | "T*" | "'" | "\"" | "ET" | "BT" => break,
                _ => {}
            }
        }
    }
    let strip: HashSet<i64> = edits.iter().flat_map(|e| e.strip.iter().copied()).collect();
    let skip = rule_ops(&ops, &strip);
    let mut out = Vec::with_capacity(ops.len());
    for (i, op) in ops.into_iter().enumerate() {
        if skip.contains(&i) {
            continue;
        }
        let around = wrapped.get(&i);
        if let Some((before, _)) = around {
            out.extend(before.iter().cloned());
        }
        if gone.contains(&i) {
            out.extend(residue(&op));
            if let Some(add) = firsts.get(&i) {
                out.extend(add.iter().cloned());
            }
        } else {
            out.push(op);
        }
        if let Some((_, after)) = around {
            out.extend(after.iter().cloned());
        }
    }
    Ok(out)
}

/// Halaman mendapat aliran konten baru milik sendiri (aliran lama tidak disentuh, jadi
/// aman bila dipakai bersama); Form ditulis di tempat.
pub(crate) fn store(doc: &mut Document, target: Target, ops: Vec<Operation>) -> Result<(), Error> {
    let bytes = Content { operations: ops }.encode().map_err(pdf)?;
    match target {
        Target::Page(id) => {
            let mut stream = Stream::new(Dictionary::new(), bytes);
            stream.compress().map_err(pdf)?;
            let new = doc.add_object(stream);
            match doc.get_object_mut(id).map_err(pdf)? {
                Object::Dictionary(d) => {
                    d.set("Contents", new);
                }
                _ => return Err(unsupported("objek bukan halaman")),
            }
        }
        Target::Form(id) => match doc.get_object_mut(id).map_err(pdf)? {
            Object::Stream(s) => s.set_plain_content(bytes),
            _ => return Err(unsupported("objek bukan form")),
        },
    }
    Ok(())
}

/// Menambah font ke Resources milik halaman atau form itu sendiri (salinan, bukan objek bersama).
pub(crate) fn add_fonts(
    doc: &mut Document,
    target: Target,
    fonts: &[(Vec<u8>, ObjectId)],
) -> Result<(), Error> {
    add_resources(doc, target, "Font", fonts)
}

pub(crate) fn add_xobjects(
    doc: &mut Document,
    target: Target,
    items: &[(Vec<u8>, ObjectId)],
) -> Result<(), Error> {
    add_resources(doc, target, "XObject", items)
}

pub(crate) fn add_states(
    doc: &mut Document,
    target: Target,
    items: &[(Vec<u8>, ObjectId)],
) -> Result<(), Error> {
    add_resources(doc, target, "ExtGState", items)
}

fn add_resources(
    doc: &mut Document,
    target: Target,
    kind: &str,
    fonts: &[(Vec<u8>, ObjectId)],
) -> Result<(), Error> {
    let (Target::Page(owner) | Target::Form(owner)) = target;
    let found = match target {
        Target::Page(id) => Some(
            inherited(doc, id, b"Resources")
                .and_then(|o| o.as_dict().ok())
                .cloned()
                .unwrap_or_default(),
        ),
        Target::Form(id) => doc
            .get_object(id)
            .ok()
            .and_then(|o| o.as_stream().ok())
            .and_then(|s| dict_at(doc, &s.dict, b"Resources"))
            .cloned(),
    };
    let mut resources = found.ok_or_else(|| unsupported("form tanpa Resources sendiri"))?;
    let mut set = dict_at(doc, &resources, kind.as_bytes())
        .cloned()
        .unwrap_or_default();
    for (name, id) in fonts {
        set.set(name.clone(), *id);
    }
    resources.set(kind, set);
    match doc.get_object_mut(owner).map_err(pdf)? {
        Object::Stream(s) => {
            s.dict.set("Resources", resources);
        }
        Object::Dictionary(d) => {
            d.set("Resources", resources);
        }
        _ => return Err(unsupported("objek bukan halaman atau form")),
    }
    Ok(())
}

fn count(object: &Object, id: ObjectId) -> usize {
    match object {
        Object::Reference(r) => usize::from(*r == id),
        Object::Array(a) => a.iter().map(|o| count(o, id)).sum(),
        Object::Dictionary(d) => d.iter().map(|(_, o)| count(o, id)).sum(),
        Object::Stream(s) => s.dict.iter().map(|(_, o)| count(o, id)).sum(),
        _ => 0,
    }
}

/// Berapa kali objek dirujuk di seluruh dokumen.
pub(crate) fn references(doc: &Document, id: ObjectId) -> usize {
    doc.objects.values().map(|o| count(o, id)).sum()
}
