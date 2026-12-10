pub mod drag;
pub mod entry;
pub mod grid;
pub mod pics;

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use engine::{PageBitmap, PageSize};

use crate::app::CellItem;
use crate::thumbs;
use drag::Drag;
use entry::Entry;
use grid::Grid;
use pics::Pics;

/// Mode atur halaman: susunan baru, thumbnail, seretan, dan riwayat undo.
pub struct Organizer {
    entries: Vec<Entry>,
    pics: Pics,
    drag: Drag,
    grid: Grid,
    top: f32,
    height: f32,
    anchor: usize,
    undo: Vec<Vec<Entry>>,
}

impl Organizer {
    pub fn new(sizes: &[PageSize]) -> Self {
        Self {
            entries: entry::originals(sizes),
            pics: Pics::default(),
            drag: Drag::default(),
            grid: Grid::new(800.0),
            top: 0.0,
            height: 0.0,
            anchor: 0,
            undo: Vec::new(),
        }
    }

    pub fn set_view(&mut self, top: f32, width: f32, height: f32) {
        self.grid = Grid::new(width);
        self.top = top;
        self.height = height;
    }

    pub fn height(&self) -> f32 {
        self.grid.height(self.entries.len())
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    pub fn selected(&self) -> usize {
        self.entries.iter().filter(|e| e.selected).count()
    }

    pub fn changed(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn dragging(&self) -> bool {
        self.drag.moving()
    }

    /// Garis penanda tujuan seretan: (x, y, tinggi).
    pub fn caret(&self) -> Option<(f32, f32, f32)> {
        self.drag.slot.map(|s| s.caret)
    }

    pub fn layout(&self) -> Vec<pdfops::Page> {
        self.entries
            .iter()
            .map(|e| match e.source {
                Some(index) => pdfops::Page::Source {
                    index,
                    turn: e.turn,
                },
                None => pdfops::Page::Blank {
                    width: e.size.0,
                    height: e.size.1,
                },
            })
            .collect()
    }

    pub fn picture(&mut self, source: usize, bitmap: Arc<PageBitmap>) {
        if !self.pics.has(source) {
            self.pics.add(source, bitmap);
        }
    }

    /// Thumbnail yang terlihat tapi belum ada: (halaman dari 0, lebar px).
    pub fn wanted(&self) -> Vec<(i32, u32)> {
        self.visible_entries()
            .iter()
            .filter_map(|e| e.source)
            .filter(|&s| !self.pics.has(s))
            .filter_map(|s| i32::try_from(s).ok())
            .map(|s| (s, thumbs::WIDTH))
            .collect()
    }

    pub fn cells(&mut self) -> Vec<CellItem> {
        let range = self.visible();
        let shown: HashSet<usize> = self
            .visible_entries()
            .iter()
            .filter_map(|e| e.source)
            .collect();
        self.pics.keep(&shown);
        range.filter_map(|index| self.cell(index)).collect()
    }

    pub fn down(&mut self, x: f32, y: f32, ctrl: bool, shift: bool) {
        let Some(index) = self.grid.cell_at(x, y, self.entries.len()) else {
            if !ctrl && !shift {
                self.select(|_| false);
            }
            return;
        };
        if shift {
            let (from, to) = (self.anchor.min(index), self.anchor.max(index));
            self.select(|k| (from..=to).contains(&k));
        } else if ctrl {
            if let Some(e) = self.entries.get_mut(index) {
                e.selected = !e.selected;
            }
            self.anchor = index;
        } else {
            if !self.entries.get(index).is_some_and(|e| e.selected) {
                self.select(|k| k == index);
            }
            self.anchor = index;
            self.drag.start(x, y, index);
        }
    }

    pub fn drag_to(&mut self, x: f32, y: f32) {
        if self.drag.moved(x, y) {
            self.drag.slot = self.grid.slot_at(x, y, self.entries.len());
        }
    }

    pub fn release(&mut self) {
        let Some(end) = self.drag.end() else { return };
        match end.gap {
            Some(gap) => self.edit(|e| entry::relocate(e, gap)),
            None if !end.dragged => self.select(|k| k == end.index),
            None => {}
        }
    }

    pub fn turn(&mut self, delta: i32) {
        self.edit(|e| entry::rotate(e, delta));
    }

    pub fn remove(&mut self) {
        self.edit(entry::delete);
    }

    pub fn add_blank(&mut self) {
        self.edit(entry::blank);
    }

    pub fn select_all(&mut self) {
        self.select(|_| true);
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.entries = previous;
            self.drag = Drag::default();
        }
    }

    fn visible(&self) -> Range<usize> {
        self.grid
            .visible(self.top, self.height, self.entries.len())
    }

    fn visible_entries(&self) -> &[Entry] {
        self.entries.get(self.visible()).unwrap_or_default()
    }

    fn select(&mut self, keep: impl Fn(usize) -> bool) {
        for (index, e) in self.entries.iter_mut().enumerate() {
            e.selected = keep(index);
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut Vec<Entry>) -> bool) {
        let before = self.entries.clone();
        if change(&mut self.entries) {
            self.undo.push(before);
            self.anchor = self.entries.iter().position(|e| e.selected).unwrap_or(0);
        }
    }

    fn cell(&mut self, index: usize) -> Option<CellItem> {
        let entry = self.entries.get(index)?;
        let (x, y) = self.grid.pos(index);
        let (px, py, pw, ph) = grid::fit(entry.size);
        let image = entry.source.and_then(|s| self.pics.image(s, entry.turn));
        let number = index + 1;
        let caption = if entry.source.is_some() {
            number.to_string()
        } else {
            format!("{number} · kosong")
        };
        Some(CellItem {
            x,
            y,
            w: grid::BOX_W,
            h: grid::BOX_H,
            label_h: grid::LABEL,
            px,
            py,
            pw,
            ph,
            ready: entry.source.is_none() || image.is_some(),
            source: image.unwrap_or_default(),
            selected: entry.selected,
            caption: caption.into(),
        })
    }
}