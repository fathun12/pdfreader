//! PPTX: satu slide per halaman, isinya gambar halaman. Berkas ditulis bertahap
//! supaya ratusan gambar tidak menumpuk di memori.

use std::fmt::Write as _;
use std::io::Write;

use crate::zip::ZipWriter;
use crate::Error;

const EMU: f64 = 12_700.0;
// Batas PowerPoint: 56 inci per sisi.
const MAX_EMU: f64 = 51_206_400.0;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const GROUP: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;

const THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2><a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2><a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4><a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6><a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#;

pub struct Deck<W: Write> {
    zip: ZipWriter<W>,
    slides: usize,
    size: Option<(i64, i64)>,
}

impl<W: Write> Deck<W> {
    pub fn new(out: W) -> Self {
        Self {
            zip: ZipWriter::new(out),
            slides: 0,
            size: None,
        }
    }

    /// Menambah satu slide berisi gambar JPEG halaman (ukuran halaman dalam point).
    /// Ukuran slide mengikuti halaman pertama; halaman lain dimuat di tengah.
    pub fn add(&mut self, width: f32, height: f32, jpeg: &[u8]) -> Result<(), Error> {
        if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
            return Err(Error::Size);
        }
        let (page_w, page_h) = (f64::from(width) * EMU, f64::from(height) * EMU);
        let (slide_w, slide_h) = self.size.unwrap_or_else(|| first_size(page_w, page_h));
        self.size = Some((slide_w, slide_h));
        let fit = (slide_w as f64 / page_w).min(slide_h as f64 / page_h);
        let (w, h) = ((page_w * fit).round() as i64, (page_h * fit).round() as i64);
        let rect = ((slide_w - w) / 2, (slide_h - h) / 2, w, h);
        self.slides += 1;
        let n = self.slides;
        self.zip
            .add(&format!("ppt/media/image{n}.jpg"), jpeg, false)?;
        let slide_xml = slide(n, rect);
        self.zip.add(
            &format!("ppt/slides/slide{n}.xml"),
            slide_xml.as_bytes(),
            true,
        )?;
        let rels = slide_rels(n);
        self.zip.add(
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            rels.as_bytes(),
            true,
        )?;
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), Error> {
        let size = self.size.ok_or(Error::Empty)?;
        let count = self.slides;
        let parts: Vec<(&str, String)> = vec![
            ("[Content_Types].xml", types(count)),
            ("_rels/.rels", root_rels()),
            ("ppt/presentation.xml", presentation(count, size)),
            ("ppt/_rels/presentation.xml.rels", presentation_rels(count)),
            ("ppt/slideMasters/slideMaster1.xml", master()),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                master_rels(),
            ),
            ("ppt/slideLayouts/slideLayout1.xml", layout()),
            (
                "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
                layout_rels(),
            ),
            ("ppt/theme/theme1.xml", THEME.to_string()),
        ];
        for (name, body) in &parts {
            self.zip.add(name, body.as_bytes(), true)?;
        }
        self.zip.finish()
    }
}

fn first_size(page_w: f64, page_h: f64) -> (i64, i64) {
    let k = (MAX_EMU / page_w.max(page_h)).min(1.0);
    ((page_w * k).round() as i64, (page_h * k).round() as i64)
}

fn types(count: usize) -> String {
    let mut out = format!(
        r#"{HEADER}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="jpg" ContentType="image/jpeg"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#
    );
    for n in 1..=count {
        let _ = write!(
            out,
            r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
        );
    }
    out.push_str("</Types>");
    out
}

fn root_rels() -> String {
    format!(
        r#"{HEADER}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#
    )
}

fn presentation(count: usize, (width, height): (i64, i64)) -> String {
    let mut ids = String::new();
    for n in 1..=count {
        let id = 255 + n;
        let rid = n + 1;
        let _ = write!(ids, r#"<p:sldId id="{id}" r:id="rId{rid}"/>"#);
    }
    format!(
        r#"{HEADER}<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{width}" cy="{height}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
    )
}

fn presentation_rels(count: usize) -> String {
    let mut out = format!(
        r#"{HEADER}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#
    );
    for n in 1..=count {
        let id = n + 1;
        let _ = write!(
            out,
            r#"<Relationship Id="rId{id}" Type="{REL}/slide" Target="slides/slide{n}.xml"/>"#
        );
    }
    let theme = count + 2;
    let _ = write!(
        out,
        r#"<Relationship Id="rId{theme}" Type="{REL}/theme" Target="theme/theme1.xml"/></Relationships>"#
    );
    out
}

fn master() -> String {
    format!(
        r#"{HEADER}<p:sldMaster {NS}><p:cSld><p:spTree>{GROUP}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
    )
}

fn master_rels() -> String {
    format!(
        r#"{HEADER}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}/theme" Target="../theme/theme1.xml"/></Relationships>"#
    )
}

fn layout() -> String {
    format!(
        r#"{HEADER}<p:sldLayout {NS} type="blank" preserve="1"><p:cSld name="Kosong"><p:spTree>{GROUP}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#
    )
}

fn layout_rels() -> String {
    format!(
        r#"{HEADER}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#
    )
}

fn slide(n: usize, (x, y, w, h): (i64, i64, i64, i64)) -> String {
    format!(
        r#"{HEADER}<p:sld {NS}><p:cSld><p:spTree>{GROUP}<p:pic><p:nvPicPr><p:cNvPr id="2" name="Halaman {n}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
    )
}

fn slide_rels(n: usize) -> String {
    format!(
        r#"{HEADER}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}/image" Target="../media/image{n}.jpg"/></Relationships>"#
    )
}
