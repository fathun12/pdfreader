use std::collections::BTreeMap;
use std::path::Path;

use lopdf::Document;

use crate::bridge::PageSink;
use crate::diff::Edit;
use crate::emit::{ops, Place};
use crate::error::Error;
use crate::history::Pages;
use crate::layout::Line;
use crate::pack::Packs;
use crate::patch::{add_fonts, operations, references, rewrite, store, Rewrite, Target};
use crate::read::PdfFile;

struct Group {
    rewrites: Vec<Rewrite>,
    adds_text: bool,
}

impl PdfFile {
    /// Menulis kotak yang berubah ke `doc`; hasilnya baris tiap kotak yang ditata.
    pub(crate) fn apply_edits(
        &self,
        doc: &mut Document,
        packs: &mut Packs,
        edits: &[Edit],
    ) -> Result<Vec<Option<Vec<Line>>>, Error> {
        packs.reset();
        let mut laid = Vec::with_capacity(edits.len());
        for edit in edits {
            laid.push(match &edit.new {
                Some(p) => Some(packs.lay(&self.fonts, &p.text, &p.flow())?),
                None => None,
            });
        }
        let fonts = packs.embed(doc)?;
        let mut groups: BTreeMap<Target, Group> = BTreeMap::new();
        for (edit, lines) in edits.iter().zip(&laid) {
            let mut insert = Vec::new();
            if let (Some(p), Some(lines)) = (&edit.new, lines) {
                let names = packs.names(&p.text.spans);
                let place = Place {
                    state: &p.state,
                    left: p.left,
                    baseline: p.baseline,
                    names: &names,
                };
                insert = ops(&place, lines, &p.text.spans);
            }
            let group = groups.entry(edit.target).or_insert_with(|| Group {
                rewrites: Vec::new(),
                adds_text: false,
            });
            group.adds_text |= !insert.is_empty();
            group.rewrites.push(Rewrite {
                sources: edit.sources.iter().map(|s| s.index).collect(),
                insert,
            });
        }
        for (target, group) in groups {
            if let Target::Form(id) = target {
                if references(&self.doc, id) > 1 {
                    return Err(Error::Unsupported(
                        "Form XObject dipakai di beberapa tempat; salinannya belum dibuat".into(),
                    ));
                }
            }
            let new = rewrite(operations(doc, target)?, &group.rewrites)?;
            store(doc, target, new)?;
            if group.adds_text {
                add_fonts(doc, target, &fonts)?;
            }
        }
        Ok(laid)
    }
}

/// Simpan penuh ke file baru: operator lama dibuang, objek yatim dipangkas, bukan incremental.
impl PageSink for PdfFile {
    fn write(&mut self, pages: &Pages, dest: &Path) -> Result<(), Error> {
        let edits = self.changes(pages)?;
        let mut doc = self.doc.clone();
        self.apply_edits(&mut doc, &mut Packs::default(), &edits)?;
        let _ = doc.prune_objects();
        doc.save(dest).map_err(|e| Error::Io(e.to_string()))?;
        Ok(())
    }
}
