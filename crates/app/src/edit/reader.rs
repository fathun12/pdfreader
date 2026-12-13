use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::thread;
use std::time::Instant;

use engine::{PageBitmap, Worker};
use pdfedit::{
    Caret, Error, HistoryManager, Id, InstalledFonts, ObjectKind, PageSink, PageSource, Pages,
    PdfFile, PdfPageModel, Previewer, RectPt, Set,
};

use super::draft::{self, EditDraft, Entry};
use crate::state::Job;

pub(super) type Done = Box<dyn FnOnce(Job, Result<Vec<annot::Saved>, String>) + Send>;

pub(super) enum Request {
    Open {
        path: PathBuf,
        page: usize,
        reload: bool,
        renderer: Worker,
    },
    Draw {
        page: usize,
        active: Option<Id>,
        width: u32,
    },
    Type {
        page: usize,
        id: Id,
        content: String,
        width: u32,
    },
    Step {
        page: usize,
        redo: bool,
        active: Option<Id>,
        width: u32,
    },
    Restore {
        page: usize,
        texts: Vec<Entry>,
        width: u32,
    },
    Save {
        job: Job,
        done: Done,
    },
    Forget(PathBuf),
}

impl Request {
    /// Permintaan lama yang boleh dilewati karena yang ini sudah mencakupnya.
    fn replaces(&self, old: &Self) -> bool {
        match (old, self) {
            (Self::Type { page: a, id: x, .. }, Self::Type { page: b, id: y, .. }) => {
                a == b && x == y
            }
            (
                Self::Draw { page: a, .. },
                Self::Draw { page: b, .. } | Self::Type { page: b, .. },
            ) => a == b,
            _ => false,
        }
    }
}

pub(super) struct Drawn {
    pub page: usize,
    pub active: Option<Id>,
    pub shot: Option<PageBitmap>,
    pub boxes: Vec<(Id, RectPt)>,
    pub carets: Vec<Caret>,
    pub texts: Vec<(Id, String)>,
    pub changed: bool,
    pub stepped: bool,
    pub notice: Option<String>,
    pub ms: u128,
}

pub(super) enum Reply {
    Opened {
        model: PdfPageModel,
        dropped: Option<PathBuf>,
    },
    Drawn(Drawn),
    Elsewhere(usize),
    Rejected {
        page: usize,
        id: Id,
        content: String,
        message: String,
    },
    Unwritable {
        page: usize,
        message: String,
    },
    Broken(String),
}

struct Doc {
    path: PathBuf,
    file: PdfFile,
    renderer: Worker,
    originals: Pages,
    pages: Pages,
    history: HistoryManager,
    previewer: Previewer,
    group: u32,
    typed: Option<(usize, Id)>,
}

/// Satu thread edit: pindai font sekali, render lewat thread pdfium.
pub(super) fn spawn(done: impl Fn(Reply) + Send + 'static) -> Sender<Request> {
    let (sender, receiver) = channel::<Request>();
    thread::spawn(move || {
        let mut doc: Option<Doc> = None;
        while let Ok(first) = receiver.recv() {
            let mut batch = vec![first];
            batch.extend(receiver.try_iter());
            let mut batch = batch.into_iter().peekable();
            while let Some(request) = batch.next() {
                if batch.peek().is_some_and(|next| next.replaces(&request)) {
                    continue;
                }
                if let Some(reply) = handle(&mut doc, request) {
                    done(reply);
                }
            }
        }
    });
    sender
}

fn handle(slot: &mut Option<Doc>, request: Request) -> Option<Reply> {
    match request {
        Request::Open {
            path,
            page,
            reload,
            renderer,
        } => Some(match open(slot, path, page, reload, renderer) {
            Ok((model, dropped)) => Reply::Opened { model, dropped },
            Err(e) => Reply::Broken(e.to_string()),
        }),
        Request::Draw {
            page,
            active,
            width,
        } => Some(match slot.as_mut()?.draw(page, active, width) {
            Ok(drawn) => Reply::Drawn(drawn),
            Err(e) => Reply::Unwritable {
                page,
                message: e.to_string(),
            },
        }),
        Request::Type {
            page,
            id,
            content,
            width,
        } => Some(slot.as_mut()?.type_text(page, id, content, width)),
        Request::Step {
            page,
            redo,
            active,
            width,
        } => Some(slot.as_mut()?.step(page, redo, active, width)),
        Request::Restore { page, texts, width } => Some(slot.as_mut()?.restore(page, texts, width)),
        Request::Save { job, done } => {
            let result = save(slot, &job);
            done(job, result);
            None
        }
        Request::Forget(path) => {
            if slot.as_ref().is_some_and(|d| d.path == path) {
                *slot = None;
            }
            None
        }
    }
}

fn open(
    slot: &mut Option<Doc>,
    path: PathBuf,
    page: usize,
    reload: bool,
    renderer: Worker,
) -> Result<(PdfPageModel, Option<PathBuf>), Error> {
    let mut dropped = None;
    let doc = match slot.take() {
        Some(mut doc) => {
            if reload || doc.path != path {
                if doc.path != path && !doc.edits().is_empty() {
                    dropped = Some(doc.path.clone());
                }
                doc.file.reload(&path)?;
                doc.path = path;
                doc.originals.clear();
                doc.pages.clear();
                doc.history = HistoryManager::default();
                doc.previewer = Previewer::default();
                doc.typed = None;
            }
            doc.renderer = renderer;
            doc
        }
        None => Doc {
            file: PdfFile::open(&path, InstalledFonts::system())?,
            path,
            renderer,
            originals: Pages::new(),
            pages: Pages::new(),
            history: HistoryManager::default(),
            previewer: Previewer::default(),
            group: 0,
            typed: None,
        },
    };
    let doc = slot.insert(doc);
    if let Some(model) = doc.pages.get(&page) {
        return Ok((model.clone(), dropped));
    }
    let model = doc.file.page(page)?;
    doc.originals.insert(page, model.clone());
    doc.pages.insert(page, model.clone());
    Ok((model, dropped))
}

fn contents(model: &PdfPageModel) -> Vec<(Id, String)> {
    model
        .objects
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Text(t) => Some((o.id, t.content.clone())),
            _ => None,
        })
        .collect()
}

/// Menulis seluruh perubahan (anotasi dulu, lalu teks) ke file tujuan.
fn save(slot: &mut Option<Doc>, job: &Job) -> Result<Vec<annot::Saved>, String> {
    let Some(doc) = slot.as_mut().filter(|d| d.path == job.src) else {
        return Err("dokumen edit tidak terbuka".into());
    };
    let ann = job.src.with_extension("ann.tmp");
    let tmp = job.dest.with_extension("tmp");
    let cached = ocr::cached_key(&job.src);
    let result = doc.write_all(job, &ann, &tmp);
    let _ = fs::remove_file(&ann);
    let _ = fs::remove_file(&tmp);
    let saved = result?;
    if let Some(old) = &cached {
        if let Err(e) = ocr::carry(old, &job.dest) {
            eprintln!("cache OCR: {e}");
        }
    }
    Ok(saved)
}

impl Doc {
    fn content(&self, page: usize, id: Id) -> Option<String> {
        let model = self.pages.get(&page)?;
        let object = model.objects.get(model.position(id)?)?;
        match &object.kind {
            ObjectKind::Text(text) => Some(text.content.clone()),
            _ => None,
        }
    }

    /// Kotak yang isinya berbeda dari isi file, di semua halaman.
    fn edits(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        for (&page, model) in &self.pages {
            let Some(original) = self.originals.get(&page) else {
                continue;
            };
            for object in &model.objects {
                let Some(before) = original
                    .position(object.id)
                    .and_then(|i| original.objects.get(i))
                else {
                    continue;
                };
                match (&before.kind, &object.kind) {
                    (ObjectKind::Text(was), ObjectKind::Text(now))
                        if was.content != now.content =>
                    {
                        out.push(Entry {
                            page,
                            id: object.id.0,
                            content: now.content.clone(),
                        });
                    }
                    _ => {}
                }
            }
        }
        out
    }

    fn remember(&self) {
        let texts = self.edits();
        if texts.is_empty() {
            draft::remove(&self.path);
            return;
        }
        let snapshot = EditDraft {
            stamp: annot::Stamp::of(&self.path),
            texts,
        };
        if let Err(e) = draft::write(&self.path, &snapshot) {
            eprintln!("draft edit: {e}");
        }
    }

    fn load(&mut self, page: usize) -> Result<(), Error> {
        if !self.pages.contains_key(&page) {
            let model = self.file.page(page)?;
            self.originals.insert(page, model.clone());
            self.pages.insert(page, model);
        }
        Ok(())
    }

    fn group_for(&mut self, page: usize, id: Id) -> u32 {
        if self.typed != Some((page, id)) {
            self.group += 1;
        }
        self.typed = Some((page, id));
        self.group
    }

    fn draw(&mut self, page: usize, active: Option<Id>, width: u32) -> Result<Drawn, Error> {
        let start = Instant::now();
        if active.is_none()
            || self
                .typed
                .is_some_and(|(p, i)| p != page || active != Some(i))
        {
            self.typed = None;
        }
        let (Some(original), Some(edited)) = (self.originals.get(&page), self.pages.get(&page))
        else {
            return Err(Error::NoPage(page));
        };
        let changed = self
            .pages
            .iter()
            .any(|(i, model)| self.originals.get(i) != Some(model));
        let mut drawn = Drawn {
            page,
            active,
            shot: None,
            boxes: Vec::new(),
            carets: Vec::new(),
            texts: contents(edited),
            changed,
            stepped: false,
            notice: None,
            ms: 0,
        };
        if active.is_some() || original != edited {
            let preview = self
                .previewer
                .render(&self.file, original, edited, active)?;
            drawn.shot = self.renderer.preview(preview.pdf, width);
            if drawn.shot.is_none() {
                return Err(Error::Pdf("pratinjau gagal dirender".into()));
            }
            drawn.boxes = preview.boxes;
            drawn.carets = preview.carets;
        }
        drawn.ms = start.elapsed().as_millis();
        Ok(drawn)
    }

    fn shown(
        &mut self,
        page: usize,
        active: Option<Id>,
        width: u32,
        stepped: bool,
        notice: Option<String>,
    ) -> Reply {
        match self.draw(page, active, width) {
            Ok(mut drawn) => {
                drawn.stepped = stepped;
                drawn.notice = notice;
                Reply::Drawn(drawn)
            }
            Err(e) => Reply::Unwritable {
                page,
                message: e.to_string(),
            },
        }
    }

    fn type_text(&mut self, page: usize, id: Id, content: String, width: u32) -> Reply {
        let before = self.content(page, id);
        let applied = if before.as_ref() == Some(&content) {
            Ok(())
        } else {
            let group = self.group_for(page, id);
            let step = Box::new(Set::text(id, content));
            self.history
                .apply_grouped(&mut self.pages, page, step, group)
        };
        match applied.and_then(|()| self.draw(page, Some(id), width)) {
            Ok(drawn) => {
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                if self.content(page, id) != before {
                    self.history.revert(&mut self.pages);
                }
                Reply::Rejected {
                    page,
                    id,
                    content: before.unwrap_or_default(),
                    message: e.to_string(),
                }
            }
        }
    }

    fn step(&mut self, page: usize, redo: bool, active: Option<Id>, width: u32) -> Reply {
        self.typed = None;
        let moved = if redo {
            self.history.redo(&mut self.pages)
        } else {
            self.history.undo(&mut self.pages)
        };
        match moved {
            Err(e) => Reply::Unwritable {
                page,
                message: e.to_string(),
            },
            Ok(None) => {
                let text = if redo {
                    "Tidak ada langkah untuk diulang"
                } else {
                    "Tidak ada langkah untuk diurungkan"
                };
                self.shown(page, active, width, false, Some(text.into()))
            }
            Ok(Some(at)) if at != page => {
                self.remember();
                Reply::Elsewhere(at)
            }
            Ok(Some(_)) => {
                self.remember();
                self.shown(page, active, width, true, None)
            }
        }
    }

    fn restore(&mut self, page: usize, texts: Vec<Entry>, width: u32) -> Reply {
        let total = texts.len();
        let mut failed = 0;
        for entry in texts {
            let done = self.load(entry.page).and_then(|()| {
                let step = Box::new(Set::text(Id(entry.id), entry.content));
                self.history.apply(&mut self.pages, entry.page, step)
            });
            if done.is_err() {
                failed += 1;
            }
        }
        self.remember();
        let notice = if failed == 0 {
            format!("{total} perubahan teks dipulihkan")
        } else {
            format!(
                "{} dari {total} perubahan teks dipulihkan, {failed} gagal",
                total - failed
            )
        };
        self.shown(page, None, width, false, Some(notice))
    }

    fn write_all(
        &mut self,
        job: &Job,
        ann: &Path,
        tmp: &Path,
    ) -> Result<Vec<annot::Saved>, String> {
        let saved = annot::save(&job.src, ann, &job.plan).map_err(|e| e.to_string())?;
        self.file.reload(ann).map_err(|e| e.to_string())?;
        self.file
            .write(&self.pages, tmp)
            .map_err(|e| e.to_string())?;
        fs::rename(tmp, &job.dest).map_err(|e| e.to_string())?;
        self.file.reload(&job.dest).map_err(|e| e.to_string())?;
        self.path = job.dest.clone();
        self.originals.clear();
        self.pages.clear();
        self.history = HistoryManager::default();
        self.previewer = Previewer::default();
        self.typed = None;
        Ok(saved)
    }
}
