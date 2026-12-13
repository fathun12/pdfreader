use std::collections::BTreeMap;

use crate::command::EditCommand;
use crate::decor::DecorMap;
use crate::error::Error;
use crate::model::PdfPageModel;

/// Halaman yang sudah dibaca, dengan kunci nomor halaman.
pub type Pages = BTreeMap<usize, PdfPageModel>;

enum Action {
    Object(Box<dyn EditCommand>),
    Decor(DecorMap),
}

struct Step {
    page: usize,
    group: Option<u32>,
    action: Action,
}

impl Step {
    fn run(&mut self, pages: &mut Pages, decor: &mut DecorMap, back: bool) -> Result<(), Error> {
        match &mut self.action {
            Action::Object(command) => {
                let page = pages.get_mut(&self.page).ok_or(Error::NoPage(self.page))?;
                if back {
                    command.undo(page)
                } else {
                    command.execute(page)
                }
            }
            Action::Decor(other) => {
                std::mem::swap(other, decor);
                Ok(())
            }
        }
    }
}

fn travel(
    from: &mut Vec<Step>,
    to: &mut Vec<Step>,
    pages: &mut Pages,
    decor: &mut DecorMap,
    back: bool,
) -> Result<Option<usize>, Error> {
    let Some((first, group)) = from.last().map(|s| (s.page, s.group)) else {
        return Ok(None);
    };
    while let Some(mut step) = from.pop() {
        match step.run(pages, decor, back) {
            Ok(()) => to.push(step),
            Err(e) => {
                from.push(step);
                return Err(e);
            }
        }
        if group.is_none() || from.last().map(|s| s.group) != Some(group) {
            break;
        }
    }
    Ok(Some(first))
}

#[derive(Default)]
pub struct HistoryManager {
    undo_stack: Vec<Step>,
    redo_stack: Vec<Step>,
    decor: DecorMap,
}

impl HistoryManager {
    pub fn new(decor: DecorMap) -> Self {
        Self {
            decor,
            ..Self::default()
        }
    }

    pub fn decor(&self) -> &DecorMap {
        &self.decor
    }

    pub fn set_decor(&mut self, page: usize, next: DecorMap) {
        let old = std::mem::replace(&mut self.decor, next);
        self.undo_stack.push(Step {
            page,
            group: None,
            action: Action::Decor(old),
        });
        self.redo_stack.clear();
    }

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
            action: Action::Object(command),
        });
        self.redo_stack.clear();
        Ok(())
    }

    /// Membatalkan satu langkah terakhir dan membuangnya (tidak masuk redo).
    pub fn revert(&mut self, pages: &mut Pages) {
        if let Some(mut step) = self.undo_stack.pop() {
            let _ = step.run(pages, &mut self.decor, true);
        }
    }

    /// Mengembalikan halaman yang berubah, atau `None` bila tidak ada langkah.
    pub fn undo(&mut self, pages: &mut Pages) -> Result<Option<usize>, Error> {
        travel(
            &mut self.undo_stack,
            &mut self.redo_stack,
            pages,
            &mut self.decor,
            true,
        )
    }

    pub fn redo(&mut self, pages: &mut Pages) -> Result<Option<usize>, Error> {
        travel(
            &mut self.redo_stack,
            &mut self.undo_stack,
            pages,
            &mut self.decor,
            false,
        )
    }
}
