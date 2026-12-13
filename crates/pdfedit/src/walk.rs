use std::collections::HashMap;
use std::rc::Rc;

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::error::{pdf, Error};
use crate::font::Font;
use crate::fonts::InstalledFonts;
use crate::mark::{Mark, TAG};
use crate::matrix::{mul, shift, Matrix, IDENTITY};
use crate::model::{ColorOp, ColorRgba, SourceOp};
use crate::obj::{dict_at, key, number};
use crate::show::{show, text_state, Graphics, Run};

const MAX_DEPTH: u8 = 8;

/// Menelusuri content stream dan Form XObject di dalamnya.
pub(crate) struct Walker<'a, 'f> {
    pub doc: &'a Document,
    pub installed: &'f InstalledFonts,
    pub runs: Vec<Run>,
    pub hidden: bool,
}

impl<'a> Walker<'a, '_> {
    pub fn walk(
        &mut self,
        bytes: &[u8],
        resources: Option<&'a Dictionary>,
        mut g: Graphics<'a>,
        form: Option<ObjectId>,
        depth: u8,
    ) -> Result<(), Error> {
        let content = Content::decode(bytes).map_err(pdf)?;
        let doc = self.doc;
        let mut fonts: HashMap<Vec<u8>, Rc<Font<'a>>> = HashMap::new();
        let mut saved = Vec::new();
        let mut marks: Vec<Option<Mark>> = Vec::new();
        let (mut tm, mut line) = (IDENTITY, IDENTITY);
        for (index, op) in content.operations.iter().enumerate() {
            let n: Vec<f32> = op.operands.iter().filter_map(number).collect();
            let first = n.first().copied().unwrap_or(0.0);
            let name = op.operands.first().and_then(|o| o.as_name().ok());
            let operator = op.operator.as_str();
            match operator {
                "q" => saved.push(g.clone()),
                "Q" => g = saved.pop().unwrap_or(g),
                "cm" => {
                    if let Ok(m) = Matrix::try_from(n.as_slice()) {
                        g.ctm = mul(m, g.ctm);
                    }
                }
                "BT" => (tm, line) = (IDENTITY, IDENTITY),
                "BMC" => marks.push(None),
                "BDC" => marks.push(match (name, op.operands.get(1)) {
                    (Some(TAG), Some(Object::Dictionary(d))) => Mark::read(d),
                    _ => None,
                }),
                "EMC" => {
                    marks.pop();
                }
                "Tf" => {
                    g.size = n.last().copied().unwrap_or(0.0);
                    g.font_name = name.map(<[u8]>::to_vec).unwrap_or_default();
                    g.font = name.and_then(|name| {
                        if let Some(font) = fonts.get(name) {
                            return Some(font.clone());
                        }
                        let dict = dict_at(doc, dict_at(doc, resources?, b"Font")?, name)?;
                        let font = Rc::new(Font::load(doc, dict, self.installed));
                        fonts.insert(name.to_vec(), font.clone());
                        Some(font)
                    });
                }
                "Tc" => g.char_space = first,
                "Tw" => g.word_space = first,
                "Tz" => g.scale = first / 100.0,
                "TL" => g.leading = first,
                "Ts" => g.rise = first,
                "Tr" => g.invisible = first == 3.0,
                "Td" | "TD" => {
                    if let [x, y] = n[..] {
                        if operator == "TD" {
                            g.leading = -y;
                        }
                        line = mul(shift(x, y), line);
                        tm = line;
                    }
                }
                "Tm" => {
                    if let Ok(m) = Matrix::try_from(n.as_slice()) {
                        (tm, line) = (m, m);
                    }
                }
                "T*" | "'" | "\"" | "Tj" | "TJ" => {
                    if let (true, [word, chars]) = (operator == "\"", &n[..]) {
                        (g.word_space, g.char_space) = (*word, *chars);
                    }
                    if !matches!(operator, "Tj" | "TJ") {
                        line = mul(shift(0.0, -g.leading), line);
                        tm = line;
                    }
                    if operator != "T*" {
                        self.hidden |= g.invisible;
                        let state = text_state(&g, &tm, tm == line);
                        let mark = marks.iter().rev().find_map(|m| *m);
                        let key = mark.map(|m| m.key);
                        let source = SourceOp {
                            form,
                            index,
                            state,
                            key,
                        };
                        let run = op
                            .operands
                            .last()
                            .and_then(|o| show(&g, &mut tm, o, source));
                        self.runs.extend(run.map(|mut run| {
                            run.mark = mark;
                            run
                        }));
                    }
                }
                "g" | "rg" | "k" | "cs" => {
                    g.color = color(&n).unwrap_or(g.color);
                    g.color_ops = vec![ColorOp::from(op)];
                }
                "sc" | "scn" => {
                    g.color = color(&n).unwrap_or(g.color);
                    g.color_ops.retain(|o| o.operator == "cs");
                    g.color_ops.push(ColorOp::from(op));
                }
                "Do" => {
                    if let Some(name) = name {
                        self.form(name, resources, &g, depth)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn form(
        &mut self,
        name: &[u8],
        resources: Option<&'a Dictionary>,
        g: &Graphics<'a>,
        depth: u8,
    ) -> Result<(), Error> {
        let doc = self.doc;
        let id = resources
            .and_then(|r| dict_at(doc, r, b"XObject"))
            .and_then(|x| x.get(name).and_then(Object::as_reference).ok());
        let Some(id) = id.filter(|_| depth < MAX_DEPTH) else {
            return Ok(());
        };
        let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else {
            return Ok(());
        };
        let kind = key(doc, &stream.dict, b"Subtype").and_then(|o| o.as_name().ok());
        if kind != Some(b"Form".as_slice()) {
            return Ok(());
        }
        let mut inner = g.clone();
        let matrix: Option<Vec<f32>> = key(doc, &stream.dict, b"Matrix")
            .and_then(|o| o.as_array().ok())
            .map(|a| a.iter().filter_map(number).collect());
        if let Some(m) = matrix.and_then(|m| Matrix::try_from(m.as_slice()).ok()) {
            inner.ctm = mul(m, g.ctm);
        }
        let own = dict_at(doc, &stream.dict, b"Resources").or(resources);
        let bytes = stream.get_plain_content().map_err(pdf)?;
        self.walk(&bytes, own, inner, Some(id), depth + 1)
    }
}

fn color(n: &[f32]) -> Option<ColorRgba> {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let [r, g, b] = match *n {
        [v] => [v, v, v],
        [r, g, b] => [r, g, b],
        [c, m, y, k] => [c, m, y].map(|v| (1.0 - v) * (1.0 - k)),
        _ => return None,
    };
    Some(ColorRgba {
        r: byte(r),
        g: byte(g),
        b: byte(b),
        a: 255,
    })
}
