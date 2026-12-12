use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::error::Error;
use crate::frame::Frame;
use crate::{latin, pages, text_layer};

const FONT: &str = "PRText";
// Toleransi posisi awal teks terhadap kotak baris, sebagai pecahan tinggi baris.
const X_PAD: f32 = 0.3;
const Y_PAD: f32 = 0.1;

type Matrix = [f32; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

#[derive(Clone, Debug)]
pub enum Edit {
    /// Mengganti baris yang ada. Kotak [x, y, lebar, tinggi] dalam point, asal kiri-atas halaman tampil.
    Replace { rect: [f32; 4] },
    /// Menambah teks di titik (asal kiri-atas halaman tampil) dengan ukuran font dalam point.
    Add { at: [f32; 2], size: f32 },
}

/// Menulis `src` ke `dest` (boleh sama) dengan teks halaman `page` (dari 0) diganti atau ditambah.
/// Teks lama dibuang dari content stream, bukan ditutup.
pub fn retype(src: &Path, dest: &Path, page: usize, edit: &Edit, text: &str) -> Result<(), Error> {
    let mut doc = Document::load(src)?;
    if doc.is_encrypted() {
        return Err(Error::Encrypted);
    }
    let ids: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    let id = *ids.get(page).ok_or(Error::Missing(page + 1))?;
    let bytes = latin::encode(text)?;
    let frame = Frame::of(&doc, id);
    let font = add_font(&mut doc)?;
    let ops = Content::decode(&doc.get_page_content(id)?)?.operations;
    let ops = match edit {
        Edit::Replace { rect } => replace(ops, user_rect(frame, *rect), &bytes)?,
        Edit::Add { at, size } => add(ops, frame, *at, *size, &bytes),
    };
    store(&mut doc, id, ops, font)?;
    pages::write(&mut doc, dest, ids.len())
}

fn user_rect(frame: Frame, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let bottom = frame.view_height() - (y + h);
    let a = frame.to_user([x, bottom]);
    let b = frame.to_user([x + w, bottom + h]);
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

// Operasi tampil teks yang dimulai di dalam `area` dibuang; yang pertama diganti teks baru
// pada posisi dan ukuran yang sama. Operasi lanjutan tanpa penempatan ikut baris sebelumnya.
fn replace(ops: Vec<Operation>, area: [f32; 4], text: &[u8]) -> Result<Vec<Operation>, Error> {
    let mut walker = Walker::new();
    let mut out = Vec::with_capacity(ops.len() + 3);
    let mut replaced = false;
    for op in ops {
        walker.track(&op);
        if !is_show(&op.operator) || !walker.hits(area) {
            out.push(op);
            continue;
        }
        if walker.mode == 3 {
            return Err(Error::NotEditable);
        }
        if matches!(op.operator.as_str(), "'" | "\"") {
            out.push(Operation::new("T*", Vec::new()));
        }
        if !replaced {
            replaced = true;
            let font = walker.font.clone().ok_or(Error::NotEditable)?;
            if !text.is_empty() {
                out.extend(shown(font, text));
            }
        }
    }
    if replaced {
        Ok(out)
    } else {
        Err(Error::NotEditable)
    }
}

fn shown(font: Vec<Object>, text: &[u8]) -> [Operation; 3] {
    let size = font.get(1).cloned().unwrap_or(Object::Integer(12));
    [
        Operation::new("Tf", vec![Object::Name(FONT.as_bytes().to_vec()), size]),
        Operation::new("Tj", vec![Object::string_literal(text)]),
        Operation::new("Tf", font),
    ]
}

fn add(
    mut ops: Vec<Operation>,
    frame: Frame,
    at: [f32; 2],
    size: f32,
    text: &[u8],
) -> Vec<Operation> {
    let ([ax, ay], [bx, by]) = frame.axes();
    let [ox, oy] = frame.to_user([at[0], frame.view_height() - at[1]]);
    let matrix = [ax, ay, bx, by, ox, oy].map(Object::from).to_vec();
    let black = vec![Object::Integer(0), Object::Integer(0), Object::Integer(0)];
    let mut out = vec![Operation::new("q", Vec::new())];
    out.append(&mut ops);
    out.extend([
        Operation::new("Q", Vec::new()),
        Operation::new("BT", Vec::new()),
        Operation::new(
            "Tf",
            vec![Object::Name(FONT.as_bytes().to_vec()), Object::from(size)],
        ),
        Operation::new("rg", black),
        Operation::new("Tm", matrix),
        Operation::new("Tj", vec![Object::string_literal(text)]),
        Operation::new("ET", Vec::new()),
    ]);
    out
}

fn add_font(doc: &mut Document) -> Result<ObjectId, Error> {
    let mut font = Dictionary::new();
    font.set("Type", "Font");
    font.set("Subtype", "Type1");
    font.set("BaseFont", "Helvetica");
    font.set("Encoding", "WinAnsiEncoding");
    Ok(doc.try_add_object(font)?)
}

fn store(
    doc: &mut Document,
    page: ObjectId,
    ops: Vec<Operation>,
    font: ObjectId,
) -> Result<(), Error> {
    let bytes = Content { operations: ops }.encode()?;
    let content = doc.try_add_object(text_layer::stream(bytes))?;
    let mut resources = text_layer::resources(doc, page);
    let mut fonts = text_layer::fonts(doc, &resources);
    fonts.set(FONT, font);
    resources.set("Font", fonts);
    let dict = doc.get_object_mut(page)?.as_dict_mut()?;
    dict.set("Resources", resources);
    dict.set("Contents", content);
    Ok(())
}

fn is_show(operator: &str) -> bool {
    matches!(operator, "Tj" | "TJ" | "'" | "\"")
}

fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn operand(op: &Operation, index: usize) -> f32 {
    op.operands
        .get(index)
        .and_then(|o| o.as_float().ok())
        .unwrap_or(0.0)
}

/// Keadaan teks selama content stream dibaca: cukup untuk tahu di mana tiap teks dimulai.
struct Walker {
    ctm: Matrix,
    saved: Vec<(Matrix, i64, Option<Vec<Object>>)>,
    line: Matrix,
    leading: f32,
    mode: i64,
    font: Option<Vec<Object>>,
    placed: bool,
    inside: bool,
}

impl Walker {
    fn new() -> Self {
        Self {
            ctm: IDENTITY,
            saved: Vec::new(),
            line: IDENTITY,
            leading: 0.0,
            mode: 0,
            font: None,
            placed: false,
            inside: false,
        }
    }

    fn track(&mut self, op: &Operation) {
        let n = |i: usize| operand(op, i);
        match op.operator.as_str() {
            "q" => self.saved.push((self.ctm, self.mode, self.font.clone())),
            "Q" => {
                if let Some((ctm, mode, font)) = self.saved.pop() {
                    self.ctm = ctm;
                    self.mode = mode;
                    self.font = font;
                }
            }
            "cm" => self.ctm = mul(&[n(0), n(1), n(2), n(3), n(4), n(5)], &self.ctm),
            "BT" => {
                self.line = IDENTITY;
                self.placed = true;
            }
            "Tm" => {
                self.line = [n(0), n(1), n(2), n(3), n(4), n(5)];
                self.placed = true;
            }
            "Td" => self.shift(n(0), n(1)),
            "TD" => {
                self.leading = -n(1);
                self.shift(n(0), n(1));
            }
            "T*" | "'" | "\"" => self.shift(0.0, -self.leading),
            "TL" => self.leading = n(0),
            "Tr" => {
                self.mode = op
                    .operands
                    .first()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0)
            }
            "Tf" => self.font = Some(op.operands.clone()),
            _ => {}
        }
    }

    fn shift(&mut self, tx: f32, ty: f32) {
        self.line = mul(&[1.0, 0.0, 0.0, 1.0, tx, ty], &self.line);
        self.placed = true;
    }

    // Posisi awal dihitung hanya bila teks ditempatkan ulang; selebihnya ikut baris sebelumnya.
    fn hits(&mut self, [l, b, r, t]: [f32; 4]) -> bool {
        if self.placed {
            let origin = mul(&self.line, &self.ctm);
            let h = t - b;
            self.inside = origin[4] >= l - X_PAD * h
                && origin[4] <= r
                && origin[5] >= b - Y_PAD * h
                && origin[5] <= t + Y_PAD * h;
            self.placed = false;
        }
        self.inside
    }
}

#[cfg(test)]
mod tests {
    use lopdf::content::Content;

    use super::replace;

    #[test]
    fn replaces_only_the_matched_line() {
        let src = b"BT /F1 12 Tf 72 700 Td (Hello) Tj ( World) Tj ET BT 72 600 Td (Keep) Tj ET";
        let ops = Content::decode(src).unwrap().operations;
        let out = replace(ops, [70.0, 695.0, 200.0, 712.0], b"Hi").unwrap();
        let shown = out.iter().filter(|o| o.operator == "Tj").count();
        assert_eq!(shown, 2);
    }

    #[test]
    fn rejects_when_nothing_matches() {
        let src = b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET";
        let ops = Content::decode(src).unwrap().operations;
        assert!(replace(ops, [300.0, 100.0, 400.0, 120.0], b"Hi").is_err());
    }
}
