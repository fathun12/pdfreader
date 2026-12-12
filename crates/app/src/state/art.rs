use annot::{Kind, Placement};

use super::{State, Update};
use crate::tools::signature::library::{Saved, MAX};
use crate::tools::signature::{color_of, default_width};

const MIN_WIDTH: f32 = 16.0;

/// Geser atau ubah ukuran yang sedang berjalan. Seluruh gerakan satu langkah undo.
pub(super) struct Drag {
    id: u64,
    from: [f32; 2],
    center: [f32; 2],
    start: Placement,
    resize: bool,
}

impl State {
    pub fn sign_load(&mut self, list: Vec<Saved>) {
        self.place.lib = list;
    }

    pub fn sign_slots(&self) -> Vec<Saved> {
        self.place.lib.clone()
    }

    pub fn sign_add(&mut self, saved: Saved) -> Option<usize> {
        if self.place.lib.len() >= MAX {
            return None;
        }
        self.place.lib.push(saved);
        Some(self.place.lib.len() - 1)
    }

    pub fn sign_remove(&mut self, index: usize) -> bool {
        if index >= self.place.lib.len() {
            return false;
        }
        self.place.lib.remove(index);
        self.place.armed = None;
        true
    }

    pub fn place_arm(&mut self, index: usize) -> Option<Saved> {
        let saved = self.place.lib.get(index)?.clone();
        self.place.armed = Some(saved.clone());
        Some(saved)
    }

    pub fn art_hit(&self, x: f32, y: f32) -> bool {
        self.art_at(x, y).is_some()
    }

    pub fn art_dragging(&self) -> bool {
        self.place.drag.is_some()
    }

    /// Klik di halaman: menempel bila siap, bila tidak memilih dan mulai menggeser.
    pub fn art_down(&mut self, x: f32, y: f32) -> Update {
        self.close_editor(true);
        self.selection.clear();
        if let Some(saved) = self.place.armed.take() {
            self.stamp_art(saved, x, y);
        } else if let Some(id) = self.art_at(x, y) {
            self.picked = Some(id);
            self.place.drag = self.begin_drag(id, x, y, false);
        } else {
            self.picked = None;
        }
        self.refresh_overlay();
        self.steady()
    }

    /// Menekan pegangan ubah ukuran di sudut kotak.
    pub fn art_grip(&mut self, x: f32, y: f32) -> Update {
        if let Some(id) = self.picked {
            self.place.drag = self.begin_drag(id, x, y, true);
        }
        self.steady()
    }

    pub fn art_move(&mut self, x: f32, y: f32) -> Update {
        let Some(drag) = &self.place.drag else {
            return self.steady();
        };
        let (id, from, center, start, resize) =
            (drag.id, drag.from, drag.center, drag.start, drag.resize);
        let Some(page) = self.store.get(id).map(|a| a.page) else {
            return self.steady();
        };
        let Some(&(pw, ph)) = self.sizes.get(page) else {
            return self.steady();
        };
        let ppp = self
            .layout
            .slot(page)
            .map_or(1.0, |s| s.w / pw.max(1.0))
            .max(0.01);
        let now = self.content_at(x, y);
        let at = if resize {
            let (gx, gy) = (from[0] - center[0], from[1] - center[1]);
            let len2 = gx * gx + gy * gy;
            if len2 < 1.0 {
                return self.steady();
            }
            let ratio = ((now[0] - center[0]) * gx + (now[1] - center[1]) * gy) / len2;
            Placement {
                width: (start.width * ratio).clamp(MIN_WIDTH, pw.max(MIN_WIDTH)),
                ..start
            }
        } else {
            Placement {
                x: (start.x + (now[0] - from[0]) / ppp).clamp(0.0, pw),
                y: (start.y - (now[1] - from[1]) / ppp).clamp(0.0, ph),
                ..start
            }
        };
        if self.store.set_art(id, at).is_some() {
            self.recompose(page);
            self.refresh_overlay();
        }
        self.steady()
    }

    pub fn art_up(&mut self) -> Update {
        self.place.drag = None;
        self.steady()
    }

    pub fn art_scale(&mut self, factor: f32) -> Update {
        self.art_edit(|at, pw| Placement {
            width: (at.width * factor).clamp(MIN_WIDTH, pw.max(MIN_WIDTH)),
            ..at
        })
    }

    pub fn art_turn(&mut self, degrees: f32) -> Update {
        self.art_edit(|at, _| Placement {
            turn: (at.turn + degrees).rem_euclid(360.0),
            ..at
        })
    }

    pub fn art_flip(&mut self) -> Update {
        self.art_edit(|at, _| Placement {
            flip: !at.flip,
            ..at
        })
    }

    /// Geser dengan panah keyboard; dx dan dy dalam point, dy positif ke bawah.
    pub fn art_nudge(&mut self, dx: f32, dy: f32) -> Update {
        self.art_edit(|at, _| Placement {
            x: at.x + dx,
            y: at.y - dy,
            ..at
        })
    }

    /// Kotak tanda tangan terpilih di koordinat konten.
    pub(super) fn picked_art(&self) -> Option<[f32; 4]> {
        let a = self.store.get(self.picked?)?;
        if !matches!(a.kind, Kind::Art { .. }) {
            return None;
        }
        self.annotation_rects(a, 0.0)?.first().copied()
    }

    fn art_edit(&mut self, f: impl FnOnce(Placement, f32) -> Placement) -> Update {
        let Some(id) = self.picked else {
            return self.steady();
        };
        let Some(a) = self.store.get(id) else {
            return self.steady();
        };
        let Kind::Art { at, .. } = &a.kind else {
            return self.steady();
        };
        let (page, at) = (a.page, *at);
        let pw = self.sizes.get(page).map_or(612.0, |s| s.0);
        self.store.begin();
        if self.store.set_art(id, f(at, pw)).is_some() {
            self.recompose(page);
            self.refresh_overlay();
        }
        self.steady()
    }

    fn art_at(&self, x: f32, y: f32) -> Option<u64> {
        let (page, px, py) = self.page_point(x, y)?;
        let &(_, height) = self.sizes.get(page)?;
        self.store.hit_art(page, px, height - py, 1.0)
    }

    fn content_at(&self, x: f32, y: f32) -> [f32; 2] {
        [self.view.left + x, self.view.top + y]
    }

    fn begin_drag(&mut self, id: u64, x: f32, y: f32, resize: bool) -> Option<Drag> {
        let a = self.store.get(id)?;
        let Kind::Art { at, .. } = &a.kind else {
            return None;
        };
        let start = *at;
        let rect = *self.annotation_rects(a, 0.0)?.first()?;
        let center = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
        self.store.begin();
        Some(Drag {
            id,
            from: self.content_at(x, y),
            center,
            start,
            resize,
        })
    }

    fn stamp_art(&mut self, saved: Saved, x: f32, y: f32) {
        let Some((page, px, py)) = self.page_point(x, y) else {
            return;
        };
        let Some(&(pw, ph)) = self.sizes.get(page) else {
            return;
        };
        let at = Placement {
            x: px.clamp(0.0, pw),
            y: (ph - py).clamp(0.0, ph),
            width: default_width(saved.size).min(pw),
            turn: 0.0,
            flip: false,
        };
        let color = color_of(&saved.art);
        self.store.begin();
        let kind = Kind::Art {
            art: saved.art,
            size: saved.size,
            at,
        };
        let id = self.store.add(page, kind, color);
        self.picked = Some(id);
        self.recompose(page);
    }
}
