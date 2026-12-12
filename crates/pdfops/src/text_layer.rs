use std::fmt::Write;
use std::path::Path;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::Error;
use crate::frame::{inherited, Frame};
use crate::{font, pages};

/// Satu baris hasil OCR.
#[derive(Clone, Debug)]
pub struct TextLine {
    /// Teks dalam urutan logis.
    pub text: String,
    /// x, y, lebar, tinggi dalam point, asal kiri-atas halaman seperti tampil.
    pub rect: [f32; 4],
    pub rtl: bool,
}

/// Baris teks untuk satu halaman (dari 0).
#[derive(Clone, Debug)]
pub struct PageLines {
    pub page: usize,
    pub lines: Vec<TextLine>,
}

// Glyph selebar 0,5 em; dasar baris 0,2 em di atas tepi bawah kotak (descent font).
const ADVANCE: f32 = 0.5;
const DESCENT: f32 = 0.2;

/// Menulis `src` ke `dest` dengan lapisan teks tak terlihat yang bisa dicari dan disalin.
/// Halaman yang tidak disebut tidak berubah. Hasil dibaca ulang sebelum menggantikan `dest`.
pub fn add_text(src: &Path, dest: &Path, pages: &[PageLines]) -> Result<(), Error> {
    let mut doc = Document::load(src)?;
    if doc.is_encrypted() {
        return Err(Error::Encrypted);
    }
    let ids: Vec<ObjectId> = doc.get_pages().values().copied().collect();
    let font = font::add(&mut doc)?;
    for page in pages {
        let id = *ids.get(page.page).ok_or(Error::Missing(page.page + 1))?;
        let name = font_name(&doc, id);
        let text = content(Frame::of(&doc, id), &name, &page.lines);
        if !text.is_empty() {
            mount(&mut doc, id, font, &name, text)?;
        }
    }
    pages::write(&mut doc, dest, ids.len())
}

// Satu Tj per baris, mode 3 (tak terlihat), diregangkan ke lebar kotak baris.
fn content(frame: Frame, font: &str, lines: &[TextLine]) -> Vec<u8> {
    let ([ax, ay], [bx, by]) = frame.axes();
    let mut out = String::new();
    for line in lines {
        let chars = visual(&line.text, line.rtl);
        let [x, y, w, h] = line.rect;
        if chars.is_empty() || w <= 0.0 || h <= 0.0 {
            continue;
        }
        let bottom = frame.view_height() - (y + h);
        let [ox, oy] = frame.to_user([x, bottom + DESCENT * h]);
        let stretch = 100.0 * w / (chars.len() as f32 * ADVANCE * h);
        let matrix = [ax, ay, bx, by, ox, oy].map(num).join(" ");
        let _ = writeln!(out, "/{font} {} Tf", num(h));
        let _ = writeln!(out, "{matrix} Tm");
        let _ = writeln!(out, "{} Tz", num(stretch));
        let _ = writeln!(out, "<{}> Tj", hex(&chars));
    }
    if out.is_empty() {
        return Vec::new();
    }
    format!("BT\n3 Tr\n{out}ET\n").into_bytes()
}

// Baris RTL ditulis dalam urutan visual seperti PDF Arab biasa; angka dan Latin tetap kiri-ke-kanan.
fn visual(text: &str, rtl: bool) -> Vec<char> {
    let mut chars: Vec<char> = text.chars().filter(|c| !c.is_control()).collect();
    if rtl {
        chars.reverse();
        let mut i = 0;
        while i < chars.len() {
            let run = chars[i..].iter().take_while(|c| is_ltr(**c)).count();
            chars[i..i + run].reverse();
            i += run.max(1);
        }
    }
    chars
}

fn is_ltr(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

fn hex(chars: &[char]) -> String {
    chars.iter().fold(String::new(), |mut out, &c| {
        let code = u32::from(c);
        let code = if code > 0xFFFF { 0xFFFD } else { code };
        let _ = write!(out, "{code:04X}");
        out
    })
}

fn num(value: f32) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

// Isi asli dibungkus q/Q supaya keadaan grafisnya tidak memengaruhi lapisan teks.
fn mount(
    doc: &mut Document,
    page: ObjectId,
    font: ObjectId,
    name: &str,
    text: Vec<u8>,
) -> Result<(), Error> {
    let mut resources = resources(doc, page);
    let mut fonts = fonts(doc, &resources);
    fonts.set(name, font);
    resources.set("Font", fonts);
    let mut contents = vec![Object::Reference(
        doc.try_add_object(stream(b"q\n".to_vec()))?,
    )];
    contents.extend(old_contents(doc, page));
    let mut tail = b"Q\n".to_vec();
    tail.extend(text);
    contents.push(Object::Reference(doc.try_add_object(stream(tail))?));
    let dict = doc.get_object_mut(page)?.as_dict_mut()?;
    dict.set("Resources", resources);
    dict.set("Contents", contents);
    Ok(())
}

pub(crate) fn stream(content: Vec<u8>) -> Stream {
    let mut stream = Stream::new(Dictionary::new(), content);
    // Gagal kompres berarti stream ditulis apa adanya.
    let _ = stream.compress();
    stream
}

fn old_contents(doc: &Document, page: ObjectId) -> Vec<Object> {
    let Ok(value) = doc.get_dictionary(page).and_then(|d| d.get(b"Contents")) else {
        return Vec::new();
    };
    match value {
        Object::Reference(id) => match doc.get_object(*id) {
            Ok(Object::Array(items)) => items.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Object::Array(items) => items.clone(),
        _ => Vec::new(),
    }
}

// Resources (bisa diwarisi atau dibagi) disalin jadi milik halaman ini.
pub(crate) fn resources(doc: &Document, page: ObjectId) -> Dictionary {
    inherited(doc, page, b"Resources")
        .and_then(|o| o.as_dict().ok())
        .cloned()
        .unwrap_or_else(Dictionary::new)
}

pub(crate) fn fonts(doc: &Document, resources: &Dictionary) -> Dictionary {
    resources
        .get(b"Font")
        .ok()
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_dict().ok())
        .cloned()
        .unwrap_or_else(Dictionary::new)
}

fn font_name(doc: &Document, page: ObjectId) -> String {
    let fonts = fonts(doc, &resources(doc, page));
    (0..)
        .map(|i| format!("OcrText{i}"))
        .find(|name| fonts.get(name.as_bytes()).is_err())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use lopdf::Document;

    use super::{add_text, visual, PageLines, TextLine};
    use crate::testing::sample;

    #[test]
    fn writes_text_layer() {
        let dir = std::env::temp_dir().join("pdfops-text-layer");
        std::fs::create_dir_all(&dir).unwrap();
        let (src, dest) = (dir.join("src.pdf"), dir.join("dest.pdf"));
        sample(&src, 2);
        let line = TextLine {
            text: "abc 12".into(),
            rect: [10.0, 10.0, 60.0, 12.0],
            rtl: false,
        };
        let pages = [PageLines {
            page: 1,
            lines: vec![line],
        }];
        add_text(&src, &dest, &pages).unwrap();
        let doc = Document::load(&dest).unwrap();
        let ids: Vec<_> = doc.get_pages().into_values().collect();
        let page = doc.get_dictionary(ids[1]).unwrap();
        assert_eq!(page.get(b"Contents").unwrap().as_array().unwrap().len(), 3);
        assert!(page.get(b"Resources").is_ok());
    }

    #[test]
    fn keeps_digits_left_to_right() {
        let text: String = visual("رقم 12", true).into_iter().collect();
        assert_eq!(text, "12 مقر");
    }
}
