use lopdf::{Document, Object, ObjectId};

use crate::coords::{Frame, PX_PER_PT};
use crate::error::{pdf, Error};
use crate::model::RectPt;
use crate::read::{full_frame, PdfFile};

const MIN_SIDE: f32 = 36.0;

fn sides(full: Frame, margins: [f32; 4]) -> Result<[f32; 4], Error> {
    let [top, right, bottom, left] = margins;
    let (w, h) = full.view_size();
    let (cw, ch) = (w - left - right, h - top - bottom);
    if margins.iter().any(|v| *v < 0.0) || cw < MIN_SIDE || ch < MIN_SIDE {
        return Err(Error::Locked(
            "crop terlalu besar: sisa halaman minimal 36 pt".into(),
        ));
    }
    let area = [left, top, cw, ch].map(|v| v * PX_PER_PT);
    let r = full.rect_from_px(area, 1.0);
    Ok([r.x, r.y, r.x + r.w, r.y + r.h])
}

pub(crate) fn set_crop(doc: &mut Document, page: ObjectId, margins: [f32; 4]) -> Result<(), Error> {
    let values = sides(full_frame(doc, page), margins)?;
    let list = values.iter().map(|&v| Object::Real(f64::from(v))).collect();
    match doc.get_object_mut(page).map_err(pdf)? {
        Object::Dictionary(d) => {
            d.set("CropBox", Object::Array(list));
            Ok(())
        }
        _ => Err(Error::Unsupported("objek bukan halaman".into())),
    }
}

impl PdfFile {
    pub fn margins(&self, index: usize, frame: Frame) -> Result<[f32; 4], Error> {
        let full = full_frame(&self.doc, self.page_id(index)?);
        let [x0, y0, x1, y1] = frame.crop();
        let shown = RectPt {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        };
        let [x, y, w, h] = full.rect_to_px(shown, 1.0).map(|v| v / PX_PER_PT);
        let (fw, fh) = full.view_size();
        Ok([y, fw - x - w, fh - y - h, x].map(|v| v.max(0.0)))
    }

    pub fn crop_frame(&self, index: usize, margins: [f32; 4]) -> Result<Frame, Error> {
        let full = full_frame(&self.doc, self.page_id(index)?);
        Ok(Frame::new(sides(full, margins)?, i64::from(full.rotate())))
    }
}
