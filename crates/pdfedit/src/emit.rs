use lopdf::content::Operation;
use lopdf::{dictionary, Object, StringFormat};

use crate::layout::{Glyph, Line};
use crate::mark::{script_scale, Mark, RULES, TAG};
use crate::model::{ColorOp, ColorRgba, Span, TextState};

pub(crate) struct Place<'a> {
    /// Keadaan di operator sumber pertama; teks baru mulai dari titik awalnya.
    pub state: &'a TextState,
    pub left: f32,
    pub baseline: f32,
    /// Geser super atau subskrip.
    pub dy: f32,
    /// Nama sumber daya font tiap potongan.
    pub names: &'a [Vec<u8>],
    pub mark: Mark,
}

struct Pen {
    color: ColorRgba,
    scale: f32,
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

pub(crate) fn restore(state: &TextState) -> Vec<Operation> {
    if state.color_ops.is_empty() {
        vec![rgb(state.color)]
    } else {
        let rebuilt = |c: &ColorOp| op(&c.operator, c.operands.clone());
        state.color_ops.iter().map(rebuilt).collect()
    }
}

fn turn(angle: f32, [x, y]: [f32; 2]) -> Operation {
    let (sin, cos) = angle.to_radians().sin_cos();
    let matrix = [cos, sin, -sin, cos, x, y];
    op("Tm", matrix.iter().map(|&v| num(v)).collect())
}

fn spin(angle: f32, [x, y]: [f32; 2]) -> Operation {
    let (sin, cos) = angle.to_radians().sin_cos();
    let e = x - (x * cos - y * sin);
    let f = y - (x * sin + y * cos);
    let matrix = [cos, sin, -sin, cos, e, f];
    op("cm", matrix.iter().map(|&v| num(v)).collect())
}

fn shift(out: &mut Vec<Operation>, at: &mut [f32; 2], to: [f32; 2], unit: [f32; 2]) {
    let (dx, dy) = ((to[0] - at[0]) / unit[0], (to[1] - at[1]) / unit[1]);
    if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
        out.push(op("Td", vec![num(dx), num(dy)]));
    }
    *at = to;
}

fn stretch(out: &mut Vec<Operation>, pen: &mut Pen, scale: f32) {
    if (scale - pen.scale).abs() > 1e-4 {
        out.push(op("Tz", vec![num(scale * 100.0)]));
        pen.scale = scale;
    }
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

/// Satu kelompok glyph di dalam penanda konten.
fn draw(
    out: &mut Vec<Operation>,
    glyphs: &[Glyph],
    mark: Mark,
    place: &Place,
    spans: &[Span],
    pen: &mut Pen,
) {
    let [kx, ky] = place.state.unit;
    let tag = Object::Name(TAG.to_vec());
    out.push(op("BDC", vec![tag, mark.write()]));
    for run in glyphs.chunk_by(|a, b| a.span == b.span) {
        let Some(head) = run.first() else { continue };
        let Some(span) = spans.get(head.span) else {
            continue;
        };
        let name = place.names.get(head.span).cloned().unwrap_or_default();
        let size = span.style.font_size * script_scale(span.style.script) / ky;
        let tz = (span.style.horizontal_scale / 100.0).max(0.01);
        if span.style.color != pen.color {
            out.push(rgb(span.style.color));
            pen.color = span.style.color;
        }
        stretch(out, pen, tz);
        out.push(op("Tf", vec![Object::Name(name), num(size)]));
        let list = items(run, size, place.state, kx, tz);
        out.push(op("TJ", vec![Object::Array(list)]));
    }
    out.push(op("EMC", Vec::new()));
}

fn bar(out: &mut Vec<Operation>, color: ColorRgba, [x, y, w, h]: [f32; 4]) {
    out.push(rgb(color));
    out.push(op("re", vec![num(x), num(y), num(w), num(h)]));
    out.push(op("f", Vec::new()));
}

pub(crate) fn rules(place: &Place, lines: &[Line], spans: &[Span]) -> Vec<Operation> {
    let mut body = Vec::new();
    let mut baseline = place.baseline;
    for line in lines {
        baseline -= line.lead;
        let y = baseline + place.dy;
        let mut x = place.left + line.x;
        for run in line.glyphs.chunk_by(|a, b| a.span == b.span) {
            let width: f32 = run.iter().map(|g| g.adv).sum();
            let style = run
                .first()
                .and_then(|g| spans.get(g.span))
                .map(|s| &s.style);
            if let Some(style) = style {
                let size = style.font_size * script_scale(style.script);
                let thick = (size * 0.06).max(0.4);
                if style.underline {
                    bar(
                        &mut body,
                        style.color,
                        [x, y - size * 0.14 - thick, width, thick],
                    );
                }
                if style.strikethrough {
                    bar(&mut body, style.color, [x, y + size * 0.3, width, thick]);
                }
            }
            x += width;
        }
    }
    if body.is_empty() {
        return body;
    }
    let tag = Object::Dictionary(dictionary! { "K" => Object::Integer(place.mark.key) });
    let mut out = vec![
        op("BDC", vec![Object::Name(RULES.to_vec()), tag]),
        op("q", Vec::new()),
    ];
    if place.mark.angle != 0.0 {
        out.push(spin(place.mark.angle, [place.left, place.mark.top]));
    }
    out.extend(body);
    out.push(op("Q", Vec::new()));
    out.push(op("EMC", Vec::new()));
    out
}

/// Operator pengganti, dijalankan di dalam BT asal. Posisi, font, skala, dan warna dipulihkan
/// di akhir supaya operator sesudahnya tidak berubah artinya.
pub(crate) fn ops(place: &Place, lines: &[Line], spans: &[Span]) -> Vec<Operation> {
    let state = place.state;
    let original = if state.scale > 0.0 { state.scale } else { 1.0 };
    let mut out = Vec::new();
    let mut at = state.origin;
    if place.mark.angle != 0.0 {
        at = [place.left, place.mark.top];
        out.push(turn(place.mark.angle, at));
    }
    let mut baseline = place.baseline;
    let mut pen = Pen {
        color: state.color,
        scale: original,
    };
    for line in lines {
        baseline -= line.lead;
        let y = baseline + place.dy;
        let mut mark = place.mark;
        mark.para = line.para as i64;
        if !line.marker.is_empty() {
            shift(&mut out, &mut at, [place.left, y], state.unit);
            mark.marker = true;
            draw(&mut out, &line.marker, mark, place, spans, &mut pen);
            mark.marker = false;
        }
        if !line.glyphs.is_empty() {
            shift(&mut out, &mut at, [place.left + line.x, y], state.unit);
            draw(&mut out, &line.glyphs, mark, place, spans, &mut pen);
        }
    }
    shift(&mut out, &mut at, state.origin, state.unit);
    if pen.color != state.color {
        out.extend(restore(state));
    }
    stretch(&mut out, &mut pen, original);
    if !state.font.is_empty() {
        let args = vec![Object::Name(state.font.clone()), num(state.size)];
        out.push(op("Tf", args));
    }
    out
}
