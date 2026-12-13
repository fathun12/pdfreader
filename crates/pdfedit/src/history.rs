use std::collections::BTreeMap;

use crate::command::EditCommand;
use crate::error::Error;
use crate::model::PdfPageModel;

/// Halaman yang sudah dibaca, dengan kunci nomor halaman.
pub type Pages = BTreeMap<usize, PdfPageModel>;

struct Step {
    page: usize,
    group: Option<u32>,
    command: Box<dyn EditCommand>,
}

#[derive(Default)]
pub struct HistoryManager {
    undo_stack: Vec<Step>,
    redo_stack: Vec<Step>,
}

impl HistoryManager {
    pub fn apply(
        &mut self,
        pages: &mut Pages,
        page: usize,
        command: Box<dyn EditCommand>,
    ) -> Result<(), Error> {
        self.push(pages, page, command, None)
    }

    /// Langkah bernomor kelompok sama diurungkan dan diulang sekaligus.
    pub fn apply_grouped(
        &mut self,
        pages: &mut Pages,
        page: usize,
        command: Box<dyn EditCommand>,
        group: u32,
    ) -> Result<(), Error> {
        self.push(pages, page, command, Some(group))
    }

    fn push(
        &mut self,
        pages: &mut Pages,
        page: usize,
        mut command: Box<dyn EditCommand>,
        group: Option<u32>,
    ) -> Result<(), Error> {
        command.execute(pages.get_mut(&page).ok_or(Error::NoPage(page))?)?;
        self.undo_stack.push(Step {
            page,
            group,
            command,
        });
        self.redo_stack.clear();
        Ok(())
    }

    /// Membatalkan satu langkah terakhir dan membuangnya (tidak masuk redo).
    pub fn revert(&mut self, pages: &mut Pages) {
        let Some(mut step) = self.undo_stack.pop() else {
            return;
        };
        if let Some(page) = pages.get_mut(&step.page) {
            let _ = step.command.undo(page);
        }
    }

    /// Mengembalikan halaman yang berubah, atau `None` bila tidak ada langkah.
    pub fn undo(&mut self, pages: &mut Pages) -> Result<Option<usize>, Error> {
        let Some((first, group)) = self.undo_stack.last().map(|s| (s.page, s.group)) else {
            return Ok(None);
        };
        while let Some(mut step) = self.undo_stack.pop() {
            let page = step.page;
            let done = pages
                .get_mut(&page)
                .ok_or(Error::NoPage(page))
                .and_then(|p| step.command.undo(p));
            match done {
                Ok(()) => self.redo_stack.push(step),
                Err(e) => {
                    self.undo_stack.push(step);
                    return Err(e);
                }
            }
            if group.is_none() || self.undo_stack.last().map(|s| s.group) != Some(group) {
                break;
            }
        }
        Ok(Some(first))
    }

    pub fn redo(&mut self, pages: &mut Pages) -> Result<Option<usize>, Error> {
        let Some((first, group)) = self.redo_stack.last().map(|s| (s.page, s.group)) else {
            return Ok(None);
        };
        while let Some(mut step) = self.redo_stack.pop() {
            let page = step.page;
            let done = pages
                .get_mut(&page)
                .ok_or(Error::NoPage(page))
                .and_then(|p| step.command.execute(p));
            match done {
                Ok(()) => self.undo_stack.push(step),
                Err(e) => {
                    self.redo_stack.push(step);
                    return Err(e);
                }
            }
            if group.is_none() || self.redo_stack.last().map(|s| s.group) != Some(group) {
                break;
            }
        }
        Ok(Some(first))
    }
}
