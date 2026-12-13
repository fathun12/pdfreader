use std::collections::HashMap;

use lopdf::{Dictionary, Document, Encoding, Object};

use crate::cmap;
use crate::fonts::InstalledFonts;
use crate::model::FontStatus;
use crate::obj::{dict_at, key, number, number_at, resolve};

pub(crate) struct Font<'a> {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub status: FontStatus,
    pub two_byte: bool,
    pub ascent: f32,
    pub descent: f32,
    widths: HashMap<u32, f32>,
    fallback: f32,
    encoding: Option<Encoding<'a>>,
    to_unicode: HashMap<u32, String>,
}

impl<'a> Font<'a> {
    pub fn load(doc: &'a Document, dict: &'a Dictionary, installed: &InstalledFonts) -> Self {
        let subtype = key(doc, dict, b"Subtype").and_then(|o| o.as_name().ok());
        let two_byte = subtype == Some(b"Type0".as_slice());
        let owner = if two_byte {
            key(doc, dict, b"DescendantFonts")
                .and_then(|o| o.as_array().ok()?.first())
                .and_then(|o| resolve(doc, o)?.as_dict().ok())
                .unwrap_or(dict)
        } else {
            dict
        };
        let descriptor = dict_at(doc, owner, b"FontDescriptor");
        let metric = |name: &[u8]| descriptor.and_then(|d| number_at(doc, d, name));
        let embedded = descriptor.is_some_and(|d| {
            [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
                .iter()
                .any(|k| d.get(k).is_ok())
        });
        let base = key(doc, dict, b"BaseFont")
            .and_then(|o| o.as_name().ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_default();
        let mut family = without_subset(&base).to_string();
        let lower = family.to_lowercase();
        let type3 = subtype == Some(b"Type3".as_slice());
        let stand_in = if type3 || installed.has(&family) {
            None
        } else {
            installed.stand_in(&family)
        };
        let status = if type3 {
            FontStatus::Missing
        } else if installed.has(&family) || stand_in.is_some() {
            FontStatus::Installed
        } else if embedded {
            FontStatus::EmbeddedOnly
        } else {
            FontStatus::Missing
        };
        if let Some(name) = stand_in {
            family = name;
        }
        let (widths, fallback) = if two_byte {
            let fallback = number_at(doc, owner, b"DW").unwrap_or(1000.0);
            (cid_widths(doc, owner), fallback)
        } else {
            let fallback = metric(b"MissingWidth").filter(|w| *w > 0.0);
            (simple_widths(doc, dict), fallback.unwrap_or(500.0))
        };
        Self {
            bold: lower.contains("bold"),
            italic: lower.contains("italic") || lower.contains("oblique"),
            family,
            status,
            two_byte,
            ascent: metric(b"Ascent").filter(|v| *v > 0.0).unwrap_or(800.0) / 1000.0,
            descent: metric(b"Descent").filter(|v| *v < 0.0).unwrap_or(-200.0) / 1000.0,
            widths,
            fallback,
            encoding: dict.get_font_encoding(doc).ok(),
            to_unicode: unicode_map(doc, dict, two_byte),
        }
    }

    /// Lebar glyph dalam satuan teks (1 = ukuran huruf).
    pub fn width(&self, code: u32) -> f32 {
        self.widths.get(&code).copied().unwrap_or(self.fallback) / 1000.0
    }

    pub fn codes<'b>(&self, bytes: &'b [u8]) -> impl Iterator<Item = u32> + 'b {
        bytes
            .chunks(if self.two_byte { 2 } else { 1 })
            .map(|c| c.iter().fold(0, |n, &b| (n << 8) | u32::from(b)))
    }

    pub fn pieces(&self, bytes: &[u8]) -> Vec<String> {
        if self.two_byte && !self.to_unicode.is_empty() {
            return self
                .codes(bytes)
                .map(|c| {
                    let found = self.to_unicode.get(&c);
                    found.cloned().unwrap_or_else(|| "\u{FFFD}".into())
                })
                .collect();
        }
        self.decode(bytes).chars().map(String::from).collect()
    }

    pub fn decode(&self, bytes: &[u8]) -> String {
        if self.two_byte && !self.to_unicode.is_empty() {
            return self
                .codes(bytes)
                .map(|c| self.to_unicode.get(&c).map_or("\u{FFFD}", String::as_str))
                .collect();
        }
        let decoded = self
            .encoding
            .as_ref()
            .and_then(|e| e.bytes_to_string(bytes).ok());
        decoded.unwrap_or_else(|| {
            if self.two_byte {
                "\u{FFFD}".repeat(bytes.len() / 2)
            } else {
                bytes.iter().map(|&b| char::from(b)).collect()
            }
        })
    }
}

/// ToUnicode font dua-byte: satu-satunya cara membaca teks Identity-H.
fn unicode_map(doc: &Document, dict: &Dictionary, two_byte: bool) -> HashMap<u32, String> {
    if !two_byte {
        return HashMap::new();
    }
    key(doc, dict, b"ToUnicode")
        .and_then(|o| o.as_stream().ok())
        .and_then(|s| s.get_plain_content().ok())
        .map(|data| cmap::parse(&data))
        .unwrap_or_default()
}

fn without_subset(name: &str) -> &str {
    match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
        _ => name,
    }
}

fn array<'a>(doc: &'a Document, dict: &'a Dictionary, name: &[u8]) -> &'a [Object] {
    key(doc, dict, name)
        .and_then(|o| o.as_array().ok())
        .map_or(&[], Vec::as_slice)
}

fn value(doc: &Document, object: &Object) -> Option<f32> {
    resolve(doc, object).and_then(number)
}

fn simple_widths(doc: &Document, dict: &Dictionary) -> HashMap<u32, f32> {
    let first = number_at(doc, dict, b"FirstChar").unwrap_or(0.0) as u32;
    array(doc, dict, b"Widths")
        .iter()
        .zip(first..)
        .filter_map(|(w, code)| Some((code, value(doc, w)?)))
        .collect()
}

/// Array /W: `c [w1 w2 ...]` atau `awal akhir w`.
fn cid_widths(doc: &Document, dict: &Dictionary) -> HashMap<u32, f32> {
    let items = array(doc, dict, b"W");
    let mut widths = HashMap::new();
    let mut i = 0;
    while i + 1 < items.len() {
        let Some(first) = value(doc, &items[i]).map(|v| v as u32) else {
            break;
        };
        if let Some(list) = resolve(doc, &items[i + 1]).and_then(|o| o.as_array().ok()) {
            for (w, code) in list.iter().zip(first..) {
                if let Some(w) = value(doc, w) {
                    widths.insert(code, w);
                }
            }
            i += 2;
        } else {
            let last = value(doc, &items[i + 1]).map(|v| v as u32);
            let width = items.get(i + 2).and_then(|o| value(doc, o));
            let (Some(last), Some(width)) = (last, width) else {
                break;
            };
            widths.extend((first..=last.min(first.saturating_add(65535))).map(|c| (c, width)));
            i += 3;
        }
    }
    widths
}
