use std::rc::Rc;

use lopdf::Object;

use crate::font::Font;
use crate::mark::Mark;
use crate::matrix::{apply, mul, shift, Matrix, IDENTITY};
use crate::model::{ColorOp, ColorRgba, FontStatus, SourceOp, TextState};

#[derive(Clone)]
pub(crate) struct Graphics<'a> {
    pub ctm: Matrix,
    pub color: ColorRgba,
    pub color_ops: Vec<ColorOp>,
    pub font: Option<Rc<Font<'a>>>,
    pub font_name: Vec<u8>,
    pub size: f32,
    pub char_space: f32,
    pub word_space: f32,
    pub scale: f32,
    pub leading: f32,
    pub rise: f32,
    pub invisible: bool,
}

impl Graphics<'_> {
    pub fn new() -> Self {
        Self {
            ctm: IDENTITY,
            color: ColorRgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            color_ops: Vec::new(),
            font: None,
            font_name: Vec::new(),
            size: 0.0,
            char_space: 0.0,
            word_space: 0.0,
            scale: 1.0,
            leading: 0.0,
            rise: 0.0,
            invisible: false,
        }
    }
}

/// Teks dari satu operator tampil, di ruang PDF.
pub(crate) struct Run {
    pub text: String,
    pub origin: [f32; 2],
    /// Arah garis dasar, panjang 1.
    pub dir: [f32; 2],
    pub width: f32,
    pub size: f32,
    pub ascent: f32,
    pub descent: f32,
    pub matrix: Matrix,
    pub color: ColorRgba,
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub status: FontStatus,
    pub source: SourceOp,
    /// Tz: 1 = 100%.
    pub scale: f32,
    pub mark: Option<Mark>,
}

/// Menghitung posisi satu operator tampil dan memajukan matriks teks.
pub(crate) fn show(
    g: &Graphics,
    tm: &mut Matrix,
    operand: &Object,
    source: SourceOp,
) -> Option<Run> {
    let font = g.font.as_ref()?;
    let items: &[Object] = match operand {
        Object::Array(items) => items,
        other => std::slice::from_ref(other),
    };
    let mut pieces: Vec<String> = Vec::new();
    let mut advance = 0.0;
    for item in items {
        if let Ok(bytes) = item.as_str() {
            for code in font.codes(bytes) {
                let word = if code == 32 && !font.two_byte {
                    g.word_space
                } else {
                    0.0
                };
                advance += (font.width(code) * g.size + g.char_space + word) * g.scale;
            }
            pieces.extend(font.pieces(bytes));
        } else if let Ok(n) = item.as_float() {
            advance -= n / 1000.0 * g.size * g.scale;
            if n < -200.0 && pieces.last().is_some_and(|p| !p.ends_with(' ')) {
                pieces.push(" ".into());
            }
        }
    }
    let text = crate::rtl::logical(pieces);
    let m = mul(*tm, g.ctm);
    *tm = mul(shift(advance, 0.0), *tm);
    let (sx, sy) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
    if g.invisible || text.is_empty() || sx <= 0.0 || sy <= 0.0 || g.size <= 0.0 {
        return None;
    }
    Some(Run {
        text,
        origin: apply(m, 0.0, g.rise),
        dir: [m[0] / sx, m[1] / sx],
        width: advance * sx,
        size: g.size * sy,
        ascent: font.ascent,
        descent: font.descent,
        matrix: mul([g.size * g.scale, 0.0, 0.0, g.size, 0.0, g.rise], m),
        color: g.color,
        family: font.family.clone(),
        bold: font.bold,
        italic: font.italic,
        status: font.status,
        source,
        scale: g.scale,
        mark: None,
    })
}

/// Keadaan teks tepat sebelum operator tampil berjalan.
pub(crate) fn text_state(g: &Graphics, tm: &Matrix, line_start: bool) -> TextState {
    let m = mul(*tm, g.ctm);
    TextState {
        font: g.font_name.clone(),
        size: g.size,
        char_space: g.char_space,
        scale: g.scale,
        color: g.color,
        color_ops: g.color_ops.clone(),
        unit: [m[0].hypot(m[1]), m[2].hypot(m[3])],
        origin: apply(m, 0.0, g.rise),
        upright: m[0] > 0.0 && m[3] > 0.0 && m[1].abs() < 1e-4 && m[2].abs() < 1e-4,
        line_start,
    }
}
