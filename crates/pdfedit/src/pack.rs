use std::collections::BTreeMap;

use lopdf::{Document, ObjectId};
use ttf_parser::{Face, Tag};

use crate::embed::{embed, tag};
use crate::error::Error;
use crate::fonts::InstalledFonts;
use crate::layout::{layout, Flow, Line};
use crate::model::{Span, TextBlock};

struct Pack {
    data: Vec<u8>,
    index: u32,
    used: BTreeMap<u16, char>,
    name: String,
}

/// Font terpasang yang dipakai penulisan ini, per keluarga.
#[derive(Default)]
pub(crate) struct Packs {
    map: BTreeMap<String, Pack>,
}

fn font_error(e: ttf_parser::FaceParsingError) -> Error {
    Error::Font(e.to_string())
}

/// Izin embed dari OS/2 fsType: hanya "installable" dan "editable"; tanpa larangan subset.
fn embeddable(face: &Face) -> bool {
    let fs = face
        .raw_face()
        .table(Tag::from_bytes(b"OS/2"))
        .and_then(|t| t.get(8..10))
        .map(|b| u16::from_be_bytes([b[0], b[1]]));
    fs.is_none_or(|v| matches!(v & 0x000F, 0 | 8) && v & 0x0100 == 0)
}

impl Packs {
    /// Data font dipertahankan; daftar huruf terpakai dikosongkan.
    pub fn reset(&mut self) {
        for pack in self.map.values_mut() {
            pack.used.clear();
            pack.name.clear();
        }
    }

    fn load(&mut self, installed: &InstalledFonts, family: &str) -> Result<(), Error> {
        if self.map.contains_key(family) {
            return Ok(());
        }
        let file = installed.file(family).ok_or_else(|| {
            Error::Locked(format!(
                "font {family} tidak terpasang di komputer: teks tidak bisa diedit"
            ))
        })?;
        let data = std::fs::read(&file.path).map_err(|e| Error::Io(e.to_string()))?;
        {
            let face = Face::parse(&data, file.index).map_err(font_error)?;
            if !embeddable(&face) {
                return Err(Error::EmbedDenied(family.into()));
            }
            if face.raw_face().table(Tag::from_bytes(b"glyf")).is_none() {
                return Err(Error::Unsupported(format!(
                    "font {family} bukan TrueType (CFF) belum bisa ditanam"
                )));
            }
        }
        self.map.insert(
            family.into(),
            Pack {
                data,
                index: file.index,
                used: BTreeMap::new(),
                name: String::new(),
            },
        );
        Ok(())
    }

    fn face(&self, family: &str) -> Result<Face<'_>, Error> {
        let pack = self.map.get(family).ok_or(Error::Missing)?;
        Face::parse(&pack.data, pack.index).map_err(font_error)
    }

    pub fn lay(
        &mut self,
        installed: &InstalledFonts,
        text: &TextBlock,
        flow: &Flow,
    ) -> Result<Vec<Line>, Error> {
        for span in &text.spans {
            self.load(installed, &span.style.font_family)?;
        }
        let lines = {
            let faces = text
                .spans
                .iter()
                .map(|s| self.face(&s.style.font_family))
                .collect::<Result<Vec<_>, _>>()?;
            layout(&text.content, &text.spans, flow, |i, ch| {
                let face = faces.get(i)?;
                let gid = face.glyph_index(ch)?;
                let advance = face.glyph_hor_advance(gid)?;
                Some((gid.0, f32::from(advance) / f32::from(face.units_per_em())))
            })
            .map_err(Error::NoGlyph)?
        };
        for glyph in lines.iter().flat_map(|l| l.glyphs.iter().chain(&l.marker)) {
            let family = text.spans.get(glyph.span).map(|s| &s.style.font_family);
            if let Some(pack) = family.and_then(|f| self.map.get_mut(f)) {
                pack.used.insert(glyph.gid, glyph.ch);
            }
        }
        Ok(lines)
    }

    /// Menanam semua font yang terpakai; hasilnya nama sumber daya dan objek font.
    pub fn embed(&mut self, doc: &mut Document) -> Result<Vec<(Vec<u8>, ObjectId)>, Error> {
        let mut out = Vec::new();
        for (family, pack) in &mut self.map {
            if pack.used.is_empty() {
                continue;
            }
            let id = {
                let face = Face::parse(&pack.data, pack.index).map_err(font_error)?;
                embed(doc, &face, family, &pack.used)?
            };
            pack.name = format!("FE{}", tag(family, &pack.used));
            out.push((pack.name.clone().into_bytes(), id));
        }
        Ok(out)
    }

    pub fn names(&self, spans: &[Span]) -> Vec<Vec<u8>> {
        spans
            .iter()
            .map(|s| {
                let pack = self.map.get(&s.style.font_family);
                pack.map(|p| p.name.clone().into_bytes())
                    .unwrap_or_default()
            })
            .collect()
    }
}
