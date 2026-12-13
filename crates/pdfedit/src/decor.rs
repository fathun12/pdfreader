use std::collections::BTreeMap;

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};

use crate::coords::{Frame, PX_PER_PT};
use crate::crop::set_crop;
use crate::emit::rgb;
use crate::error::{pdf, Error};
use crate::fonts::InstalledFonts;
use crate::layout::{Flow, Line};
use crate::model::{ColorRgba, FontStatus, ListKind, Span, TextAlign, TextBlock, TextStyle};
use crate::obj::{key, number, resolve};
use crate::pack::Packs;
use crate::patch::{add_fonts, add_states, Target};
use crate::read::{frame_of, PdfFile};

const KEY: &[u8] = b"PRDecor";

#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub left: String,
    pub center: String,
    pub right: String,
    pub font: String,
    pub size: f32,
    pub color: ColorRgba,
    pub margin: f32,
    pub start: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Watermark {
    pub text: String,
    pub font: String,
    pub size: f32,
    pub color: ColorRgba,
    pub opacity: f32,
    pub angle: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageDecor {
    pub header: Option<Band>,
    pub footer: Option<Band>,
    pub watermark: Option<Watermark>,
    pub background: Option<ColorRgba>,
    pub crop: Option<[f32; 4]>,
}

impl PageDecor {
    fn dressed(&self) -> bool {
        self.header.is_some()
            || self.footer.is_some()
            || self.watermark.is_some()
            || self.background.is_some()
    }
}

pub type DecorMap = BTreeMap<usize, PageDecor>;

#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    Bands(Option<Band>, Option<Band>),
    Watermark(Option<Watermark>),
    Background(Option<ColorRgba>),
    Crop(Option<[f32; 4]>),
}

impl Layer {
    pub fn is_none(&self) -> bool {
        matches!(
            self,
            Self::Bands(None, None)
                | Self::Watermark(None)
                | Self::Background(None)
                | Self::Crop(None)
        )
    }

    fn of(kind: u8, page: &PageDecor) -> Self {
        match kind {
            1 => Self::Bands(page.header.clone(), page.footer.clone()),
            2 => Self::Watermark(page.watermark.clone()),
            4 => Self::Crop(page.crop),
            _ => Self::Background(page.background),
        }
    }

    fn blank(&self) -> Self {
        match self {
            Self::Bands(..) => Self::Bands(None, None),
            Self::Watermark(_) => Self::Watermark(None),
            Self::Background(_) => Self::Background(None),
            Self::Crop(_) => Self::Crop(None),
        }
    }

    fn put(&self, page: &mut PageDecor) {
        match self {
            Self::Bands(head, foot) => {
                page.header = head.clone();
                page.footer = foot.clone();
            }
            Self::Watermark(mark) => page.watermark = mark.clone(),
            Self::Background(color) => page.background = *color,
            Self::Crop(margins) => page.crop = *margins,
        }
    }
}

pub fn assign(map: &DecorMap, layer: &Layer, pages: &[usize]) -> DecorMap {
    let mut next = map.clone();
    let blank = layer.blank();
    for page in next.values_mut() {
        blank.put(page);
    }
    for &index in pages {
        layer.put(next.entry(index).or_default());
    }
    next.retain(|_, page| *page != PageDecor::default());
    next
}

pub fn current(map: &DecorMap, kind: u8) -> (Layer, Vec<usize>) {
    let pages: Vec<usize> = map
        .iter()
        .filter(|(_, page)| !Layer::of(kind, page).is_none())
        .map(|(&index, _)| index)
        .collect();
    let first = pages.first().and_then(|i| map.get(i));
    let layer = Layer::of(kind, first.unwrap_or(&PageDecor::default()));
    (layer, pages)
}

#[derive(Clone, Copy)]
enum Spot {
    Top(u8),
    Bottom(u8),
    Middle,
}

struct Word {
    spot: Spot,
    block: TextBlock,
    margin: f32,
    angle: f32,
    opacity: f32,
}

fn block(content: String, font: &str, size: f32, color: ColorRgba) -> TextBlock {
    let mut style = TextStyle::new(font, size);
    style.color = color;
    let len = content.chars().count();
    TextBlock {
        content,
        style: style.clone(),
        font: FontStatus::Installed,
        spans: vec![Span {
            len,
            style,
            font: FontStatus::Installed,
        }],
    }
}

fn words(decor: &PageDecor, index: usize, total: usize) -> Vec<Word> {
    let mut out = Vec::new();
    let bands = [(&decor.header, true), (&decor.footer, false)];
    for (band, top) in bands {
        let Some(band) = band else { continue };
        let number = index as u64 + u64::from(band.start);
        let columns = [&band.left, &band.center, &band.right];
        for (column, raw) in (0u8..).zip(columns) {
            if raw.is_empty() {
                continue;
            }
            let content = raw
                .replace("{n}", &number.to_string())
                .replace("{N}", &total.to_string());
            out.push(Word {
                spot: if top {
                    Spot::Top(column)
                } else {
                    Spot::Bottom(column)
                },
                block: block(content, &band.font, band.size, band.color),
                margin: band.margin,
                angle: 0.0,
                opacity: 1.0,
            });
        }
    }
    if let Some(mark) = decor.watermark.as_ref().filter(|m| !m.text.is_empty()) {
        out.push(Word {
            spot: Spot::Middle,
            block: block(mark.text.clone(), &mark.font, mark.size, mark.color),
            margin: 0.0,
            angle: mark.angle,
            opacity: mark.opacity,
        });
    }
    out
}

fn lay(packs: &mut Packs, fonts: &InstalledFonts, text: &TextBlock) -> Result<Vec<Line>, Error> {
    let flow = Flow {
        align: TextAlign::Left,
        line_spacing: 1.2,
        width: 1e7,
        indent: 0.0,
        paragraph_spacing: 0.0,
        list: ListKind::None,
    };
    packs.lay(fonts, text, &flow)
}

fn real(value: f32) -> Object {
    Object::Real(f64::from(value))
}

fn draw(
    word: &Word,
    frame: Frame,
    line: &Line,
    font: Vec<u8>,
    state: Option<Vec<u8>>,
) -> Vec<Operation> {
    let (w, h) = frame.view_size();
    let at = |x: f32, y: f32| frame.px_to_pt([x * PX_PER_PT, y * PX_PER_PT], 1.0);
    let zero = at(0.0, 0.0);
    let right = at(1.0, 0.0);
    let up = at(0.0, -1.0);
    let width: f32 = line.glyphs.iter().map(|g| g.adv).sum();
    let size = word.block.style.font_size;
    let (sin, cos) = word.angle.to_radians().sin_cos();
    let column = |c: u8| match c {
        0 => word.margin,
        1 => (w - width) / 2.0,
        _ => w - word.margin - width,
    };
    let (x, y) = match word.spot {
        Spot::Top(c) => (column(c), word.margin + size * 0.8),
        Spot::Bottom(c) => (column(c), h - word.margin),
        Spot::Middle => (
            w / 2.0 - cos * width / 2.0 + sin * size * 0.35,
            h / 2.0 + sin * width / 2.0 + cos * size * 0.35,
        ),
    };
    let origin = at(x, y);
    let dx = (right[0] - zero[0]) * cos + (up[0] - zero[0]) * sin;
    let dy = (right[1] - zero[1]) * cos + (up[1] - zero[1]) * sin;
    let glyphs: Vec<u8> = line
        .glyphs
        .iter()
        .flat_map(|g| g.gid.to_be_bytes())
        .collect();
    let matrix = [dx, dy, -dy, dx, origin[0], origin[1]];
    let mut out = vec![Operation::new("q", Vec::new())];
    if let Some(name) = state {
        out.push(Operation::new("gs", vec![Object::Name(name)]));
    }
    out.push(Operation::new("BT", Vec::new()));
    out.push(rgb(word.block.style.color));
    out.push(Operation::new("Tf", vec![Object::Name(font), real(size)]));
    out.push(Operation::new(
        "Tm",
        matrix.iter().map(|&v| real(v)).collect(),
    ));
    let shown = Object::String(glyphs, StringFormat::Hexadecimal);
    out.push(Operation::new("Tj", vec![shown]));
    out.push(Operation::new("ET", Vec::new()));
    out.push(Operation::new("Q", Vec::new()));
    out
}

fn fill(frame: Frame, color: ColorRgba) -> Vec<Operation> {
    let [left, bottom, right, top] = frame.crop();
    let sides = [left, bottom, right - left, top - bottom];
    vec![
        Operation::new("q", Vec::new()),
        rgb(color),
        Operation::new("re", sides.iter().map(|&v| real(v)).collect()),
        Operation::new("f", Vec::new()),
        Operation::new("Q", Vec::new()),
    ]
}

fn stream(doc: &mut Document, operations: Vec<Operation>) -> Result<Object, Error> {
    let mut bytes = vec![b'\n'];
    bytes.extend(Content { operations }.encode().map_err(pdf)?);
    bytes.push(b'\n');
    let mut stream = Stream::new(dictionary! { "PRDecor" => 1 }, bytes);
    stream.compress().map_err(pdf)?;
    Ok(Object::Reference(doc.add_object(stream)))
}

fn contents(doc: &Document, page: ObjectId) -> Vec<Object> {
    let Some(value) = doc
        .get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Contents").ok())
    else {
        return Vec::new();
    };
    match resolve(doc, value).and_then(|o| o.as_array().ok()) {
        Some(list) => list.clone(),
        None => vec![value.clone()],
    }
}

pub(crate) fn apply(
    doc: &mut Document,
    targets: &[(ObjectId, usize, &PageDecor)],
    total: usize,
    installed: &InstalledFonts,
    packs: &mut Packs,
) -> Result<(), Error> {
    packs.reset();
    let mut laid = Vec::with_capacity(targets.len());
    for &(_, index, decor) in targets {
        let mut page = Vec::new();
        for word in words(decor, index, total) {
            let lines = lay(packs, installed, &word.block)?;
            page.push((word, lines));
        }
        laid.push(page);
    }
    let fonts = packs.embed(doc)?;
    for (&(page, _, decor), texts) in targets.iter().zip(laid) {
        if let Some(margins) = decor.crop {
            set_crop(doc, page, margins)?;
        }
        if !decor.dressed() {
            continue;
        }
        let frame = frame_of(doc, page);
        let mut front = Vec::new();
        let mut states = Vec::new();
        for (word, lines) in &texts {
            let Some(line) = lines.first() else { continue };
            let font = packs.names(&word.block.spans).into_iter().next();
            let state = (word.opacity < 1.0).then(|| {
                let id = doc.add_object(dictionary! {
                    "Type" => "ExtGState",
                    "ca" => real(word.opacity),
                    "CA" => real(word.opacity),
                });
                let name = format!("PRa{}", id.0).into_bytes();
                states.push((name.clone(), id));
                name
            });
            front.extend(draw(word, frame, line, font.unwrap_or_default(), state));
        }
        let original = contents(doc, page);
        let mut list = Vec::new();
        if let Some(color) = decor.background {
            list.push(stream(doc, fill(frame, color))?);
        }
        let has_text = !front.is_empty();
        if has_text {
            list.push(stream(doc, vec![Operation::new("q", Vec::new())])?);
        }
        list.extend(original);
        if has_text {
            front.insert(0, Operation::new("Q", Vec::new()));
            list.push(stream(doc, front)?);
        }
        match doc.get_object_mut(page).map_err(pdf)? {
            Object::Dictionary(d) => {
                d.set("Contents", Object::Array(list));
                d.set(KEY.to_vec(), write(decor));
            }
            _ => return Err(Error::Unsupported("objek bukan halaman".into())),
        }
        if has_text {
            add_fonts(doc, Target::Page(page), &fonts)?;
        }
        if !states.is_empty() {
            add_states(doc, Target::Page(page), &states)?;
        }
    }
    Ok(())
}

pub(crate) fn take(doc: &mut Document) -> DecorMap {
    let mut out = DecorMap::new();
    let pages: Vec<(u32, ObjectId)> = doc.get_pages().into_iter().collect();
    for (number, id) in pages {
        let found = doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| key(doc, d, KEY))
            .and_then(|o| o.as_dict().ok())
            .map(read);
        let Some(found) = found else { continue };
        let kept: Vec<Object> = contents(doc, id)
            .into_iter()
            .filter(|o| {
                let stream = resolve(doc, o).and_then(|o| o.as_stream().ok());
                !stream.is_some_and(|s| s.dict.get(KEY).is_ok())
            })
            .collect();
        if let Ok(Object::Dictionary(page)) = doc.get_object_mut(id) {
            page.set("Contents", Object::Array(kept));
            page.remove(KEY);
        }
        out.insert((number as usize).saturating_sub(1), found);
    }
    out
}

fn string(value: &str) -> Object {
    Object::String(value.as_bytes().to_vec(), StringFormat::Hexadecimal)
}

fn color(c: ColorRgba) -> Object {
    let part = |v: u8| Object::Integer(i64::from(v));
    Object::Array(vec![part(c.r), part(c.g), part(c.b)])
}

fn band(b: &Band) -> Object {
    Object::Dictionary(dictionary! {
        "L" => string(&b.left),
        "C" => string(&b.center),
        "R" => string(&b.right),
        "F" => string(&b.font),
        "S" => real(b.size),
        "K" => color(b.color),
        "M" => real(b.margin),
        "N" => Object::Integer(i64::from(b.start)),
    })
}

fn write(decor: &PageDecor) -> Object {
    let mut out = Dictionary::new();
    if let Some(b) = &decor.header {
        out.set("H", band(b));
    }
    if let Some(b) = &decor.footer {
        out.set("Ft", band(b));
    }
    if let Some(m) = &decor.watermark {
        let mark = dictionary! {
            "T" => string(&m.text),
            "F" => string(&m.font),
            "S" => real(m.size),
            "K" => color(m.color),
            "O" => real(m.opacity),
            "A" => real(m.angle),
        };
        out.set("W", Object::Dictionary(mark));
    }
    if let Some(c) = decor.background {
        out.set("B", color(c));
    }
    Object::Dictionary(out)
}

fn text_of(d: &Dictionary, name: &[u8]) -> Option<String> {
    let bytes = d.get(name).ok()?.as_str().ok()?;
    Some(String::from_utf8_lossy(bytes).into_owned())
}

fn number_of(d: &Dictionary, name: &[u8]) -> Option<f32> {
    d.get(name).ok().and_then(number)
}

fn color_of(object: &Object) -> Option<ColorRgba> {
    let values: Vec<u8> = object
        .as_array()
        .ok()?
        .iter()
        .filter_map(|o| o.as_i64().ok().and_then(|v| u8::try_from(v).ok()))
        .collect();
    let [r, g, b] = <[u8; 3]>::try_from(values).ok()?;
    Some(ColorRgba { r, g, b, a: 255 })
}

fn read_band(d: &Dictionary) -> Option<Band> {
    let start = d.get(b"N").ok()?.as_i64().ok()?;
    Some(Band {
        left: text_of(d, b"L")?,
        center: text_of(d, b"C")?,
        right: text_of(d, b"R")?,
        font: text_of(d, b"F")?,
        size: number_of(d, b"S")?,
        color: color_of(d.get(b"K").ok()?)?,
        margin: number_of(d, b"M")?,
        start: u32::try_from(start).ok()?,
    })
}

fn read_mark(d: &Dictionary) -> Option<Watermark> {
    Some(Watermark {
        text: text_of(d, b"T")?,
        font: text_of(d, b"F")?,
        size: number_of(d, b"S")?,
        color: color_of(d.get(b"K").ok()?)?,
        opacity: number_of(d, b"O")?,
        angle: number_of(d, b"A")?,
    })
}

fn read(d: &Dictionary) -> PageDecor {
    let inner = |name: &[u8]| d.get(name).ok().and_then(|o| o.as_dict().ok());
    PageDecor {
        header: inner(b"H").and_then(read_band),
        footer: inner(b"Ft").and_then(read_band),
        watermark: inner(b"W").and_then(read_mark),
        background: d.get(b"B").ok().and_then(color_of),
        crop: None,
    }
}

impl PdfFile {
    pub fn check_layer(&self, layer: &Layer) -> Result<(), Error> {
        let mut page = PageDecor::default();
        layer.put(&mut page);
        let mut packs = Packs::default();
        for word in words(&page, 0, 1) {
            lay(&mut packs, &self.fonts, &word.block)?;
        }
        Ok(())
    }
}
