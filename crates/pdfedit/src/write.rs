use std::collections::BTreeMap;
use std::path::Path;

use lopdf::content::Operation;
use lopdf::{Document, Object, ObjectId};

use crate::bridge::{PageSink, PageSource};
use crate::decor::DecorMap;
use crate::diff::Edit;
use crate::emit::{ops, rules, Place};
use crate::error::Error;
use crate::history::Pages;
use crate::image::{embed, matrix_op, Draw, ImageOp, Slot};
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
    appended: Vec<Operation>,
    adds_text: bool,
    xobjects: Vec<(Vec<u8>, ObjectId)>,
    starts: Vec<(usize, Vec<Operation>)>,
    ends: Vec<(usize, Vec<Operation>)>,
    anchored: Vec<(usize, bool, usize, Vec<Operation>)>,
}

fn bare(name: &str) -> Operation {
    Operation::new(name, Vec::new())
}

fn removal(sources: Vec<usize>) -> Rewrite {
    Rewrite {
        sources,
        insert: Vec::new(),
        around: Vec::new(),
        resized: false,
        strip: Vec::new(),
    }
}

fn drawing(draw: &Draw, name: Vec<u8>) -> Vec<Operation> {
    let mut out = vec![bare("q"), matrix_op(draw.rel)];
    if let Some(c) = draw.clip {
        let sides = [c.x, c.y, c.w, c.h]
            .iter()
            .map(|v| Object::Real(f64::from(*v)))
            .collect();
        out.push(Operation::new("re", sides));
        out.push(bare("W"));
        out.push(bare("n"));
    }
    out.push(Operation::new("Do", vec![Object::Name(name)]));
    out.push(bare("Q"));
    out
}

fn old_name(doc: &Document, target: Target, at: Option<usize>) -> Result<Vec<u8>, Error> {
    let all = operations(doc, target)?;
    at.and_then(|i| all.get(i))
        .and_then(|op| op.operands.first())
        .and_then(|o| o.as_name().ok())
        .map(<[u8]>::to_vec)
        .ok_or_else(|| Error::Unsupported("nama gambar tidak ditemukan".into()))
}

fn image_edit(
    doc: &mut Document,
    groups: &mut BTreeMap<Target, Group>,
    edit: &Edit,
    op: &ImageOp,
) -> Result<(), Error> {
    let group = groups.entry(edit.target).or_default();
    let sources: Vec<usize> = edit.sources.iter().map(|s| s.index).collect();
    let first = sources.iter().min().copied();
    let last = sources.iter().max().copied();
    match op {
        ImageOp::Remove => group.rewrites.push(removal(sources)),
        ImageOp::Clear => {
            if let (Some(a), Some(b)) = (first, last) {
                group.rewrites.push(removal((a..=b).collect()));
            }
        }
        ImageOp::Place(matrix) => {
            if let (Some(a), Some(b)) = (first, last) {
                let around = vec![
                    (a, vec![bare("q"), matrix_op(*matrix)], Vec::new()),
                    (b, Vec::new(), vec![bare("Q")]),
                ];
                group.rewrites.push(Rewrite {
                    sources: Vec::new(),
                    insert: Vec::new(),
                    around,
                    resized: false,
                    strip: Vec::new(),
                });
            }
        }
        ImageOp::Draw(draw) => {
            let name = match &draw.data {
                Some(data) => {
                    let id = embed(doc, data)?;
                    let name = format!("PRIm{}", id.0).into_bytes();
                    group.xobjects.push((name.clone(), id));
                    name
                }
                None => old_name(doc, edit.target, draw.name_from)?,
            };
            let drawn = drawing(draw, name);
            if draw.slot == Slot::Stay {
                let mut item = removal(sources);
                item.insert = drawn;
                group.rewrites.push(item);
                return Ok(());
            }
            if !sources.is_empty() {
                group.rewrites.push(removal(sources));
            }
            match draw.slot {
                Slot::Start => group.starts.push((draw.rank, drawn)),
                Slot::After(at, _) => group.anchored.push((at, true, draw.rank, drawn)),
                Slot::Before(at, _) => group.anchored.push((at, false, draw.rank, drawn)),
                _ => group.ends.push((draw.rank, drawn)),
            }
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
            let mut anchored = group.anchored;
            anchored.sort_by_key(|(at, after, rank, _)| (*at, *after, *rank));
            let mut joined: BTreeMap<(usize, bool), Vec<Operation>> = BTreeMap::new();
            for (at, after, _, drawn) in anchored {
                joined.entry((at, after)).or_default().extend(drawn);
            }
            let mut edits: Vec<Rewrite> = joined
                .into_iter()
                .map(|((at, after), drawn)| {
                    let around = if after {
                        vec![(at, Vec::new(), drawn)]
                    } else {
                        vec![(at, drawn, Vec::new())]
                    };
                    Rewrite {
                        sources: Vec::new(),
                        insert: Vec::new(),
                        around,
                        resized: false,
                        strip: Vec::new(),
                    }
                })
                .collect();
            edits.extend(group.rewrites);
            let mut new = rewrite(operations(doc, target)?, &edits)?;
            let mut ends = group.ends;
            ends.sort_by_key(|(rank, _)| *rank);
            let mut tail = group.appended;
            tail.extend(ends.into_iter().flat_map(|(_, drawn)| drawn));
            if !tail.is_empty() {
                new.insert(0, bare("q"));
                new.push(bare("Q"));
                new.extend(tail);
            }
            let mut starts = group.starts;
            starts.sort_by_key(|(rank, _)| *rank);
            let head: Vec<Operation> = starts.into_iter().flat_map(|(_, drawn)| drawn).collect();
            new.splice(0..0, head);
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
        let decor = self.decor.clone();
        self.write_decorated(pages, &decor, dest)
    }
}

impl PdfFile {
    pub fn write_decorated(
        &mut self,
        pages: &Pages,
        decor: &DecorMap,
        dest: &Path,
    ) -> Result<(), Error> {
        let edits = self.changes(pages)?;
        let mut doc = self.doc.clone();
        self.apply_edits(&mut doc, &mut Packs::default(), &edits)?;
        for (&index, edited) in pages {
            let original = self.page(index)?;
            let page = self.page_id(index)?;
            crate::link::write(&mut doc, page, &original, edited)?;
            if let Some(scan) = self.scans.get(&index) {
                crate::scan::erase(scan, &mut doc, &original, edited, None, &mut None)?;
            }
        }
        let ids = self.doc.get_pages();
        let targets: Vec<_> = decor
            .iter()
            .filter_map(|(&index, page)| {
                let number = u32::try_from(index + 1).ok()?;
                Some((*ids.get(&number)?, index, page))
            })
            .collect();
        let mut packs = Packs::default();
        crate::decor::apply(&mut doc, &targets, ids.len(), &self.fonts, &mut packs)?;
        let _ = doc.prune_objects();
        doc.save(dest).map_err(|e| Error::Io(e.to_string()))?;
        Ok(())
    }
}
