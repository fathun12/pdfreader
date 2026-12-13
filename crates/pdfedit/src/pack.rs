use std::collections::BTreeMap;

use lopdf::{Document, ObjectId};
use rustybuzz::{Direction, Feature, UnicodeBuffer};
use ttf_parser::{Face, GlyphId, Tag};

use crate::embed::{embed, tag};
use crate::error::Error;
use crate::fonts::InstalledFonts;
use crate::layout::{layout, Flow, Line, Shaped};
use crate::model::{Span, TextBlock};

const PLAIN: [&[u8; 4]; 3] = [b"kern", b"liga", b"clig"];

struct Pack {
    data: Vec<u8>,
    index: u32,
    used: BTreeMap<u16, String>,
    name: String,
}

#[derive(Default)]
pub(crate) struct Packs {
    map: BTreeMap<String, Pack>,
}

fn font_error(e: ttf_parser::FaceParsingError) -> Error {
    Error::Font(e.to_string())
}

fn embeddable(face: &Face) -> bool {
    let fs = face
        .raw_face()
        .table(Tag::from_bytes(b"OS/2"))
        .and_then(|t| t.get(8..10))
        .map(|b| u16::from_be_bytes([b[0], b[1]]));
    fs.is_none_or(|v| matches!(v & 0x000F, 0 | 8) && v & 0x0100 == 0)
}

fn shape_run(
    plain: &Face,
    shaper: &rustybuzz::Face,
    run: &str,
    rtl: bool,
) -> Result<Vec<Shaped>, char> {
    let upem = f32::from(plain.units_per_em()).max(1.0);
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(run);
    buffer.set_direction(if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    });
    buffer.guess_segment_properties();
    let features: Vec<Feature> = if rtl {
        Vec::new()
    } else {
        PLAIN
            .iter()
            .map(|t| Feature::new(Tag::from_bytes(t), 0, ..))
            .collect()
    };
    let out = rustybuzz::shape(shaper, &features, buffer);
    let starts: Vec<usize> = run.char_indices().map(|(b, _)| b).collect();
    out.glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(info, pos)| {
            let at = starts.partition_point(|&b| b < info.cluster as usize);
            let gid = u16::try_from(info.glyph_id).unwrap_or(0);
            if gid == 0 {
                return Err(run.chars().nth(at).unwrap_or('\u{FFFD}'));
            }
            let advance = plain.glyph_hor_advance(GlyphId(gid)).map_or(0.0, f32::from);
            Ok(Shaped {
                gid,
                em: advance / upem,
                adv: pos.x_advance as f32 / upem,
                dx: pos.x_offset as f32 / upem,
                dy: pos.y_offset as f32 / upem,
                at,
            })
        })
        .collect()
}

impl Packs {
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

    fn shaper(&self, family: &str) -> Result<(Face<'_>, rustybuzz::Face<'_>), Error> {
        let pack = self.map.get(family).ok_or(Error::Missing)?;
        let plain = Face::parse(&pack.data, pack.index).map_err(font_error)?;
        let shaper = rustybuzz::Face::from_slice(&pack.data, pack.index)
            .ok_or_else(|| Error::Font("font tidak bisa dibentuk".into()))?;
        Ok((plain, shaper))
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
            let mut names: Vec<&str> = Vec::new();
            let mut faces = Vec::new();
            let mut slots = Vec::new();
            for span in &text.spans {
                let family = span.style.font_family.as_str();
                let at = match names.iter().position(|n| *n == family) {
                    Some(at) => at,
                    None => {
                        faces.push(self.shaper(family)?);
                        names.push(family);
                        faces.len() - 1
                    }
                };
                slots.push(at);
            }
            layout(&text.content, &text.spans, flow, |i, run, rtl| match slots
                .get(i)
                .and_then(|&k| faces.get(k))
            {
                Some((plain, shaper)) => shape_run(plain, shaper, run, rtl),
                None => Err(run.chars().next().unwrap_or(' ')),
            })
            .map_err(Error::NoGlyph)?
        };
        for glyph in lines.iter().flat_map(|l| l.glyphs.iter().chain(&l.marker)) {
            let family = text.spans.get(glyph.span).map(|s| &s.style.font_family);
            if let Some(pack) = family.and_then(|f| self.map.get_mut(f)) {
                let entry = pack.used.entry(glyph.gid).or_default();
                if entry.is_empty() {
                    entry.clone_from(&glyph.text);
                }
            }
        }
        Ok(lines)
    }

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
