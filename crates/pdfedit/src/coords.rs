use crate::model::RectPt;

/// Piksel per point pada zoom 100%, sama dengan tampilan baca.
pub const PX_PER_PT: f32 = 96.0 / 72.0;
pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 4.0;

/// CropBox dan putaran halaman. Piksel dihitung dari kiri-atas halaman seperti tampil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub(crate) crop: [f32; 4],
    rotate: u16,
}

impl Frame {
    /// `crop` = kiri, bawah, kanan, atas dalam point.
    pub fn new(crop: [f32; 4], rotate: i64) -> Self {
        Self {
            crop: normalize(crop),
            rotate: rotate.rem_euclid(360) as u16,
        }
    }

    pub fn crop(self) -> [f32; 4] {
        self.crop
    }

    pub fn rotate(self) -> u16 {
        self.rotate
    }

    fn size(self) -> (f32, f32) {
        let [left, bottom, right, top] = self.crop;
        (right - left, top - bottom)
    }

    pub fn view_size(self) -> (f32, f32) {
        let (w, h) = self.size();
        if self.rotate % 180 == 90 {
            (h, w)
        } else {
            (w, h)
        }
    }

    pub fn pt_to_px(self, [x, y]: [f32; 2], zoom: f32) -> [f32; 2] {
        let [left, bottom, ..] = self.crop;
        let (w, h) = self.size();
        let (u, v) = (x - left, y - bottom);
        let (px, py) = match self.rotate {
            90 => (v, u),
            180 => (w - u, v),
            270 => (h - v, w - u),
            _ => (u, h - v),
        };
        let s = scale(zoom);
        [px * s, py * s]
    }

    pub fn px_to_pt(self, [px, py]: [f32; 2], zoom: f32) -> [f32; 2] {
        let [left, bottom, ..] = self.crop;
        let (w, h) = self.size();
        let s = scale(zoom);
        let (x, y) = (px / s, py / s);
        let (u, v) = match self.rotate {
            90 => (y, x),
            180 => (w - x, y),
            270 => (w - y, h - x),
            _ => (x, h - y),
        };
        [left + u, bottom + v]
    }

    /// Hasilnya x, y, lebar, tinggi dalam piksel.
    pub fn rect_to_px(self, r: RectPt, zoom: f32) -> [f32; 4] {
        let [ax, ay] = self.pt_to_px([r.x, r.y], zoom);
        let [bx, by] = self.pt_to_px([r.x + r.w, r.y + r.h], zoom);
        [ax.min(bx), ay.min(by), (bx - ax).abs(), (by - ay).abs()]
    }

    pub fn rect_from_px(self, [x, y, w, h]: [f32; 4], zoom: f32) -> RectPt {
        let [ax, ay] = self.px_to_pt([x, y], zoom);
        let [bx, by] = self.px_to_pt([x + w, y + h], zoom);
        RectPt {
            x: ax.min(bx),
            y: ay.min(by),
            w: (bx - ax).abs(),
            h: (by - ay).abs(),
        }
    }
}

pub(crate) fn normalize([x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
    [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
}

fn scale(zoom: f32) -> f32 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM) * PX_PER_PT
}
