use lopdf::content::Operation;
use lopdf::{Object, StringFormat};

use crate::layout::{Glyph, Line};
use crate::model::{ColorRgba, Span, TextState};

pub(crate) struct Place<'a> {
    /// Keadaan di operator sumber pertama; teks baru mulai dari titik awalnya.
    pub state: &'a TextState,
    pub left: f32,
    pub baseline: f32,
    /// Nama sumber daya font tiap potongan.
    pub names: &'a [Vec<u8>],
}

fn num(v: f32) -> Object {
    Object::Real(f64::from(v))
}

fn op(name: &str, args: Vec<Object>) -> Operation {
    Operation::new(name, args)
}

pub(crate) fn rgb(c: ColorRgba) -> Operation {
    let part = |v: u8| num(f32::from(v) / 255.0);
    op("rg", vec![part(c.r), part(c.g), part(c.b)])
}

fn shift(out: &mut Vec<Operation>, at: &mut [f32; 2], to: [f32; 2], unit: [f32; 2]) {
    let (dx, dy) = ((to[0] - at[0]) / unit[0], (to[1] - at[1]) / unit[1]);
    if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
        out.push(op("Td", vec![num(dx), num(dy)]));
    }
    *at = to;
}

/// Satu TJ per potongan. Angka TJ menyamakan lebar glyph asli font dengan hasil tata letak.
fn items(run: &[Glyph], size: f32, state: &TextState, kx: f32, tz: f32) -> Vec<Object> {
    let mut out = Vec::new();
    let mut bytes: Vec<u8> = Vec::new();
    for g in run {
        bytes.extend(g.gid.to_be_bytes());
        let actual = (g.em * size + state.char_space) * tz;
        let n = (actual - g.adv / kx) / (size * tz) * 1000.0;
        if n.abs() > 0.01 {
            out.push(Object::String(
                std::mem::take(&mut bytes),
                StringFormat::Hexadecimal,
            ));
            out.push(num(n));
        }
    }
    if !bytes.is_empty() {
        out.push(Object::String(bytes, StringFormat::Hexadecimal));
    }
    out
}

/// Operator pengganti, dijalankan di dalam BT asal. Posisi, font, dan warna dipulihkan di akhir
/// supaya operator sesudahnya tidak berubah artinya.
pub(crate) fn ops(place: &Place, lines: &[Line], spans: &[Span]) -> Vec<Operation> {
    let state = place.state;
    let [kx, ky] = state.unit;
    let tz = if state.scale > 0.0 { state.scale } else { 1.0 };
    let mut out = Vec::new();
    let mut at = state.origin;
    let mut baseline = place.baseline;
    let mut color = state.color;
    for line in lines {
        baseline -= line.lead;
        shift(
            &mut out,
            &mut at,
            [place.left + line.x, baseline],
            state.unit,
        );
        for run in line.glyphs.chunk_by(|a, b| a.span == b.span) {
            let Some(head) = run.first() else { continue };
            let Some(span) = spans.get(head.span) else {
                continue;
            };
            let name = place.names.get(head.span).cloned().unwrap_or_default();
            let size = span.style.font_size / ky;
            if span.style.color != color {
                out.push(rgb(span.style.color));
                color = span.style.color;
            }
            out.push(op("Tf", vec![Object::Name(name), num(size)]));
            let list = items(run, size, state, kx, tz);
            out.push(op("TJ", vec![Object::Array(list)]));
        }
    }
    shift(&mut out, &mut at, state.origin, state.unit);
    if color != state.color {
        out.push(rgb(state.color));
    }
    if !state.font.is_empty() {
        let args = vec![Object::Name(state.font.clone()), num(state.size)];
        out.push(op("Tf", args));
    }
    out
}
