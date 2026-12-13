use std::collections::BTreeMap;
use std::path::Path;

use lopdf::{Document, ObjectId};

use crate::blocks;
use crate::bridge::PageSource;
use crate::coords::Frame;
use crate::decor::{take, DecorMap};
use crate::error::{pdf, Error};
use crate::fonts::InstalledFonts;
use crate::model::PdfPageModel;
use crate::obj::{inherited, number, resolve};
use crate::scan::ScanPage;
use crate::show::Graphics;
use crate::walk::Walker;

pub struct PdfFile {
    pub(crate) doc: Document,
    pub(crate) fonts: InstalledFonts,
    pub(crate) decor: DecorMap,
    pub(crate) scans: BTreeMap<usize, ScanPage>,
}

impl PdfFile {
    pub fn open(path: &Path, fonts: InstalledFonts) -> Result<Self, Error> {
        Ok(Self::new(load(path)?, fonts))
    }

    /// Memuat ulang dokumen tanpa memindai font lagi.
    pub fn reload(&mut self, path: &Path) -> Result<(), Error> {
        let mut doc = load(path)?;
        self.decor = take(&mut doc);
        self.doc = doc;
        Ok(())
    }

    pub fn new(mut doc: Document, fonts: InstalledFonts) -> Self {
        let decor = take(&mut doc);
        Self {
            doc,
            fonts,
            decor,
            scans: BTreeMap::new(),
        }
    }

    pub fn fonts(&self) -> &InstalledFonts {
        &self.fonts
    }

    pub fn decor(&self) -> &DecorMap {
        &self.decor
    }

    pub fn page_count(&self) -> usize {
        self.doc.get_pages().len()
    }

    fn walk(&self, id: ObjectId) -> Result<Walker<'_, '_>, Error> {
        let doc = &self.doc;
        let resources = inherited(doc, id, b"Resources").and_then(|o| o.as_dict().ok());
        let mut walker = Walker {
            doc,
            installed: &self.fonts,
            runs: Vec::new(),
            hidden: false,
        };
        let content = doc.get_page_content(id);
        walker.walk(&content, resources, Graphics::new(), None, 0)?;
        Ok(walker)
    }

    pub(crate) fn hidden_text(&self, id: ObjectId) -> Result<bool, Error> {
        Ok(self.walk(id)?.hidden)
    }
}

fn load(path: &Path) -> Result<Document, Error> {
    let doc = Document::load(path).map_err(pdf)?;
    if doc.trailer.get(b"Encrypt").is_ok() {
        return Err(Error::Encrypted);
    }
    if crate::sign::signed(&doc) {
        return Err(Error::Signed);
    }
    Ok(doc)
}

fn box_of(doc: &Document, id: ObjectId, name: &[u8]) -> Option<[f32; 4]> {
    let array = inherited(doc, id, name)?.as_array().ok()?;
    let values: Vec<f32> = array
        .iter()
        .filter_map(|o| resolve(doc, o).and_then(number))
        .collect();
    values.try_into().ok()
}

fn framed(doc: &Document, id: ObjectId, area: Option<[f32; 4]>) -> Frame {
    let rotate = inherited(doc, id, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    Frame::new(area.unwrap_or([0.0, 0.0, 612.0, 792.0]), rotate)
}

pub(crate) fn frame_of(doc: &Document, id: ObjectId) -> Frame {
    let area = box_of(doc, id, b"CropBox").or_else(|| box_of(doc, id, b"MediaBox"));
    framed(doc, id, area)
}

pub(crate) fn full_frame(doc: &Document, id: ObjectId) -> Frame {
    framed(doc, id, box_of(doc, id, b"MediaBox"))
}

impl PageSource for PdfFile {
    fn page(&self, index: usize) -> Result<PdfPageModel, Error> {
        let doc = &self.doc;
        let missing = Error::NoPage(index);
        let page_no = u32::try_from(index + 1).map_err(|_| Error::NoPage(index))?;
        let id = *doc.get_pages().get(&page_no).ok_or(missing)?;
        let mut objects = blocks::build(self.walk(id)?.runs);
        crate::image::append(doc, id, &mut objects)?;
        crate::vector::append(doc, id, &mut objects)?;
        crate::link::append(doc, id, &mut objects);
        if let Some(scan) = self.scans.get(&index) {
            objects.extend(scan.objects.iter().cloned());
        }
        Ok(PdfPageModel {
            page_index: index,
            frame: frame_of(doc, id),
            objects,
        })
    }
}
