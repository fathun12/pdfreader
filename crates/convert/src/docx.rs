use std::io::Write;

use crate::text::{paragraphs, twips, xml, Para};
use crate::zip::ZipWriter;
use crate::{Error, Page};

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

pub fn write_docx(pages: &[Page], out: impl Write) -> Result<(), Error> {
    let mut zip = ZipWriter::new(out);
    zip.add("[Content_Types].xml", TYPES.as_bytes(), true)?;
    zip.add("_rels/.rels", RELS.as_bytes(), true)?;
    zip.add("word/document.xml", document(pages).as_bytes(), true)?;
    zip.finish()
}

// Ukuran kertas mengikuti halaman pertama; Word hanya mengenal satu ukuran di sini.
fn document(pages: &[Page]) -> String {
    let (width, height) = pages
        .first()
        .map_or((612.0, 792.0), |p| (p.width, p.height));
    let (w, h) = (twips(width), twips(height));
    let mut body = String::new();
    for (index, page) in pages.iter().enumerate() {
        let paras = paragraphs(page);
        if paras.is_empty() && index > 0 {
            body.push_str("<w:p><w:pPr><w:pageBreakBefore/></w:pPr></w:p>");
        }
        for (n, para) in paras.iter().enumerate() {
            body.push_str(&paragraph(para, index > 0 && n == 0));
        }
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="{w}" w:h="{h}"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="567" w:footer="567" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    )
}

fn paragraph(para: &Para, page_break: bool) -> String {
    let mut props = String::new();
    if page_break {
        props.push_str("<w:pageBreakBefore/>");
    }
    if para.rtl {
        props.push_str("<w:bidi/>");
    }
    let run = if para.rtl {
        "<w:rPr><w:rtl/></w:rPr>"
    } else {
        ""
    };
    format!(
        r#"<w:p><w:pPr>{props}</w:pPr><w:r>{run}<w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
        xml(&para.text)
    )
}
