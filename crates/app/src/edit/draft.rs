use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use annot::Stamp;
use pdfedit::{ColorRgba, RectPt, TextAlign, TextStyle};
use serde::{Deserialize, Serialize};

pub(super) const ALIGNS: [TextAlign; 4] = [
    TextAlign::Left,
    TextAlign::Center,
    TextAlign::Right,
    TextAlign::Justify,
];

/// Posisi dan gaya kotak.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Look {
    rect: [f32; 4],
    size: f32,
    color: [u8; 3],
    line: f32,
    track: f32,
    align: u8,
}

impl Look {
    pub fn of(r: RectPt, s: &TextStyle) -> Self {
        let align = ALIGNS.iter().position(|a| *a == s.align).unwrap_or(0);
        Self {
            rect: [r.x, r.y, r.w, r.h],
            size: s.font_size,
            color: [s.color.r, s.color.g, s.color.b],
            line: s.line_spacing,
            track: s.char_spacing,
            align: align as u8,
        }
    }

    pub fn rect(&self) -> RectPt {
        let [x, y, w, h] = self.rect;
        RectPt { x, y, w, h }
    }

    pub fn style(&self, base: &TextStyle) -> TextStyle {
        let [r, g, b] = self.color;
        let mut style = base.clone();
        style.font_size = self.size;
        style.color = ColorRgba { r, g, b, a: 255 };
        style.line_spacing = self.line;
        style.char_spacing = self.track;
        style.align = ALIGNS
            .get(usize::from(self.align))
            .copied()
            .unwrap_or(TextAlign::Left);
        style
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    pub page: usize,
    pub id: u32,
    pub content: String,
    #[serde(default)]
    pub look: Option<Look>,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub added: bool,
}

#[derive(Serialize, Deserialize)]
pub(super) struct EditDraft {
    pub stamp: Stamp,
    pub texts: Vec<Entry>,
}

fn file(pdf: &Path) -> PathBuf {
    crate::autosave::draft_file(pdf).with_extension("edit.json")
}

pub(super) fn read(pdf: &Path) -> Option<EditDraft> {
    serde_json::from_slice(&fs::read(file(pdf)).ok()?).ok()
}

pub(super) fn write(pdf: &Path, draft: &EditDraft) -> io::Result<()> {
    let file = file(pdf);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(draft)?)?;
    fs::rename(&tmp, &file)
}

pub(super) fn remove(pdf: &Path) {
    let _ = fs::remove_file(file(pdf));
}
