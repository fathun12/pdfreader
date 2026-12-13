use std::mem::swap;
use std::sync::Arc;

use crate::coords::normalize;
use crate::error::Error;
use crate::model::{
    Id, LinkTarget, ObjectKind, PageObject, PdfPageModel, RawImage, RectPt, Span, TextStyle,
};
use crate::spans::{reconcile, restyle};

pub trait EditCommand {
    fn execute(&mut self, page: &mut PdfPageModel) -> Result<(), Error>;
    fn undo(&mut self, page: &mut PdfPageModel) -> Result<(), Error>;
}

enum Value {
    Bounds(RectPt),
    Rotation(f32),
    /// Teks baru dan potongan gaya yang tertukar bersamanya.
    Text(String, Option<Vec<Span>>),
    Style(Box<TextStyle>, Option<Vec<Span>>),
    Flip(bool, bool),
    Crop(Option<RectPt>),
    Fresh(Option<Arc<RawImage>>),
    Target(LinkTarget, bool),
}

/// Ubah satu sifat objek. Nilai lama dan baru bertukar tempat, jadi undo sama dengan execute.
pub struct Set {
    id: Id,
    value: Value,
}

impl Set {
    /// Dipakai untuk pindah dan ubah ukuran.
    pub fn bounds(id: Id, bounds: RectPt) -> Self {
        let value = Value::Bounds(bounds);
        Self { id, value }
    }

    pub fn rotation(id: Id, degrees: f32) -> Self {
        let value = Value::Rotation(degrees);
        Self { id, value }
    }

    pub fn flip(id: Id, horizontal: bool, vertical: bool) -> Self {
        let value = Value::Flip(horizontal, vertical);
        Self { id, value }
    }

    /// Jendela crop sebagai pecahan ruang gambar; `None` = tanpa crop.
    pub fn crop(id: Id, crop: Option<RectPt>) -> Self {
        let value = Value::Crop(crop);
        Self { id, value }
    }

    pub fn replace(id: Id, data: Arc<RawImage>) -> Self {
        let value = Value::Fresh(Some(data));
        Self { id, value }
    }

    pub fn target(id: Id, target: LinkTarget, framed: bool) -> Self {
        let value = Value::Target(target, framed);
        Self { id, value }
    }

    pub fn text(id: Id, content: String) -> Self {
        let value = Value::Text(content, None);
        Self { id, value }
    }

    pub fn style(id: Id, style: TextStyle) -> Self {
        let value = Value::Style(Box::new(style), None);
        Self { id, value }
    }

    fn swap(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        let at = page.position(self.id).ok_or(Error::Missing)?;
        let object = &mut page.objects[at];
        match (&mut self.value, &mut object.kind) {
            (Value::Bounds(v), _) => swap(v, &mut object.bounds),
            (Value::Rotation(v), _) => swap(v, &mut object.rotation_deg),
            (Value::Flip(h, v), ObjectKind::Image(i)) => {
                swap(h, &mut i.flip_h);
                swap(v, &mut i.flip_v);
            }
            (Value::Crop(v), ObjectKind::Image(i)) => swap(v, &mut i.crop),
            (Value::Fresh(v), ObjectKind::Image(i)) => swap(v, &mut i.fresh),
            (Value::Target(t, b), ObjectKind::Link(l)) => {
                swap(t, &mut l.target);
                swap(b, &mut l.visible_border);
            }
            (Value::Text(v, spans), ObjectKind::Text(t)) => {
                let next = spans
                    .take()
                    .unwrap_or_else(|| reconcile(&t.spans, &t.content, v.as_str()));
                *spans = Some(std::mem::replace(&mut t.spans, next));
                swap(v, &mut t.content);
            }
            (Value::Style(v, spans), ObjectKind::Text(t)) => {
                let next = spans
                    .take()
                    .unwrap_or_else(|| restyle(&t.spans, &t.style, v));
                *spans = Some(std::mem::replace(&mut t.spans, next));
                swap(v.as_mut(), &mut t.style);
            }
            _ => return Err(Error::NotText),
        }
        Ok(())
    }
}

impl EditCommand for Set {
    fn execute(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        self.swap(page)
    }

    fn undo(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        self.swap(page)
    }
}

pub struct Insert {
    id: Id,
    at: usize,
    object: Option<PageObject>,
}

impl Insert {
    pub fn new(at: usize, object: PageObject) -> Self {
        Self {
            id: object.id,
            at,
            object: Some(object),
        }
    }
}

impl EditCommand for Insert {
    fn execute(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        let object = self.object.take().ok_or(Error::Missing)?;
        let at = self.at.min(page.objects.len());
        page.objects.insert(at, object);
        Ok(())
    }

    fn undo(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        let at = page.position(self.id).ok_or(Error::Missing)?;
        self.object = Some(page.objects.remove(at));
        Ok(())
    }
}

pub struct Delete {
    id: Id,
    removed: Option<(usize, PageObject)>,
}

impl Delete {
    pub fn new(id: Id) -> Self {
        Self { id, removed: None }
    }
}

impl EditCommand for Delete {
    fn execute(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        let at = page.position(self.id).ok_or(Error::Missing)?;
        self.removed = Some((at, page.objects.remove(at)));
        Ok(())
    }

    fn undo(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        let (at, object) = self.removed.take().ok_or(Error::Missing)?;
        page.objects.insert(at.min(page.objects.len()), object);
        Ok(())
    }
}

/// Urutan depan atau belakang.
pub struct Reorder {
    id: Id,
    to: usize,
    from: usize,
}

impl Reorder {
    pub fn new(id: Id, to: usize) -> Self {
        Self { id, to, from: 0 }
    }

    fn place(&self, page: &mut PdfPageModel, to: usize) -> Result<usize, Error> {
        let from = page.position(self.id).ok_or(Error::Missing)?;
        let object = page.objects.remove(from);
        page.objects.insert(to.min(page.objects.len()), object);
        Ok(from)
    }
}

impl EditCommand for Reorder {
    fn execute(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        self.from = self.place(page, self.to)?;
        Ok(())
    }

    fn undo(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        self.place(page, self.from)?;
        Ok(())
    }
}

pub struct CropPage {
    crop: [f32; 4],
}

impl CropPage {
    pub fn new(crop: [f32; 4]) -> Self {
        Self {
            crop: normalize(crop),
        }
    }
}

impl EditCommand for CropPage {
    fn execute(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        swap(&mut self.crop, &mut page.frame.crop);
        Ok(())
    }

    fn undo(&mut self, page: &mut PdfPageModel) -> Result<(), Error> {
        self.execute(page)
    }
}
