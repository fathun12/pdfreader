use std::path::PathBuf;

use annot::{Kind, Style};
use engine::PageText;
use pdfops::Edit;

use super::art::Drag;
use super::{State, Update};
use crate::app::OverlayItem;
use crate::overlay;
use crate::tools::draw::INKS;
use crate::tools::fill::{Shape, SIZES};
use crate::tools::select;
use crate::tools::signature::library::Saved;

// Ukuran font untuk teks baru, dalam point.
const NEW_TEXT_SIZE: f32 = 12.0;
const LINE_SLOP: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Active {
    None,
    Fill,
    Sign,
    Edit,
}

impl Active {
    fn from_id(id: &str) -> Self {
        match id {
            "fill" => Self::Fill,
            "sign" => Self::Sign,
            "edit" => Self::Edit,
            _ => Self::None,
        }
    }
}

/// Sasaran editor teks.
enum Retype {
    Line {
        page: usize,
        rect: [f32; 4],
        original: String,
    },
    New {
        page: usize,
        at: [f32; 2],
    },
}

/// Satu pekerjaan edit teks: dibuat saat Terapkan, dijalankan setelah pdfium melepas file.
pub struct Job {
    pub src: PathBuf,
    pub page: usize,
    pub edit: Edit,
    pub text: String,
    pub plan: annot::Plan,
}

/// Hasil klik alat Isi atau Edit teks.
pub enum Click {
    Done,
    Edit(String),
}

pub struct Place {
    tool: Active,
    shape: Shape,
    size: usize,
    retype: Option<Retype>,
    job: Option<Job>,
    /// Tanda tangan tersimpan (maksimal dua).
    pub(super) lib: Vec<Saved>,
    /// Tanda tangan yang mengikuti kursor sampai ditempel.
    pub(super) armed: Option<Saved>,
    pub(super) drag: Option<Drag>,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            tool: Active::None,
            shape: Shape::default(),
            size: 1,
            retype: None,
            job: None,
            lib: Vec::new(),
            armed: None,
            drag: None,
        }
    }
}

impl State {
    pub(super) fn place_tool(&mut self, id: &str) {
        self.place.tool = Active::from_id(id);
        if id != "sign" {
            self.place.armed = None;
        }
        self.place.drag = None;
        if self.place.retype.take().is_some() {
            self.refresh_overlay();
        }
    }

    pub fn place_shape(&mut self, id: &str) {
        self.place.shape = Shape::from_id(id);
    }

    pub fn place_size(&mut self, index: usize) {
        if index < SIZES.len() {
            self.place.size = index;
        }
    }

    pub fn place_click(&mut self, x: f32, y: f32) -> (Update, Click) {
        self.close_editor(true);
        let click = match self.place.tool {
            Active::Fill => {
                self.stamp_shape(x, y);
                Click::Done
            }
            Active::Edit => self.begin_retype(x, y),
            Active::Sign | Active::None => Click::Done,
        };
        (self.steady(), click)
    }

    pub fn retype_cancel(&mut self) {
        self.place.retype = None;
        self.refresh_overlay();
    }

    /// Menyiapkan penulisan ke file. Pdfium melepas file dulu; lanjutannya di `take_retype`.
    pub fn retype_apply(&mut self, text: String) -> Result<Update, &'static str> {
        if self.saving || self.locked() {
            return Err("Selesaikan proses yang sedang berjalan dulu");
        }
        let Some(src) = self.path.clone() else {
            return Err("Tidak ada dokumen terbuka");
        };
        match &self.place.retype {
            None => return Err("Tidak ada teks yang dipilih"),
            Some(Retype::New { .. }) if text.trim().is_empty() => {
                return Err("Ketik teksnya dulu");
            }
            Some(Retype::Line { original, .. }) if text.trim_end() == original => {
                return Err("Teks tidak berubah");
            }
            Some(_) => {}
        }
        let Some(target) = self.place.retype.take() else {
            return Err("Tidak ada teks yang dipilih");
        };
        let (page, edit) = match target {
            Retype::Line { page, rect, .. } => (page, Edit::Replace { rect }),
            Retype::New { page, at } => (
                page,
                Edit::Add {
                    at,
                    size: NEW_TEXT_SIZE,
                },
            ),
        };
        self.close_editor(true);
        let plan = self.store.plan();
        self.place.job = Some(Job {
            src,
            page,
            edit,
            text,
            plan,
        });
        self.saving = true;
        if let Some(worker) = &self.worker {
            worker.detach();
        }
        self.refresh_overlay();
        Ok(self.steady())
    }

    pub fn take_retype(&mut self) -> Option<Job> {
        self.place.job.take()
    }

    /// File sudah ditulis: dibuka ulang, anotasi dimuat dari file.
    pub fn retype_done(&mut self, job: &Job) {
        self.saving = false;
        self.request_open(job.src.clone());
    }

    pub(super) fn retype_row(&self, dpr: f32) -> Option<OverlayItem> {
        let Some(Retype::Line { page, rect, .. }) = &self.place.retype else {
            return None;
        };
        if !self.range.contains(page) {
            return None;
        }
        let rects = self.content_rects(*page, vec![*rect])?;
        overlay::render(&rects, dpr, overlay::SELECTION)
    }

    fn begin_retype(&mut self, x: f32, y: f32) -> Click {
        let Some((page, px, py)) = self.page_point(x, y) else {
            return Click::Done;
        };
        let found = self.texts.get(&page).and_then(|t| line_at(t, px, py));
        let text = found.as_ref().map(|f| f.1.clone()).unwrap_or_default();
        self.place.retype = Some(match found {
            Some((rect, original)) => Retype::Line {
                page,
                rect,
                original,
            },
            None => Retype::New { page, at: [px, py] },
        });
        self.refresh_overlay();
        Click::Edit(text)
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

fn line_at(text: &PageText, x: f32, y: f32) -> Option<([f32; 4], String)> {
    let last = text.glyphs.len().checked_sub(1)?;
    let rects = select::line_rects(text, 0, last);
    let words = select::lines_text(text, 0, last);
    rects
        .into_iter()
        .zip(words)
        .find(|(rect, _)| near(rect, x, y))
}

fn near(&[rx, ry, rw, rh]: &[f32; 4], x: f32, y: f32) -> bool {
    x >= rx - LINE_SLOP
        && x <= rx + rw + LINE_SLOP
        && y >= ry - LINE_SLOP
        && y <= ry + rh + LINE_SLOP
}
