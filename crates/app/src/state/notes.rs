use std::rc::Rc;

use annot::{Kind, NOTE_SIZE};
use slint::{Color, ModelRc};

use super::{State, Update, View};
use crate::app::CommentItem;
use crate::tools::highlight::{Marker, PALETTE};

// Teks komentar di panel dipotong supaya daftar tetap ringkas.
const PREVIEW_CHARS: usize = 140;

/// Komentar yang sedang diedit.
pub struct Edit {
    pub id: u64,
    /// Catatan baru: dibuang bila ditutup tanpa isi.
    pub fresh: bool,
    pub draft: String,
}

impl State {
    pub fn comments_model(&self) -> ModelRc<CommentItem> {
        ModelRc::from(Rc::clone(&self.comments))
    }

    pub fn comment_picked(&mut self) -> (Update, String) {
        let id = self.picked;
        self.open_editor(id, false)
    }

    /// Menyorot seleksi lalu membuka editor komentar untuk sorotan itu.
    pub fn comment_selection(&mut self) -> (Update, String) {
        let id = self.apply_marker(Marker::Highlight);
        self.picked = id;
        self.refresh_overlay();
        self.open_editor(id, false)
    }

    /// Alat catatan: klik catatan lama membukanya, klik tempat kosong membuat catatan baru.
    pub fn note_click(&mut self, x: f32, y: f32) -> (Update, String) {
        self.close_editor(true);
        self.pick_at(x, y);
        if self.picked.is_some() {
            self.refresh_overlay();
            let id = self.picked;
            return self.open_editor(id, false);
        }
        let Some((page, px, py)) = self.page_point(x, y) else {
            return (self.steady(), String::new());
        };
        let Some(&(_, height)) = self.sizes.get(page) else {
            return (self.steady(), String::new());
        };
        let half = NOTE_SIZE / 2.0;
        let point = [px - half, height - py + half];
        self.store.begin();
        let id = self
            .store
            .add(page, Kind::Note { point }, PALETTE[self.color].1);
        self.recompose(page);
        self.picked = Some(id);
        self.refresh_overlay();
        self.refresh_comments();
        self.open_editor(Some(id), true)
    }

    /// Dari panel komentar: gulir ke anotasi, pilih, dan buka editornya.
    pub fn comment_focus(&mut self, id: i32) -> (Update, String) {
        self.close_editor(true);
        let Ok(id) = u64::try_from(id) else {
            return (self.steady(), String::new());
        };
        let top = self
            .store
            .get(id)
            .and_then(|a| self.annotation_rects(a, 0.0))
            .and_then(|r| r.first().map(|r| r[1]));
        let Some(top) = top else {
            return (self.steady(), String::new());
        };
        self.picked = Some(id);
        self.selection.clear();
        let max_top = (self.layout.total() - self.view.height).max(0.0);
        let view = View {
            top: (top - self.view.height / 3.0).clamp(0.0, max_top),
            ..self.view
        };
        let scroll = self.settle(view).scroll_to;
        let (mut update, text) = self.open_editor(Some(id), false);
        update.scroll_to = scroll;
        (update, text)
    }

    pub fn note_changed(&mut self, text: &str) {
        if let Some(edit) = &mut self.edit {
            edit.draft = text.to_string();
        }
    }

    pub fn note_has_text(&self) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|e| !e.draft.trim().is_empty())
    }

    pub fn note_save(&mut self) -> Update {
        self.close_editor(true);
        self.steady()
    }

    /// Catatan dihapus utuh; pada sorotan/garis bawah hanya komentarnya yang dihapus.
    pub fn note_remove(&mut self) -> Update {
        if let Some(edit) = self.edit.take() {
            if !edit.fresh {
                self.store.begin();
            }
            let sticky = self
                .store
                .get(edit.id)
                .is_some_and(|a| matches!(a.kind, Kind::Note { .. }));
            if sticky {
                self.remove_annotation(edit.id);
            } else {
                self.store.set_note(edit.id, None);
                if let Some(page) = self.store.get(edit.id).map(|a| a.page) {
                    self.recompose(page);
                }
                self.refresh_comments();
            }
        }
        self.steady()
    }

    pub(super) fn close_editor(&mut self, save: bool) {
        let Some(edit) = self.edit.take() else { return };
        let text = edit.draft.trim();
        if !edit.fresh {
            self.store.begin();
        }
        if save {
            self.store
                .set_note(edit.id, (!text.is_empty()).then(|| text.to_string()));
        }
        let page = self.store.get(edit.id).map(|a| a.page);
        let empty = self.store.get(edit.id).is_some_and(|a| a.note.is_none());
        if edit.fresh && empty {
            self.remove_annotation(edit.id);
        } else if let Some(page) = page {
            self.recompose(page);
        }
        self.refresh_comments();
    }

    /// Posisi editor (x kiri, y bawah anotasi) di koordinat konten.
    pub(super) fn editor_at(&self) -> Option<[f32; 2]> {
        let id = self.edit.as_ref()?.id;
        let rects = self.annotation_rects(self.store.get(id)?, 0.0)?;
        let left = rects.iter().map(|r| r[0]).fold(f32::MAX, f32::min);
        let bottom = rects.iter().map(|r| r[1] + r[3]).fold(f32::MIN, f32::max);
        Some([left, bottom])
    }

    pub(super) fn refresh_comments(&mut self) {
        let mut rows: Vec<(usize, f32, CommentItem)> = self
            .store
            .iter()
            .filter(|a| a.note.is_some() || matches!(a.kind, Kind::Note { .. }))
            .map(|a| {
                let top = a
                    .kind
                    .bounds()
                    .iter()
                    .map(|q| q.top)
                    .fold(f32::MIN, f32::max);
                let [r, g, b] = a.color;
                let item = CommentItem {
                    id: a.id as i32,
                    page: a.page as i32 + 1,
                    color: Color::from_rgb_u8(r, g, b),
                    text: preview(a.note.as_deref().unwrap_or("")).into(),
                    sticky: matches!(a.kind, Kind::Note { .. }),
                };
                (a.page, -top, item)
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        self.comments
            .set_vec(rows.into_iter().map(|r| r.2).collect::<Vec<_>>());
    }

    pub(super) fn open_editor(&mut self, id: Option<u64>, fresh: bool) -> (Update, String) {
        let found =
            id.and_then(|id| Some((id, self.store.get(id)?.note.clone().unwrap_or_default())));
        let Some((id, text)) = found else {
            return (self.steady(), String::new());
        };
        self.edit = Some(Edit {
            id,
            fresh,
            draft: text.clone(),
        });
        (self.steady(), text)
    }
}

fn preview(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > PREVIEW_CHARS {
        format!("{}…", flat.chars().take(PREVIEW_CHARS).collect::<String>())
    } else {
        flat
    }
}
