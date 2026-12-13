use pdfedit::{
    occurrences, replaced, Error, FontStatus, Id, ObjectKind, PageSource, PdfPageModel, Set,
};

use super::{Doc, Reply};

pub(in crate::edit) type Hit = (usize, Id, usize);

pub(in crate::edit) struct Query {
    pub text: String,
    pub with: String,
    pub case: bool,
}

fn hits(model: &PdfPageModel, query: &Query) -> Vec<(Id, usize)> {
    model
        .objects
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Text(t) => Some((o.id, t)),
            _ => None,
        })
        .flat_map(|(id, t)| {
            occurrences(&t.content, &query.text, query.case)
                .into_iter()
                .map(move |at| (id, at))
        })
        .collect()
}

impl Doc {
    fn peek(&self, page: usize, query: &Query) -> Result<Vec<(Id, usize)>, Error> {
        match self.pages.get(&page) {
            Some(model) => Ok(hits(model, query)),
            None => Ok(hits(&self.file.page(page)?, query)),
        }
    }

    pub(super) fn find(&self, page: usize, after: Option<Hit>, query: &Query) -> Reply {
        let total = self.file.page_count().max(1);
        let after = after.filter(|h| h.0 == page);
        for step in 0..=total {
            let at = (page + step) % total;
            let found = match self.peek(at, query) {
                Ok(found) => found,
                Err(e) => {
                    return Reply::Unwritable {
                        page,
                        message: e.to_string(),
                    }
                }
            };
            let skip = match after {
                Some((_, id, start)) if step == 0 => found
                    .iter()
                    .position(|h| *h == (id, start))
                    .map_or(0, |p| p + 1),
                _ => 0,
            };
            if let Some(&(id, start)) = found.get(skip) {
                return Reply::Found(Some((at, id, start)));
            }
        }
        Reply::Found(None)
    }

    pub(super) fn substitute(
        &mut self,
        page: usize,
        only: Option<Hit>,
        query: &Query,
        width: u32,
    ) -> Reply {
        self.typed = None;
        self.fresh = None;
        self.group += 1;
        let group = self.group;
        let targets: Vec<usize> = match only {
            Some(hit) => vec![hit.0],
            None => (0..self.file.page_count()).collect(),
        };
        let (mut done, mut skipped, mut reason) = (0, 0, None);
        for at in targets {
            match self.peek(at, query) {
                Ok(found) if found.is_empty() => continue,
                Ok(_) => {}
                Err(e) => {
                    reason = Some(e.to_string());
                    continue;
                }
            }
            if let Err(e) = self.load(at) {
                reason = Some(e.to_string());
                continue;
            }
            let Some(model) = self.pages.get(&at) else {
                continue;
            };
            let mut found = hits(model, query);
            if let Some((_, id, start)) = only {
                found.retain(|h| *h == (id, start));
            }
            let mut ids: Vec<Id> = found.iter().map(|h| h.0).collect();
            ids.dedup();
            for id in ids {
                let starts: Vec<usize> = found.iter().filter(|h| h.0 == id).map(|h| h.1).collect();
                match self.swap_box(at, id, &starts, query, group) {
                    Ok(()) => done += starts.len(),
                    Err(e) => {
                        skipped += starts.len();
                        reason = Some(e.to_string());
                    }
                }
            }
        }
        let text = if done == 0 && skipped == 0 {
            reason.unwrap_or_else(|| "Tidak ditemukan".into())
        } else if skipped == 0 {
            format!("{done} diganti")
        } else {
            let why = reason.unwrap_or_default();
            format!("{done} diganti, {skipped} dilewati: {why}")
        };
        self.remember();
        self.shown(page, None, width, false, Some(text))
    }

    fn swap_box(
        &mut self,
        page: usize,
        id: Id,
        starts: &[usize],
        query: &Query,
        group: u32,
    ) -> Result<(), Error> {
        let object = self
            .pages
            .get(&page)
            .and_then(|m| m.objects.get(m.position(id)?));
        let Some(ObjectKind::Text(text)) = object.map(|o| &o.kind) else {
            return Err(Error::NotText);
        };
        if text.font != FontStatus::Installed {
            return Err(Error::Locked("font teks tidak terpasang".into()));
        }
        let mut content = text.content.clone();
        let len = query.text.chars().count();
        let mut steps = 0;
        let mut result = Ok(());
        for &start in starts.iter().rev() {
            content = replaced(&content, start, len, &query.with);
            let step = Box::new(Set::text(id, content.clone()));
            result = self
                .history
                .apply_grouped(&mut self.pages, page, step, group);
            if result.is_err() {
                break;
            }
            steps += 1;
        }
        let result = result.and_then(|()| self.verify(page));
        if result.is_err() {
            for _ in 0..steps {
                self.history.revert(&mut self.pages);
            }
        }
        result
    }

    fn verify(&mut self, page: usize) -> Result<(), Error> {
        let (Some(original), Some(edited)) = (self.originals.get(&page), self.pages.get(&page))
        else {
            return Err(Error::NoPage(page));
        };
        self.previewer
            .render(&self.file, original, edited, None)
            .map(|_| ())
    }
}
