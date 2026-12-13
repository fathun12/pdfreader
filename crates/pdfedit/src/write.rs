use std::collections::BTreeMap;
use std::path::Path;

use lopdf::content::Operation;
use lopdf::{Document, Object, ObjectId};

use crate::bridge::PageSink;
use crate::diff::Edit;
use crate::emit::{ops, rules, Place};
use crate::error::Error;
use crate::history::Pages;
use crate::image::{embed, matrix_op, ImageOp};
use crate::layout::{rise, Line};
use crate::mark::script_rise;
use crate::pack::Packs;
use crate::patch::{
    add_fonts, add_xobjects, operations, references, rewrite, store, Rewrite, Target,
};
use crate::read::PdfFile;

#[derive(Default)]
struct Group {
    rewrites: Vec<Rewrite>,
    /// Kotak baru, ditaruh di akhir halaman.
    appended: Vec<Operation>,
    adds_text: bool,
    xobjects: Vec<(Vec<u8>, ObjectId)>,
}

fn bare(name: &str) -> Operation {
    Operation::new(name, Vec::new())
}

fn image_edit(
    doc: &mut Document,
    groups: &mut BTreeMap<Target, Group>,
    edit: &Edit,
    op: &ImageOp,
) -> Result<(), Error> {
    let group = groups.entry(edit.target).or_default();
    let indexes = edit.sources.iter().map(|s| s.index);
    match op {
        ImageOp::Remove => group.rewrites.push(Rewrite {
            sources: indexes.collect(),
            insert: Vec::new(),
            around: Vec::new(),
            resized: false,
            strip: Vec::new(),
        }),
        ImageOp::Place(matrix) => {
            let before = vec![bare("q"), matrix_op(*matrix)];
            let around = indexes
                .map(|i| (i, before.clone(), vec![bare("Q")]))
                .collect();
            group.rewrites.push(Rewrite {
                sources: Vec::new(),
                insert: Vec::new(),
                around,
                resized: false,
                strip: Vec::new(),
            });
        }
        ImageOp::Add(matrix, data) => {
            let id = embed(doc, data)?;
            let name = format!("PRIm{}", id.0).into_bytes();
            let draw = Operation::new("Do", vec![Object::Name(name.clone())]);
            let ops = [bare("q"), matrix_op(*matrix), draw, bare("Q")];
            group.appended.extend(ops);
            group.xobjects.push((name, id));
        }
    }
    Ok(())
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
            if let Some(op) = &edit.image {
                image_edit(doc, &mut groups, edit, op)?;
                continue;
            }
            let mut insert = Vec::new();
            let mut drawn = Vec::new();
            if let (Some(p), Some(lines)) = (&edit.new, lines) {
                let names = packs.names(&p.text.spans);
                let mut mark = p.mark();
                mark.top = p.baseline + rise(lines, p.text.style.font_size);
                let place = Place {
                    state: &p.state,
                    left: p.left,
                    baseline: p.baseline,
                    dy: script_rise(p.text.style.script) * p.text.style.font_size,
                    names: &names,
                    mark,
                };
                insert = ops(&place, lines, &p.text.spans);
                drawn = rules(&place, lines, &p.text.spans);
            }
            if !drawn.is_empty() && matches!(edit.target, Target::Form(_)) {
                return Err(Error::Unsupported(
                    "garis bawah atau coret di dalam form belum bisa ditulis".into(),
                ));
            }
            let own = edit.new.as_ref().is_some_and(|p| p.own);
            if own && matches!(edit.target, Target::Form(_)) {
                return Err(Error::Unsupported(
                    "teks terputar di dalam form belum bisa ditulis".into(),
                ));
            }
            let group = groups.entry(edit.target).or_default();
            group.appended.extend(drawn);
            group.adds_text |= !insert.is_empty();
            if edit.sources.is_empty() || own {
                group.appended.push(bare("BT"));
                group.appended.extend(std::mem::take(&mut insert));
                group.appended.push(bare("ET"));
            }
            if edit.sources.is_empty() {
                continue;
            }
            if own {
                group.rewrites.push(Rewrite {
                    sources: edit.sources.iter().map(|s| s.index).collect(),
                    insert: Vec::new(),
                    around: Vec::new(),
                    resized: false,
                    strip: edit.sources.iter().filter_map(|s| s.key).collect(),
                });
                continue;
            }
            group.rewrites.push(match &edit.tweak {
                Some(tweak) => Rewrite {
                    sources: Vec::new(),
                    insert: Vec::new(),
                    around: edit.sources.iter().map(|s| tweak.wrap(s)).collect(),
                    resized: tweak.ratio != 1.0,
                    strip: Vec::new(),
                },
                None => Rewrite {
                    sources: edit.sources.iter().map(|s| s.index).collect(),
                    insert,
                    around: Vec::new(),
                    resized: false,
                    strip: edit.sources.iter().filter_map(|s| s.key).collect(),
                },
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
            let mut new = rewrite(operations(doc, target)?, &group.rewrites)?;
            if !group.appended.is_empty() {
                new.insert(0, bare("q"));
                new.push(bare("Q"));
                new.extend(group.appended);
            }
            store(doc, target, new)?;
            if group.adds_text {
                add_fonts(doc, target, &fonts)?;
            }
            if !group.xobjects.is_empty() {
                add_xobjects(doc, target, &group.xobjects)?;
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
