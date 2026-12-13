use lopdf::{dictionary, Dictionary, Object};

use crate::model::{ListKind, Script, TextAlign};
use crate::obj::number;

/// Penanda konten milik aplikasi: kotak yang pernah ditulis bisa dibaca ulang utuh.
pub(crate) const TAG: &[u8] = b"PRBox";
pub(crate) const RULES: &[u8] = b"PRLine";

const ALIGNS: [TextAlign; 4] = [
    TextAlign::Left,
    TextAlign::Center,
    TextAlign::Right,
    TextAlign::Justify,
];
const SCRIPTS: [Script; 3] = [Script::Normal, Script::Super, Script::Sub];
const LISTS: [ListKind; 3] = [ListKind::None, ListKind::Bullet, ListKind::Number];

pub(crate) fn script_scale(script: Script) -> f32 {
    match script {
        Script::Normal => 1.0,
        _ => 0.58,
    }
}

/// Geser garis dasar, kelipatan ukuran huruf.
pub(crate) fn script_rise(script: Script) -> f32 {
    match script {
        Script::Normal => 0.0,
        Script::Super => 0.33,
        Script::Sub => -0.14,
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Mark {
    pub key: i64,
    pub para: i64,
    /// Butir atau nomor daftar, bukan bagian dari isi.
    pub marker: bool,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub indent: f32,
    pub align: TextAlign,
    pub line_spacing: f32,
    pub paragraph_spacing: f32,
    pub char_spacing: f32,
    pub scale: f32,
    pub script: Script,
    pub list: ListKind,
    pub underline: bool,
    pub strike: bool,
    pub top: f32,
    pub angle: f32,
}

fn real(v: f32) -> Object {
    Object::Real(f64::from(v))
}

fn index<T: PartialEq>(all: &[T], value: &T) -> Object {
    Object::Integer(all.iter().position(|v| v == value).unwrap_or(0) as i64)
}

impl Mark {
    pub fn write(self) -> Object {
        Object::Dictionary(dictionary! {
            "K" => Object::Integer(self.key),
            "P" => Object::Integer(self.para),
            "M" => Object::Integer(i64::from(self.marker)),
            "X" => real(self.x),
            "Y" => real(self.y),
            "W" => real(self.width),
            "I" => real(self.indent),
            "A" => index(&ALIGNS, &self.align),
            "LS" => real(self.line_spacing),
            "PS" => real(self.paragraph_spacing),
            "CS" => real(self.char_spacing),
            "HS" => real(self.scale),
            "SC" => index(&SCRIPTS, &self.script),
            "LT" => index(&LISTS, &self.list),
            "UL" => Object::Integer(i64::from(self.underline)),
            "ST" => Object::Integer(i64::from(self.strike)),
            "TP" => real(self.top),
            "R" => real(self.angle),
        })
    }

    pub fn read(d: &Dictionary) -> Option<Self> {
        let int = |k: &[u8]| d.get(k).ok().and_then(|o| o.as_i64().ok());
        let float = |k: &[u8]| d.get(k).ok().and_then(number);
        let at = |k: &[u8]| int(k).and_then(|v| usize::try_from(v).ok());
        Some(Self {
            key: int(b"K")?,
            para: int(b"P")?,
            marker: int(b"M")? != 0,
            x: float(b"X")?,
            y: float(b"Y")?,
            width: float(b"W")?,
            indent: float(b"I")?,
            align: *ALIGNS.get(at(b"A")?)?,
            line_spacing: float(b"LS")?,
            paragraph_spacing: float(b"PS")?,
            char_spacing: float(b"CS")?,
            scale: float(b"HS")?,
            script: *SCRIPTS.get(at(b"SC")?)?,
            list: *LISTS.get(at(b"LT")?)?,
            underline: int(b"UL").unwrap_or(0) != 0,
            strike: int(b"ST").unwrap_or(0) != 0,
            top: float(b"TP").unwrap_or(0.0),
            angle: float(b"R").unwrap_or(0.0),
        })
    }
}
