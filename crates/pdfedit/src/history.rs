use std::collections::BTreeMap;

use crate::command::EditCommand;
use crate::error::Error;
use crate::model::PdfPageModel;

/// Halaman yang sudah dibaca, dengan kunci nomor halaman.
pub type Pages = BTreeMap<usize, PdfPageModel>;

struct Step {
    page: usize,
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
        mut command: Box<dyn EditCommand>,
    ) -> Result<(), Error> {
        command.execute(pages.get_mut(&page).ok_or(Error::NoPage(page))?)?;
        self.undo_stack.push(Step { page, command });
        self.redo_stack.clear();
        Ok(())
    }

    /// Mengembalikan halaman yang berubah, atau `None` bila tidak ada langkah.
    pub fn undo(&mut self, pages: &mut Pages) -> Result<Option<usize>, Error> {
        let Some(mut step) = self.undo_stack.pop() else {
            return Ok(None);
        };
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
        Ok(Some(page))
    }

    pub fn redo(&mut self, pages: &mut Pages) -> Result<Option<usize>, Error> {
        let Some(mut step) = self.redo_stack.pop() else {
            return Ok(None);
        };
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
        Ok(Some(page))
    }
}
