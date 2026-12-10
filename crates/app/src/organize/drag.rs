use super::grid::Slot;

// Gerak mouse di bawah ambang ini dihitung klik, bukan seretan.
const SLOP: f32 = 4.0;

struct Press {
    x: f32,
    y: f32,
    index: usize,
}

/// Hasil satu tekan-lepas.
pub struct Release {
    pub index: usize,
    pub dragged: bool,
    /// Celah tujuan bila seretan berakhir di atas grid.
    pub gap: Option<usize>,
}

#[derive(Default)]
pub struct Drag {
    press: Option<Press>,
    moving: bool,
    pub slot: Option<Slot>,
}

impl Drag {
    pub fn start(&mut self, x: f32, y: f32, index: usize) {
        *self = Self {
            press: Some(Press { x, y, index }),
            moving: false,
            slot: None,
        };
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    /// True bila sedang menyeret (gerak sudah melewati ambang).
    pub fn moved(&mut self, x: f32, y: f32) -> bool {
        let Some(press) = &self.press else {
            return false;
        };
        if (x - press.x).hypot(y - press.y) > SLOP {
            self.moving = true;
        }
        self.moving
    }

    pub fn end(&mut self) -> Option<Release> {
        let press = self.press.take()?;
        let release = Release {
            index: press.index,
            dragged: self.moving,
            gap: self.slot.map(|s| s.gap).filter(|_| self.moving),
        };
        self.moving = false;
        self.slot = None;
        Some(release)
    }
}
