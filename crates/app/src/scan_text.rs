use engine::{Glyph, Hit, PageText};
use ocr::{Lang, Page};

const CONTEXT: usize = 40;

/// OCR hanya memberi kotak per baris, jadi huruf dibagi rata di kotak itu.
/// Baris RTL dibaca dari tepi kanan.
fn cell([x, y, w, h]: [f32; 4], index: usize, count: usize, rtl: bool) -> [f32; 4] {
    let step = w / count.max(1) as f32;
    let offset = if rtl {
        w - (index + 1) as f32 * step
    } else {
        index as f32 * step
    };
    [x + offset, y, step, h]
}

fn letters(text: &str) -> Vec<char> {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Hasil OCR sebagai teks halaman: dipakai seleksi, salin, dan anotasi seperti PDF bertext.
pub fn page_text(lang: Lang, page: &Page) -> PageText {
    let rtl = lang == Lang::Arabic;
    let mut glyphs = Vec::new();
    let mut lines = Vec::new();
    for line in &page.lines {
        let chars = letters(&line.text);
        let start = glyphs.len();
        for (i, &ch) in chars.iter().enumerate() {
            let rect = cell(line.rect, i, chars.len(), rtl);
            glyphs.push(Glyph { ch, rect });
        }
        if glyphs.len() > start {
            lines.push(start..glyphs.len());
        }
    }
    PageText { glyphs, lines }
}

/// Hasil cari di satu halaman OCR (per baris), dalam format hasil pdfium:
/// kotak [kiri, bawah, kanan, atas] di ruang PDF.
pub fn hits(lang: Lang, index: usize, height: f32, page: &Page, query: &str) -> Vec<Hit> {
    let needle: Vec<char> = query.chars().map(fold).collect();
    let mut found = Vec::new();
    if needle.is_empty() {
        return found;
    }
    let rtl = lang == Lang::Arabic;
    for line in &page.lines {
        let chars = letters(&line.text);
        let hay: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
        let mut at = 0;
        while at + needle.len() <= hay.len() {
            if hay[at..at + needle.len()] != needle[..] {
                at += 1;
                continue;
            }
            let first = cell(line.rect, at, chars.len(), rtl);
            let last = cell(line.rect, at + needle.len() - 1, chars.len(), rtl);
            let left = first[0].min(last[0]);
            let right = (first[0] + first[2]).max(last[0] + last[2]);
            let [_, y, _, h] = line.rect;
            found.push(Hit {
                page: index as i32,
                rect: [left, height - (y + h), right, height - y],
                snippet: snippet(&chars, at, needle.len()),
            });
            at += needle.len();
        }
    }
    found
}

fn snippet(chars: &[char], at: usize, len: usize) -> String {
    let from = at.saturating_sub(CONTEXT);
    let to = (at + len + CONTEXT).min(chars.len());
    let text: String = chars[from..to].iter().collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
