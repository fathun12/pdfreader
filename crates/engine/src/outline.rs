use pdfium_render::prelude::{PdfBookmark, PdfDocument};

const MAX_DEPTH: u8 = 12;
const MAX_ENTRIES: usize = 5000;

pub struct OutlineEntry {
    pub title: String,
    pub depth: u8,
    /// Halaman tujuan dari 0, atau -1 bila bookmark tidak punya tujuan.
    pub page: i32,
}

pub(crate) fn read(doc: &PdfDocument<'static>) -> Vec<OutlineEntry> {
    let mut entries = Vec::new();
    collect(doc.bookmarks().root(), 0, &mut entries);
    entries
}

// Rekursi manual: iterator bawaan crate tidak memberi kedalaman.
fn collect(first: Option<PdfBookmark<'_>>, depth: u8, out: &mut Vec<OutlineEntry>) {
    let mut node = first;
    while let Some(bookmark) = node {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        out.push(entry(&bookmark, depth));
        if depth < MAX_DEPTH {
            collect(bookmark.first_child(), depth + 1, out);
        }
        node = bookmark.next_sibling();
    }
}

fn entry(bookmark: &PdfBookmark<'_>, depth: u8) -> OutlineEntry {
    let page = bookmark
        .destination()
        .and_then(|d| d.page_index().ok())
        .map_or(-1, i32::from);
    OutlineEntry {
        title: bookmark
            .title()
            .map(|t| t.trim().to_string())
            .unwrap_or_default(),
        depth,
        page,
    }
}
