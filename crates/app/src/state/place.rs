use annot::{Kind, Style};

use super::art::Drag;
use super::{State, Update};
use crate::tools::draw::INKS;
use crate::tools::fill::{Shape, SIZES};
use crate::tools::signature::library::Saved;

pub struct Place {
    filling: bool,
    shape: Shape,
    size: usize,
    /// Tanda tangan tersimpan (maksimal dua).
    pub(super) lib: Vec<Saved>,
    /// Tanda tangan yang mengikuti kursor sampai ditempel.
    pub(super) armed: Option<Saved>,
    pub(super) drag: Option<Drag>,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            filling: false,
            shape: Shape::default(),
            size: 1,
            lib: Vec::new(),
            armed: None,
            drag: None,
        }
    }
}

impl State {
    pub(super) fn place_tool(&mut self, id: &str) {
        self.place.filling = id == "fill";
        if id != "sign" {
            self.place.armed = None;
        }
        self.place.drag = None;
    }

    pub fn place_shape(&mut self, id: &str) {
        self.place.shape = Shape::from_id(id);
    }

    pub fn place_size(&mut self, index: usize) {
        if index < SIZES.len() {
            self.place.size = index;
        }
    }

    pub fn place_click(&mut self, x: f32, y: f32) -> Update {
        self.close_editor(true);
        if self.place.filling {
            self.stamp_shape(x, y);
        }
        self.steady()
    }

    fn stamp_shape(&mut self, x: f32, y: f32) {
        let Some((page, px, py)) = self.page_point(x, y) else {
            return;
        };
        let Some(&(_, height)) = self.sizes.get(page) else {
            return;
        };
        let (shape, width) = self.place.shape.strokes(SIZES[self.place.size]);
        let strokes: Vec<Vec<[f32; 2]>> = shape
            .into_iter()
            .map(|s| {
                s.into_iter()
                    .map(|[dx, dy]| [px + dx, height - (py + dy)])
                    .collect()
            })
            .collect();
        self.store.begin();
        let color = INKS[self.ink_color].1;
        self.store
            .add_styled(page, Kind::Ink { strokes, width }, color, Style::default());
        self.recompose(page);
    }
}
