use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use annot::Stamp;
use pdfedit::{ColorRgba, ListKind, RectPt, Script, TextAlign, TextStyle};
use serde::{Deserialize, Serialize};

use super::decor_draft::PageLook;

pub(super) const ALIGNS: [TextAlign; 4] = [
    TextAlign::Left,
    TextAlign::Center,
    TextAlign::Right,
    TextAlign::Justify,
];

pub(super) const SCRIPTS: [Script; 3] = [Script::Normal, Script::Super, Script::Sub];
pub(super) const LISTS: [ListKind; 3] = [ListKind::None, ListKind::Bullet, ListKind::Number];

/// Posisi dan gaya kotak.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Look {
    rect: [f32; 4],
    size: f32,
    color: [u8; 3],
    line: f32,
    track: f32,
    align: u8,
    #[serde(default)]
    scale: f32,
    #[serde(default)]
    paragraph: f32,
    #[serde(default)]
    script: u8,
    #[serde(default)]
    list: u8,
    #[serde(default)]
    under: bool,
    #[serde(default)]
    strike: bool,
    #[serde(default)]
    turn: f32,
}

impl Look {
    pub fn of(r: RectPt, turn: f32, s: &TextStyle) -> Self {
        let align = ALIGNS.iter().position(|a| *a == s.align).unwrap_or(0);
        Self {
            rect: [r.x, r.y, r.w, r.h],
            size: s.font_size,
            color: [s.color.r, s.color.g, s.color.b],
            line: s.line_spacing,
            track: s.char_spacing,
            align: align as u8,
            scale: s.horizontal_scale,
            paragraph: s.paragraph_spacing,
            script: SCRIPTS.iter().position(|v| *v == s.script).unwrap_or(0) as u8,
            list: LISTS.iter().position(|v| *v == s.list).unwrap_or(0) as u8,
            under: s.underline,
            strike: s.strikethrough,
            turn,
        }
    }

    pub fn turn(&self) -> f32 {
        self.turn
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
        if self.scale > 0.0 {
            style.horizontal_scale = self.scale;
        }
        style.paragraph_spacing = self.paragraph;
        style.script = SCRIPTS
            .get(usize::from(self.script))
            .copied()
            .unwrap_or(Script::Normal);
        style.list = LISTS
            .get(usize::from(self.list))
            .copied()
            .unwrap_or(ListKind::None);
        style.underline = self.under;
        style.strikethrough = self.strike;
        style.align = ALIGNS
            .get(usize::from(self.align))
            .copied()
            .unwrap_or(TextAlign::Left);
        style
    }
}

#[derive(Clone, Serialize, Deserialize)]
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
    #[serde(default)]
    pub decor: Option<Vec<PageLook>>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_survives_json_and_defaults_to_zero() {
        let rect = RectPt {
            x: 1.0,
            y: 2.0,
            w: 3.0,
            h: 4.0,
        };
        let look = Look::of(rect, 45.0, &TextStyle::new("Arial", 12.0));
        let json = serde_json::to_string(&look).unwrap_or_default();
        let back: Option<Look> = serde_json::from_str(&json).ok();
        assert_eq!(back.map(|l| l.turn()), Some(45.0));
        let old = json.replace(",\"turn\":45.0", "");
        let old: Option<Look> = serde_json::from_str(&old).ok();
        assert_eq!(old.map(|l| l.turn()), Some(0.0));
    }
}
