use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;

use crate::text::xml;
use crate::zip::ZipWriter;
use crate::{Error, Line, Page};

const MAX_ROWS: u32 = 1_048_576;
const MAX_COLS: usize = 16_384;
// Sel yang tepi kirinya berselisih kurang dari ini (point) dianggap satu kolom.
const SAME_COLUMN: f32 = 6.0;

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;

const BOOK: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><bookViews><workbookView/></bookViews><sheets><sheet name="Teks" sheetId="1" r:id="rId1"/></sheets></workbook>"#;

const BOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

pub fn write_xlsx(pages: &[Page], out: impl Write) -> Result<(), Error> {
    let mut zip = ZipWriter::new(out);
    zip.add("[Content_Types].xml", TYPES.as_bytes(), true)?;
    zip.add("_rels/.rels", RELS.as_bytes(), true)?;
    zip.add("xl/workbook.xml", BOOK.as_bytes(), true)?;
    zip.add("xl/_rels/workbook.xml.rels", BOOK_RELS.as_bytes(), true)?;
    zip.add("xl/worksheets/sheet1.xml", sheet(pages)?.as_bytes(), true)?;
    zip.finish()
}

// Satu baris per baris teks, satu baris kosong antar halaman. Kolom hanya tebakan.
fn sheet(pages: &[Page]) -> Result<String, Error> {
    let (total, rtl) = pages
        .iter()
        .flat_map(|p| p.lines.iter())
        .fold((0_usize, 0_usize), |(all, right), l| {
            (all + 1, right + usize::from(l.rtl))
        });
    let mirror = rtl * 2 > total;
    let mut rows = String::new();
    let mut number: u32 = 0;
    for (index, page) in pages.iter().enumerate() {
        if index > 0 {
            number += 1;
        }
        let anchors = column_anchors(page);
        for line in &page.lines {
            let cells = line_cells(line, &anchors, mirror);
            if cells.is_empty() {
                continue;
            }
            number += 1;
            if number > MAX_ROWS {
                return Err(Error::TooBig);
            }
            rows.push_str(&row(number, &cells));
        }
    }
    let view = if mirror {
        r#"<sheetViews><sheetView rightToLeft="1" workbookViewId="0"/></sheetViews>"#
    } else {
        ""
    };
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{view}<sheetData>{rows}</sheetData></worksheet>"#
    ))
}

fn column_anchors(page: &Page) -> Vec<f32> {
    let mut xs: Vec<f32> = page
        .lines
        .iter()
        .flat_map(|l| l.cells.iter().map(|c| c.x))
        .collect();
    xs.sort_by(f32::total_cmp);
    let mut anchors: Vec<f32> = Vec::new();
    for x in xs {
        if anchors.last().is_none_or(|&last| x - last > SAME_COLUMN) {
            anchors.push(x);
        }
    }
    anchors
}

// Halaman RTL dicerminkan: kolom paling kanan di PDF menjadi kolom A di sheet kanan-ke-kiri.
fn line_cells(line: &Line, anchors: &[f32], mirror: bool) -> BTreeMap<usize, String> {
    let last = anchors.len().saturating_sub(1);
    let mut cells: BTreeMap<usize, String> = BTreeMap::new();
    for cell in &line.cells {
        let text = cell.text.trim();
        if text.is_empty() {
            continue;
        }
        let mut col = anchors
            .partition_point(|&a| a <= cell.x)
            .saturating_sub(1)
            .min(last);
        if mirror {
            col = last - col;
        }
        cells
            .entry(col.min(MAX_COLS - 1))
            .and_modify(|t| {
                t.push(' ');
                t.push_str(text);
            })
            .or_insert_with(|| text.to_string());
    }
    cells
}

fn row(number: u32, cells: &BTreeMap<usize, String>) -> String {
    let mut out = format!(r#"<row r="{number}">"#);
    for (&col, text) in cells {
        let name = col_name(col);
        let _ = write!(
            out,
            r#"<c r="{name}{number}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
            xml(text)
        );
    }
    out.push_str("</row>");
    out
}

fn col_name(mut n: usize) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    letters.iter().rev().map(|&b| char::from(b)).collect()
}

#[cfg(test)]
mod tests {
    use super::col_name;

    #[test]
    fn column_letters() {
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(25), "Z");
        assert_eq!(col_name(26), "AA");
        assert_eq!(col_name(701), "ZZ");
        assert_eq!(col_name(702), "AAA");
    }
}
