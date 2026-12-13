use lopdf::content::Operation;
use lopdf::{Object, ObjectId};

use crate::bridge::PageSource;
use crate::emit::{restore, rgb};
use crate::error::Error;
use crate::fonts::traits;
use crate::history::Pages;
use crate::image::Slot;
use crate::layout::Flow;
use crate::mark::Mark;
use crate::model::{
    ColorRgba, FontStatus, Id, ObjectKind, PageObject, PdfPageModel, SourceOp, TextBlock,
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
    pub angle: f32,
    pub own: bool,
}

impl Placed {
    pub fn flow(&self) -> Flow {
        Flow {
            align: self.text.style.align,
            line_spacing: self.text.style.line_spacing,
            width: self.width,
            indent: self.indent,
            paragraph_spacing: self.text.style.paragraph_spacing,
            list: self.text.style.list,
        }
    }

    pub fn mark(&self) -> Mark {
        let style = &self.text.style;
        let mut key: u64 = 0xcbf2_9ce4_8422_2325;
        let bytes = self.text.content.bytes();
        for b in bytes
            .chain(self.left.to_bits().to_le_bytes())
            .chain(self.baseline.to_bits().to_le_bytes())
        {
            key = (key ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        Mark {
            key: (key >> 1) as i64,
            para: 0,
            marker: false,
            x: self.left,
            y: self.baseline,
            width: self.width - 0.5,
            indent: self.indent,
            align: style.align,
            line_spacing: style.line_spacing,
            paragraph_spacing: style.paragraph_spacing,
            char_spacing: style.char_spacing,
            scale: style.horizontal_scale,
            script: style.script,
            list: style.list,
            underline: style.underline,
            strike: style.strikethrough,
            top: 0.0,
            angle: self.angle,
        }
    }
}

/// Warna dan ukuran untuk teks yang fontnya hanya tertanam: operator lama tetap dipakai.
pub(crate) struct Tweak {
    pub color: Option<ColorRgba>,
    pub ratio: f32,
}

impl Tweak {
    pub fn wrap(&self, source: &SourceOp) -> (usize, Vec<Operation>, Vec<Operation>) {
        let state = &source.state;
        let (mut before, mut after) = (Vec::new(), Vec::new());
        if let Some(color) = self.color {
            before.push(rgb(color));
            after.extend(restore(state));
        }
        if self.ratio != 1.0 && !state.font.is_empty() {
            let font = |size: f32| {
                let args = vec![
                    Object::Name(state.font.clone()),
                    Object::Real(f64::from(size)),
                ];
                Operation::new("Tf", args)
            };
            before.push(font(state.size * self.ratio));
            after.push(font(state.size));
        }
        (source.index, before, after)
    }
}

/// Satu kotak yang berubah. Tanpa `new` dan `tweak` berarti dihapus; tanpa `sources` berarti baru.
pub(crate) struct Edit {
    pub id: Id,
    pub target: Target,
    pub sources: Vec<SourceOp>,
    pub new: Option<Placed>,
    pub tweak: Option<Tweak>,
    pub image: Option<crate::image::ImageOp>,
}

fn unsupported(message: &str) -> Error {
    Error::Unsupported(message.into())
}

pub(crate) fn fresh_state() -> TextState {
    TextState {
        font: Vec::new(),
        size: 0.0,
        char_space: 0.0,
        scale: 1.0,
        color: ColorRgba {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
        color_ops: Vec::new(),
        unit: [1.0, 1.0],
        origin: [0.0, 0.0],
        upright: true,
        line_start: true,
    }
}

fn page_turn(original: &PdfPageModel, edited: &PdfPageModel) -> Result<(), Error> {
    if edited.frame.rotate() == 0 {
        return Ok(());
    }
    let turned = edited.objects.iter().any(|n| {
        let old = original.objects.iter().find(|o| o.id == n.id);
        old.map_or(n.rotation_deg != 0.0, |o| o.rotation_deg != n.rotation_deg)
    });
    if turned {
        return Err(unsupported("teks terputar di halaman terputar"));
    }
    Ok(())
}

fn locked(font: FontStatus) -> Error {
    Error::Locked(
        match font {
            FontStatus::Missing => {
                "font tidak terpasang dan tidak tertanam: teks tidak bisa diedit"
            }
            _ => "font hanya tertanam di PDF: hanya warna dan ukuran yang bisa diubah",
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
    same_order(original, edited)?;
    page_turn(original, edited)?;
    let slots = crate::image::slots(original, edited)?;
    let plan = |id: Id| slots.get(&id.0).copied().unwrap_or((Slot::Stay, 0));
    let mut edits = Vec::new();
    for old in &original.objects {
        if matches!(old.kind, ObjectKind::Link(_)) {
            continue;
        }
        let new = edited.objects.iter().find(|o| o.id == old.id);
        if crate::scan::is_scan(old) {
            let changed = new != Some(old) || force == Some(old.id);
            let text = new.filter(|_| changed).and_then(|n| match &n.kind {
                ObjectKind::Text(t) => Some((n, t)),
                _ => None,
            });
            let kept = text.filter(|(_, t)| !t.content.trim().is_empty() || force == Some(old.id));
            if let Some((object, text)) = kept {
                edits.push(added(page, object, text)?);
            }
            continue;
        }
        let reordered = slots.contains_key(&old.id.0);
        if new != Some(old) || force == Some(old.id) || reordered {
            edits.push(edit(page, old, new, plan(old.id))?);
        }
    }
    for new in &edited.objects {
        if original.position(new.id).is_some() {
            continue;
        }
        let text = match &new.kind {
            ObjectKind::Text(text) => text,
            ObjectKind::Image(image) => {
                edits.push(crate::image::added(page, new, image, plan(new.id))?);
                continue;
            }
            ObjectKind::Link(_) => continue,
            _ => return Err(unsupported("hanya teks dan gambar yang bisa ditambahkan")),
        };
        if text.content.trim().is_empty() && force != Some(new.id) {
            continue;
        }
        if edited.frame.rotate() != 0 {
            return Err(unsupported("teks baru di halaman terputar"));
        }
        edits.push(added(page, new, text)?);
    }
    Ok(edits)
}

fn same_order(old: &PdfPageModel, new: &PdfPageModel) -> Result<(), Error> {
    let loose = |o: &&PageObject| !matches!(o.kind, ObjectKind::Image(_) | ObjectKind::Link(_));
    let kept = old
        .objects
        .iter()
        .filter(loose)
        .map(|o| o.id)
        .filter(|&id| new.position(id).is_some());
    let order = new
        .objects
        .iter()
        .filter(loose)
        .map(|o| o.id)
        .filter(|&id| old.position(id).is_some());
    if !kept.eq(order) {
        return Err(unsupported("urutan objek: bagian 48b"));
    }
    Ok(())
}

fn added(page: ObjectId, new: &PageObject, text: &TextBlock) -> Result<Edit, Error> {
    check_spans(text)?;
    let state = fresh_state();
    let bounds = new.bounds;
    Ok(Edit {
        id: new.id,
        target: Target::Page(page),
        sources: Vec::new(),
        new: Some(Placed {
            text: text.clone(),
            state,
            left: bounds.x,
            baseline: bounds.y + bounds.h - text.style.font_size * 0.9,
            indent: 0.0,
            width: bounds.w,
            angle: new.rotation_deg,
            own: false,
        }),
        tweak: None,
        image: None,
    })
}

fn edit(
    page: ObjectId,
    old: &PageObject,
    new: Option<&PageObject>,
    plan: (Slot, usize),
) -> Result<Edit, Error> {
    if let ObjectKind::Image(image) = &old.kind {
        return crate::image::edit(page, old, image, new, plan);
    }
    if matches!(old.kind, ObjectKind::Path) {
        return crate::vector::edit(page, old, new);
    }
    let ObjectKind::Text(before) = &old.kind else {
        return Err(unsupported("hanya teks dan gambar yang bisa diubah"));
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
    let mut out = Edit {
        id: old.id,
        target,
        sources: old.source.clone(),
        new: None,
        tweak: None,
        image: None,
    };
    let Some(new) = new else {
        return Ok(out);
    };
    let same = (new.bounds.h, new.matrix) == (old.bounds.h, old.matrix);
    if !same || new.source != old.source {
        return Err(unsupported("tinggi kotak mengikuti jumlah baris"));
    }
    let ObjectKind::Text(after) = &new.kind else {
        return Err(Error::NotText);
    };
    if before.font == FontStatus::EmbeddedOnly {
        let mut same = before.style.clone();
        same.color = after.style.color;
        same.font_size = after.style.font_size;
        if same != after.style
            || after.content != before.content
            || new.bounds != old.bounds
            || new.rotation_deg != old.rotation_deg
        {
            return Err(locked(before.font));
        }
        let color = after.style.color;
        out.tweak = Some(Tweak {
            color: (color != before.style.color).then_some(color),
            ratio: after.style.font_size / before.style.font_size,
        });
        return Ok(out);
    }
    if before.font != FontStatus::Installed {
        return Err(locked(before.font));
    }
    check(before, after)?;
    let own = new.rotation_deg != 0.0 || old.rotation_deg != 0.0;
    if old.rotation_deg != 0.0 && old.source.iter().any(|s| s.key.is_none()) {
        return Err(unsupported(
            "teks terputar bawaan file: posisinya tidak bisa diteruskan",
        ));
    }
    let first = old
        .source
        .iter()
        .min_by_key(|s| s.index)
        .ok_or_else(|| unsupported("kotak tanpa sumber di file"))?;
    let state = if own {
        fresh_state()
    } else {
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
        state
    };
    out.new = Some(Placed {
        text: after.clone(),
        state,
        left: new.bounds.x,
        baseline: old.matrix[5] + (new.bounds.y - old.bounds.y),
        indent: (old.matrix[4] - old.bounds.x).max(0.0),
        width: new.bounds.w + 0.5,
        angle: new.rotation_deg,
        own,
    });
    Ok(out)
}

fn check(before: &TextBlock, after: &TextBlock) -> Result<(), Error> {
    let mut same = before.style.clone();
    same.align = after.style.align;
    same.line_spacing = after.style.line_spacing;
    same.font_size = after.style.font_size;
    same.color = after.style.color;
    same.char_spacing = after.style.char_spacing;
    same.font_family = after.style.font_family.clone();
    same.bold = after.style.bold;
    same.italic = after.style.italic;
    same.horizontal_scale = after.style.horizontal_scale;
    same.paragraph_spacing = after.style.paragraph_spacing;
    same.script = after.style.script;
    same.list = after.style.list;
    same.underline = after.style.underline;
    same.strikethrough = after.style.strikethrough;
    if same != after.style {
        return Err(unsupported("gaya kotak ini belum bisa ditulis"));
    }
    check_spans(after)
}

fn check_spans(text: &TextBlock) -> Result<(), Error> {
    let covered: usize = text.spans.iter().map(|s| s.len).sum();
    if covered != text.content.chars().count() {
        return Err(unsupported("gaya potongan tidak cocok dengan teks"));
    }
    for span in &text.spans {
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
        return Err(unsupported(
            "tebal atau miring tanpa berkas font yang sesuai",
        ));
    }
    if s.horizontal_scale <= 0.0 || s.paragraph_spacing < 0.0 {
        return Err(unsupported("skala atau jarak paragraf tidak sah"));
    }
    if s.font_size <= 0.0 {
        return Err(unsupported("ukuran huruf nol"));
    }
    Ok(())
}
