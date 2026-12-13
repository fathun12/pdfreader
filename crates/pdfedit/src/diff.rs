use lopdf::ObjectId;

use crate::bridge::PageSource;
use crate::error::Error;
use crate::fonts::traits;
use crate::history::Pages;
use crate::layout::Flow;
use crate::model::{
    FontStatus, Id, ListKind, ObjectKind, PageObject, PdfPageModel, Script, SourceOp, TextBlock,
    TextState, TextStyle,
};
use crate::patch::Target;
use crate::read::PdfFile;

pub(crate) struct Placed {
    pub text: TextBlock,
    pub state: TextState,
    pub left: f32,
    pub baseline: f32,
    pub indent: f32,
    pub width: f32,
}

impl Placed {
    pub fn flow(&self) -> Flow {
        Flow {
            align: self.text.style.align,
            line_spacing: self.text.style.line_spacing,
            width: self.width,
            indent: self.indent,
        }
    }
}

/// Satu kotak yang berubah: `new` kosong berarti dihapus.
pub(crate) struct Edit {
    pub id: Id,
    pub target: Target,
    pub sources: Vec<SourceOp>,
    pub new: Option<Placed>,
}

fn unsupported(message: &str) -> Error {
    Error::Unsupported(message.into())
}

fn locked(font: FontStatus) -> Error {
    Error::Locked(
        match font {
            FontStatus::Missing => "font tidak terpasang dan tidak tertanam: teks tidak bisa diedit",
            _ => "font hanya tertanam di PDF: hanya warna dan ukuran yang bisa diubah (belum tersedia, bagian 47i)",
        }
        .into(),
    )
}

impl PdfFile {
    pub(crate) fn page_id(&self, index: usize) -> Result<ObjectId, Error> {
        let number = u32::try_from(index + 1).map_err(|_| Error::NoPage(index))?;
        let pages = self.doc.get_pages();
        pages.get(&number).copied().ok_or(Error::NoPage(index))
    }

    /// Membandingkan halaman hasil edit dengan isi file; menolak yang belum bisa ditulis.
    pub(crate) fn changes(&self, pages: &Pages) -> Result<Vec<Edit>, Error> {
        let mut edits = Vec::new();
        for (&index, edited) in pages {
            let original = self.page(index)?;
            let page = self.page_id(index)?;
            edits.extend(page_changes(page, &original, edited, None)?);
        }
        Ok(edits)
    }
}

/// `force` ikut ditulis ulang walau tidak berubah.
pub(crate) fn page_changes(
    page: ObjectId,
    original: &PdfPageModel,
    edited: &PdfPageModel,
    force: Option<Id>,
) -> Result<Vec<Edit>, Error> {
    if edited.frame != original.frame {
        return Err(unsupported("crop halaman: bagian 49c"));
    }
    same_objects(original, edited)?;
    let mut edits = Vec::new();
    for old in &original.objects {
        let new = edited.objects.iter().find(|o| o.id == old.id);
        if new != Some(old) || force == Some(old.id) {
            edits.push(edit(page, old, new)?);
        }
    }
    Ok(edits)
}

fn same_objects(old: &PdfPageModel, new: &PdfPageModel) -> Result<(), Error> {
    if new.objects.iter().any(|o| old.position(o.id).is_none()) {
        return Err(unsupported("objek baru: bagian 47i"));
    }
    let kept = old
        .objects
        .iter()
        .map(|o| o.id)
        .filter(|&id| new.position(id).is_some());
    if !kept.eq(new.objects.iter().map(|o| o.id)) {
        return Err(unsupported("urutan objek: bagian 48b"));
    }
    Ok(())
}

fn edit(page: ObjectId, old: &PageObject, new: Option<&PageObject>) -> Result<Edit, Error> {
    let ObjectKind::Text(before) = &old.kind else {
        return Err(unsupported("hanya teks yang bisa diubah di bagian ini"));
    };
    let form = old
        .source
        .first()
        .map(|s| s.form)
        .ok_or_else(|| unsupported("kotak tanpa sumber di file"))?;
    if old.source.iter().any(|s| s.form != form) {
        return Err(unsupported("kotak ini terbentang di beberapa form"));
    }
    let target = match form {
        Some(id) => Target::Form(id),
        None => Target::Page(page),
    };
    let sources = old.source.clone();
    let Some(new) = new else {
        return Ok(Edit {
            id: old.id,
            target,
            sources,
            new: None,
        });
    };
    let same = (new.bounds.h, new.rotation_deg, new.matrix)
        == (old.bounds.h, old.rotation_deg, old.matrix);
    if !same || new.source != old.source {
        return Err(unsupported("ubah tinggi atau putar: bagian 47i"));
    }
    let ObjectKind::Text(after) = &new.kind else {
        return Err(Error::NotText);
    };
    if before.font != FontStatus::Installed {
        return Err(locked(before.font));
    }
    if old.rotation_deg != 0.0 {
        return Err(unsupported("teks terputar: bagian 47i"));
    }
    check(before, after)?;
    let first = old
        .source
        .iter()
        .min_by_key(|s| s.index)
        .ok_or_else(|| unsupported("kotak tanpa sumber di file"))?;
    let state = first.state.clone();
    let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
    let uniform = old.source.iter().all(|s| {
        s.state.upright
            && close(s.state.unit[0], state.unit[0])
            && close(s.state.unit[1], state.unit[1])
    });
    if !uniform || !state.line_start {
        return Err(unsupported(
            "posisi teks di file tidak bisa diteruskan (bukan awal baris, terputar, atau skala berbeda)",
        ));
    }
    Ok(Edit {
        id: old.id,
        target,
        sources,
        new: Some(Placed {
            text: after.clone(),
            state,
            left: new.bounds.x,
            baseline: old.matrix[5] + (new.bounds.y - old.bounds.y),
            indent: (old.matrix[4] - old.bounds.x).max(0.0),
            width: new.bounds.w + 0.5,
        }),
    })
}

fn check(before: &TextBlock, after: &TextBlock) -> Result<(), Error> {
    let mut same = before.style.clone();
    same.align = after.style.align;
    same.line_spacing = after.style.line_spacing;
    same.font_size = after.style.font_size;
    same.color = after.style.color;
    same.char_spacing = after.style.char_spacing;
    if same != after.style {
        return Err(unsupported(
            "gaya kotak: ubah lewat panel Format, bagian 47i",
        ));
    }
    let covered: usize = after.spans.iter().map(|s| s.len).sum();
    if covered != after.content.chars().count() {
        return Err(unsupported("gaya potongan tidak cocok dengan teks"));
    }
    for span in &after.spans {
        style_ok(&span.style)?;
        if span.font != FontStatus::Installed {
            return Err(locked(span.font));
        }
    }
    Ok(())
}

fn style_ok(s: &TextStyle) -> Result<(), Error> {
    let (bold, italic) = traits(&s.font_family);
    if s.bold != bold || s.italic != italic {
        return Err(unsupported("tebal atau miring: bagian 47i"));
    }
    if s.underline || s.strikethrough {
        return Err(unsupported("garis bawah atau coret: bagian 47i"));
    }
    let plain = s.horizontal_scale == 100.0
        && s.paragraph_spacing == 0.0
        && s.script == Script::Normal
        && s.list == ListKind::None;
    if !plain {
        return Err(unsupported(
            "skala, jarak paragraf, super/subskrip, daftar: bagian 47j",
        ));
    }
    if s.font_size <= 0.0 {
        return Err(unsupported("ukuran huruf nol"));
    }
    Ok(())
}
