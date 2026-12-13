use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::thread;
use std::time::Instant;

use engine::{PageBitmap, Worker};
use pdfedit::{
    Caret, Error, HistoryManager, Id, InstalledFonts, ObjectKind, PageSource, Pages, PdfFile,
    PdfPageModel, Previewer, RectPt, Set,
};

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
    pub changed: bool,
    pub ms: u128,
}

pub(super) enum Reply {
    Opened(PdfPageModel),
    Drawn(Drawn),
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
            Ok(model) => Reply::Opened(model),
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
    }
}

fn open(
    slot: &mut Option<Doc>,
    path: PathBuf,
    page: usize,
    reload: bool,
    renderer: Worker,
) -> Result<PdfPageModel, Error> {
    let doc = match slot.take() {
        Some(mut doc) => {
            if reload || doc.path != path {
                doc.file.reload(&path)?;
                doc.path = path;
                doc.originals.clear();
                doc.pages.clear();
                doc.history = HistoryManager::default();
                doc.previewer = Previewer::default();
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
        },
    };
    let doc = slot.insert(doc);
    if let Some(model) = doc.pages.get(&page) {
        return Ok(model.clone());
    }
    let model = doc.file.page(page)?;
    doc.originals.insert(page, model.clone());
    doc.pages.insert(page, model.clone());
    Ok(model)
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

    fn draw(&mut self, page: usize, active: Option<Id>, width: u32) -> Result<Drawn, Error> {
        let start = Instant::now();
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
            changed,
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

    fn type_text(&mut self, page: usize, id: Id, content: String, width: u32) -> Reply {
        let before = self.content(page, id);
        let applied = if before.as_ref() == Some(&content) {
            Ok(())
        } else {
            let step = Box::new(Set::text(id, content));
            self.history.apply(&mut self.pages, page, step)
        };
        match applied.and_then(|()| self.draw(page, Some(id), width)) {
            Ok(drawn) => Reply::Drawn(drawn),
            Err(e) => {
                if self.content(page, id) != before {
                    let _ = self.history.undo(&mut self.pages);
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
}
