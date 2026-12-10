use pdfium_render::prelude::{PdfDocument, PdfSearchOptions};

use crate::document::Document;
use crate::error::Error;

const MAX_HITS: usize = 1000;
const CONTEXT: usize = 40;

pub struct Hit {
    pub page: i32,
    /// left, bottom, right, top dalam point, asal kiri-bawah (ruang koordinat PDF).
    pub rect: [f32; 4],
    pub snippet: String,
}

/// Pencarian yang berjalan satu halaman per langkah, supaya bisa disela perintah lain.
pub(crate) struct Job {
    query: String,
    next: i32,
    found: usize,
}

impl Job {
    pub(crate) fn new(query: String) -> Self {
        Self {
            query,
            next: 0,
            found: 0,
        }
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Mencari satu halaman. `None` bila semua halaman sudah selesai.
    pub(crate) fn step(&mut self, doc: &Document) -> Option<Vec<Hit>> {
        if self.next >= doc.page_count() || self.found >= MAX_HITS {
            return None;
        }
        let hits = doc.search_page(self.next, &self.query).unwrap_or_default();
        self.next += 1;
        self.found += hits.len();
        Some(hits)
    }
}

pub(crate) fn page_hits(
    doc: &PdfDocument<'static>,
    index: i32,
    query: &str,
) -> Result<Vec<Hit>, Error> {
    let page = doc.pages().get(index)?;
    let text = page.text()?;
    let search = text.search(query, &PdfSearchOptions::new())?;
    let mut rects = Vec::new();
    while let Some(segments) = search.find_next() {
        if let Ok(first) = segments.first() {
            let b = first.bounds();
            rects.push([
                b.left().value,
                b.bottom().value,
                b.right().value,
                b.top().value,
            ]);
        }
    }
    if rects.is_empty() {
        return Ok(Vec::new());
    }
    let all = text.all();
    Ok(rects
        .into_iter()
        .enumerate()
        .map(|(n, rect)| Hit {
            page: index,
            rect,
            snippet: snippet(&all, query, n),
        })
        .collect())
}

// Cuplikan diambil dari kemunculan ke-n kata di teks halaman. Ini perkiraan:
// pdfium tidak memberi indeks karakter hasil lewat crate ini.
fn snippet(all: &str, query: &str, nth: usize) -> String {
    let chars: Vec<char> = all
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let hay: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
    let needle: Vec<char> = query.chars().map(fold).collect();
    let Some(at) = nth_match(&hay, &needle, nth) else {
        return String::new();
    };
    let from = at.saturating_sub(CONTEXT);
    let to = (at + needle.len() + CONTEXT).min(chars.len());
    let text: String = chars[from..to].iter().collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn nth_match(hay: &[char], needle: &[char], nth: usize) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    let (mut found, mut i) = (0, 0);
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == *needle {
            if found == nth {
                return Some(i);
            }
            found += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    None
}
