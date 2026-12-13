use lopdf::{dictionary, Document, Object, ObjectId};

use crate::decor::PageDecor;
use crate::diff::{page_changes, Placed};
use crate::error::{pdf, Error};
use crate::layout::Line;
use crate::model::{Id, PdfPageModel, RectPt};
use crate::obj::inherited;
use crate::pack::Packs;
use crate::read::PdfFile;

/// Posisi caret di ruang PDF: garis dari `y` setinggi `h`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Caret {
    pub line: usize,
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

pub struct Preview {
    /// PDF satu halaman berisi hasil edit.
    pub pdf: Vec<u8>,
    /// Kotak baru tiap teks yang ditulis ulang.
    pub boxes: Vec<(Id, RectPt)>,
    /// Satu per posisi huruf kotak aktif (jumlah huruf + 1).
    pub carets: Vec<Caret>,
}

/// Menyimpan salinan satu halaman dan data font di antara ketikan.
#[derive(Default)]
pub struct Previewer {
    base: Option<(ObjectId, Document)>,
    packs: Packs,
    dressing: Packs,
    erased: crate::scan::Patched,
}

impl Previewer {
    /// `active` ditata ulang walau isinya belum berubah, supaya caret pas dengan tampilan.
    pub fn render(
        &mut self,
        file: &PdfFile,
        original: &PdfPageModel,
        edited: &PdfPageModel,
        active: Option<Id>,
    ) -> Result<Preview, Error> {
        let decor = file.decor.get(&original.page_index);
        self.render_decorated(file, original, edited, active, decor)
    }

    pub fn render_decorated(
        &mut self,
        file: &PdfFile,
        original: &PdfPageModel,
        edited: &PdfPageModel,
        active: Option<Id>,
        decor: Option<&PageDecor>,
    ) -> Result<Preview, Error> {
        let page = file.page_id(original.page_index)?;
        let edits = page_changes(page, original, edited, active)?;
        let base = match self.base.take() {
            Some((id, doc)) if id == page => doc,
            _ => single(&file.doc, page)?,
        };
        let mut doc = base.clone();
        self.base = Some((page, base));
        let laid = file.apply_edits(&mut doc, &mut self.packs, &edits)?;
        let mut boxes = Vec::new();
        let mut carets = Vec::new();
        for (edit, lines) in edits.iter().zip(&laid) {
            if let Some(tweak) = &edit.tweak {
                let at = original.position(edit.id);
                if let Some(object) = at.and_then(|i| original.objects.get(i)) {
                    let b = object.bounds;
                    let (w, h) = (b.w * tweak.ratio, b.h * tweak.ratio);
                    boxes.push((edit.id, RectPt { w, h, ..b }));
                }
                continue;
            }
            let (Some(placed), Some(lines)) = (&edit.new, lines) else {
                continue;
            };
            let (stops, bounds) = measure(placed, lines);
            boxes.push((edit.id, bounds));
            if active == Some(edit.id) {
                carets = stops;
            }
        }
        if let Some(scan) = file.scans.get(&original.page_index) {
            crate::scan::erase(scan, &mut doc, original, edited, active, &mut self.erased)?;
        }
        if let Some(decor) = decor {
            let target = [(page, original.page_index, decor)];
            let total = file.page_count();
            crate::decor::apply(&mut doc, &target, total, &file.fonts, &mut self.dressing)?;
        }
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes)
            .map_err(|e| Error::Io(e.to_string()))?;
        Ok(Preview {
            pdf: bytes,
            boxes,
            carets,
        })
    }
}

fn measure(placed: &Placed, lines: &[Line]) -> (Vec<Caret>, RectPt) {
    let base = placed.text.style.font_size;
    let count = placed.text.content.chars().count() + 1;
    let mut stops: Vec<Option<Caret>> = vec![None; count];
    let mut baseline = placed.baseline;
    let (mut top, mut bottom) = (f32::MIN, f32::MAX);
    for (number, line) in lines.iter().enumerate() {
        baseline -= line.lead;
        let size = line.glyphs.iter().map(|g| g.size).fold(0.0, f32::max);
        let size = if size > 0.0 { size } else { base };
        let (y, h) = (baseline - size * 0.22, size * 1.12);
        if number == 0 {
            top = y + h;
        }
        bottom = bottom.min(y);
        let origin = placed.left + line.x;
        let stop = |x| {
            Some(Caret {
                line: number,
                x,
                y,
                h,
            })
        };
        if let Some(first) = stops.get_mut(line.start) {
            *first = stop(origin);
        }
        for cell in &line.cells {
            for k in 0..=cell.len {
                let t = if cell.len == 0 {
                    0.0
                } else {
                    k as f32 / cell.len as f32
                };
                if let Some(slot) = stops.get_mut(cell.at + k) {
                    *slot = stop(origin + cell.from + (cell.to - cell.from) * t);
                }
            }
        }
    }
    let mut last = Caret::default();
    let carets = stops
        .into_iter()
        .map(|s| {
            last = s.unwrap_or(last);
            last
        })
        .collect();
    let bounds = RectPt {
        x: placed.left,
        y: bottom,
        w: placed.width,
        h: top - bottom,
    };
    (carets, bounds)
}

/// Salinan dokumen yang tinggal berisi satu halaman.
pub(crate) fn single(doc: &Document, page: ObjectId) -> Result<Document, Error> {
    let mut out = doc.clone();
    let root = out
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(pdf)?;
    let tree = out
        .get_dictionary(root)
        .and_then(|d| d.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(pdf)?;
    let keys: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
    let kept: Vec<(&[u8], Object)> = keys
        .iter()
        .filter_map(|&k| Some((k, inherited(&out, page, k)?.clone())))
        .collect();
    match out.get_object_mut(page).map_err(pdf)? {
        Object::Dictionary(d) => {
            for (k, v) in kept {
                d.set(k.to_vec(), v);
            }
            d.set("Parent", tree);
            d.remove(b"Annots");
        }
        _ => return Err(Error::Unsupported("objek bukan halaman".into())),
    }
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![Object::Reference(page)],
        "Count" => 1,
    };
    out.objects.insert(tree, Object::Dictionary(pages));
    let catalog = dictionary! { "Type" => "Catalog", "Pages" => tree };
    out.objects.insert(root, Object::Dictionary(catalog));
    let _ = out.prune_objects();
    Ok(out)
}
