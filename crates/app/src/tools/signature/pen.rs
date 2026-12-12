use std::time::Instant;

use slint::Image;
use tiny_skia::{Color, Pixmap};

use super::{Signature, PAD_H, PAD_W};
use crate::bridge;
use crate::overlay::sign;

// Ujung pena menyusul mouse lewat pegas; satuan piksel dan detik, langkah tetap.
const STEP: f32 = 1.0 / 240.0;
const STIFFNESS: f32 = 2600.0;
const DAMPING: f32 = 78.0;
// Tebal mengikuti kecepatan: pelan tebal, cepat tipis.
const MAX_WIDTH: f32 = 3.6;
const MIN_WIDTH: f32 = 1.1;
const SPEED_FOR_MIN: f32 = 1800.0;
const WIDTH_EASE: f32 = 0.08;
const MIN_GAP: f32 = 0.6;
// Awal dan akhir goresan meruncing sepanjang sekian titik.
const TAPER: f32 = 7.0;
const INK: [u8; 4] = [0x1E, 0x3A, 0x8A, 0xFF];

#[derive(Clone, Copy)]
struct Pt {
    x: f32,
    y: f32,
    w: f32,
}

pub struct Pad {
    strokes: Vec<Vec<Pt>>,
    held: bool,
    target: [f32; 2],
    pos: [f32; 2],
    vel: [f32; 2],
    speed: f32,
    width: f32,
    carry: f32,
    last: Option<Instant>,
    painted: usize,
    canvas: Option<Pixmap>,
    dpr: f32,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            strokes: Vec::new(),
            held: false,
            target: [0.0; 2],
            pos: [0.0; 2],
            vel: [0.0; 2],
            speed: 0.0,
            width: MAX_WIDTH,
            carry: 0.0,
            last: None,
            painted: 0,
            canvas: None,
            dpr: 1.0,
        }
    }
}

impl Pad {
    pub fn reset(&mut self, dpr: f32) {
        *self = Self::default();
        self.dpr = dpr.max(1.0);
        let (w, h) = (PAD_W * self.dpr, PAD_H * self.dpr);
        self.canvas = Pixmap::new(w.ceil() as u32, h.ceil() as u32);
    }

    pub fn count(&self) -> usize {
        self.strokes.len()
    }

    pub fn image(&self) -> Option<Image> {
        self.canvas.as_ref().map(bridge::from_pixmap)
    }

    pub fn down(&mut self, x: f32, y: f32) {
        // Goresan sebelumnya ditutup dulu supaya ujungnya meruncing.
        self.redraw();
        self.held = true;
        self.pos = [x, y];
        self.target = [x, y];
        self.vel = [0.0; 2];
        self.width = MAX_WIDTH;
        self.carry = 0.0;
        self.last = None;
        self.strokes.push(vec![Pt { x, y, w: MAX_WIDTH }]);
        self.painted = 0;
    }

    pub fn retarget(&mut self, x: f32, y: f32) {
        self.target = [x, y];
    }

    pub fn up(&mut self) {
        self.held = false;
    }

    pub fn undo(&mut self) {
        self.strokes.pop();
        self.redraw();
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
        self.redraw();
    }

    /// Satu langkah waktu. False bila pena sudah diam dan goresan sudah ditutup.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.strokes.is_empty() {
            return false;
        }
        let elapsed = self
            .last
            .map_or(STEP, |t| now.duration_since(t).as_secs_f32().min(0.05));
        self.last = Some(now);
        self.carry += elapsed;
        while self.carry >= STEP {
            self.step();
            self.carry -= STEP;
        }
        self.paint_new();
        let caught_up = (self.target[0] - self.pos[0]).hypot(self.target[1] - self.pos[1]) < 0.3
            && self.speed < 5.0;
        if self.held || !caught_up {
            return true;
        }
        self.last = None;
        self.redraw();
        false
    }

    pub fn finish(&self) -> Option<Signature> {
        let strokes: Vec<Vec<[f32; 3]>> = self.strokes.iter().map(|s| widths(s, false)).collect();
        let mut points = strokes.iter().flatten();
        let &[x0, y0, w0] = points.next()?;
        let mut b = [x0 - w0 / 2.0, y0 - w0 / 2.0, x0 + w0 / 2.0, y0 + w0 / 2.0];
        for &[x, y, w] in points {
            b = [
                b[0].min(x - w / 2.0),
                b[1].min(y - w / 2.0),
                b[2].max(x + w / 2.0),
                b[3].max(y + w / 2.0),
            ];
        }
        let moved = strokes
            .iter()
            .map(|s| s.iter().map(|&[x, y, w]| [x - b[0], y - b[1], w]).collect())
            .collect();
        Some(Signature {
            width: b[2] - b[0],
            height: b[3] - b[1],
            strokes: moved,
        })
    }

    fn step(&mut self) {
        for axis in 0..2 {
            let accel = (self.target[axis] - self.pos[axis]) * STIFFNESS - self.vel[axis] * DAMPING;
            self.vel[axis] += accel * STEP;
            self.pos[axis] += self.vel[axis] * STEP;
        }
        self.speed = self.vel[0].hypot(self.vel[1]);
        let slow = 1.0 - (self.speed / SPEED_FOR_MIN).clamp(0.0, 1.0);
        let goal = MIN_WIDTH + (MAX_WIDTH - MIN_WIDTH) * slow;
        self.width += (goal - self.width) * WIDTH_EASE;
        let (pos, width) = (self.pos, self.width);
        if let Some(stroke) = self.strokes.last_mut() {
            let far = stroke
                .last()
                .is_none_or(|p| (pos[0] - p.x).hypot(pos[1] - p.y) >= MIN_GAP);
            if far {
                stroke.push(Pt {
                    x: pos[0],
                    y: pos[1],
                    w: width,
                });
            }
        }
    }

    fn paint_new(&mut self) {
        let (Some(canvas), Some(stroke)) = (self.canvas.as_mut(), self.strokes.last()) else {
            return;
        };
        let from = self.painted.saturating_sub(1);
        sign::paint(canvas, &widths(stroke, true)[from..], self.dpr, INK);
        self.painted = stroke.len();
    }

    fn redraw(&mut self) {
        let Some(canvas) = self.canvas.as_mut() else {
            return;
        };
        canvas.fill(Color::TRANSPARENT);
        let last = self.strokes.len().saturating_sub(1);
        for (k, stroke) in self.strokes.iter().enumerate() {
            let open = self.held && k == last;
            sign::paint(canvas, &widths(stroke, open), self.dpr, INK);
        }
        self.painted = self.strokes.last().map_or(0, Vec::len);
    }
}

/// Titik dengan tebal yang sudah meruncing; `open` = ujung akhir belum ditutup.
fn widths(stroke: &[Pt], open: bool) -> Vec<[f32; 3]> {
    let n = stroke.len();
    stroke
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if n == 1 && !open {
                return [p.x, p.y, p.w * 0.8];
            }
            let start = ((i as f32 + 1.0) / TAPER).min(1.0);
            let end = if open {
                1.0
            } else {
                ((n - i) as f32 / TAPER).min(1.0)
            };
            [p.x, p.y, p.w * (0.35 + 0.65 * start.min(end))]
        })
        .collect()
}
