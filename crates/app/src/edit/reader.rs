use std::cell::OnceCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::thread;
use std::time::Instant;

use engine::{PageBitmap, Worker};
use pdfedit::{
    cropped, shifts, traits, Caret, ColorRgba, Delete, EditCommand, Error, FontStatus,
    HistoryManager, Id, Insert, InstalledFonts, Layer, Link, LinkTarget, ListKind, ObjectKind,
    PageObject, PageSource, Pages, PdfFile, PdfPageModel, Previewer, RectPt, Reorder, Script, Set,
    Span, TextAlign, TextBlock, TextStyle, EDGES,
};

mod decor;
pub(super) use decor::Form;
mod find;
pub(super) use find::{Hit, Query};
mod scan;

use super::decor_draft::{self, PageLook};

use super::boxes::{grip, resized};
use super::draft::{self, EditDraft, Entry, Look};
use super::picture::decode;
use super::spell::{Checker, Flag};
use crate::state::Job;

pub(super) type Done = Box<dyn FnOnce(Job, Result<Vec<annot::Saved>, String>) + Send>;

pub(super) enum Change {
    Move(f32, f32),
    Width(f32),
    Left(f32),
    Turn(f32, f32, f32),
    Resize(u8, f32, f32, bool),
    FlipH,
    FlipV,
    Remove,
    Size(f32),
    Leading(f32),
    Tracking(f32),
    Align(TextAlign),
    Color(ColorRgba),
    Family(String),
    Bold,
    Italic,
    Scale(f32),
    Spacing(f32),
    Script(Script),
    List(ListKind),
    Underline,
    Strike,
    Order(u8),
    Crop(u8, f32, f32),
    Replace(PathBuf),
    Url(String),
    Dest(i32),
    Kind(bool),
    Frame,
}

pub(super) enum Bulk {
    Move(f32, f32),
    Remove,
    Align(usize),
}

pub(super) enum Request {
    Link {
        page: usize,
        id: Id,
        rect: RectPt,
        width: u32,
    },
    Bulk {
        page: usize,
        ids: Vec<Id>,
        kind: Bulk,
        active: Option<Id>,
        width: u32,
    },
    Insert {
        page: usize,
        id: Id,
        at: [f32; 2],
        span: f32,
        width: u32,
    },
    Discard {
        page: usize,
        id: Id,
        width: u32,
    },
    Picture {
        page: usize,
        id: Id,
        path: PathBuf,
        width: u32,
    },
    Format {
        page: usize,
        id: Id,
        change: Change,
        active: Option<Id>,
        width: u32,
    },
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
        decor: Option<Vec<PageLook>>,
        width: u32,
    },
    Scan {
        page: usize,
        lines: Vec<pdfedit::ScanLine>,
        width: u32,
    },
    DecorRead {
        kind: u8,
        page: usize,
    },
    Find {
        page: usize,
        after: Option<Hit>,
        query: Query,
    },
    Substitute {
        page: usize,
        only: Option<Hit>,
        query: Query,
        width: u32,
    },
    Decorate {
        page: usize,
        layer: Box<Layer>,
        range: String,
        active: Option<Id>,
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
    pub spelling: Vec<Flag>,
    pub model: PdfPageModel,
    pub grow: [f32; 2],
    pub margins: [f32; 4],
    pub changed: bool,
    pub stepped: bool,
    pub notice: Option<String>,
    pub ms: u128,
}

pub(super) enum Reply {
    Opened {
        model: PdfPageModel,
        scan: bool,
        dropped: Option<PathBuf>,
        fonts: Vec<String>,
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
    Decor(Box<Form>),
    Found(Option<Hit>),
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
    /// Kotak baru yang belum diisi.
    fresh: Option<(usize, Id)>,
    spell: OnceCell<Option<Checker>>,
    /// Perubahan draft di halaman scan yang belum di-OCR.
    pending: Vec<Entry>,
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
            Ok((model, dropped)) => Reply::Opened {
                scan: slot.as_ref().is_some_and(|d| d.file.scan_candidate(&model)),
                model,
                dropped,
                fonts: slot
                    .as_ref()
                    .map(|d| d.file.fonts().families().map(String::from).collect())
                    .unwrap_or_default(),
            },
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
        Request::Restore {
            page,
            texts,
            decor,
            width,
        } => Some(slot.as_mut()?.restore(page, texts, decor, width)),
        Request::Scan { page, lines, width } => Some(slot.as_mut()?.scan(page, &lines, width)),
        Request::DecorRead { kind, page } => {
            Some(Reply::Decor(Box::new(slot.as_ref()?.form(kind, page))))
        }
        Request::Find { page, after, query } => Some(slot.as_ref()?.find(page, after, &query)),
        Request::Substitute {
            page,
            only,
            query,
            width,
        } => Some(slot.as_mut()?.substitute(page, only, &query, width)),
        Request::Decorate {
            page,
            layer,
            range,
            active,
            width,
        } => Some(slot.as_mut()?.decorate(page, *layer, &range, active, width)),
        Request::Format {
            page,
            id,
            change,
            active,
            width,
        } => Some(slot.as_mut()?.format(page, id, change, active, width)),
        Request::Insert {
            page,
            id,
            at,
            span,
            width,
        } => Some(slot.as_mut()?.insert(page, id, at, span, width)),
        Request::Discard { page, id, width } => Some(slot.as_mut()?.discard(page, id, width)),
        Request::Link {
            page,
            id,
            rect,
            width,
        } => Some(slot.as_mut()?.add_link(page, id, rect, width)),
        Request::Bulk {
            page,
            ids,
            kind,
            active,
            width,
        } => Some(slot.as_mut()?.bulk(page, ids, kind, active, width)),
        Request::Picture {
            page,
            id,
            path,
            width,
        } => Some(slot.as_mut()?.picture(page, id, &path, width)),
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
                if doc.path != path && (!doc.edits().is_empty() || doc.decorated()) {
                    dropped = Some(doc.path.clone());
                }
                doc.file.reload(&path)?;
                doc.file.clear_scans();
                doc.pending.clear();
                doc.path = path;
                doc.originals.clear();
                doc.pages.clear();
                doc.history = HistoryManager::new(doc.file.decor().clone());
                doc.previewer = Previewer::default();
                doc.typed = None;
            }
            doc.renderer = renderer;
            doc
        }
        None => {
            let file = PdfFile::open(&path, InstalledFonts::system())?;
            Doc {
                history: HistoryManager::new(file.decor().clone()),
                file,
                path,
                renderer,
                originals: Pages::new(),
                pages: Pages::new(),
                previewer: Previewer::default(),
                group: 0,
                typed: None,
                fresh: None,
                spell: OnceCell::new(),
                pending: Vec::new(),
            }
        }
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

fn blank(object: &PageObject) -> bool {
    matches!(&object.kind, ObjectKind::Text(t) if t.content.trim().is_empty())
}

fn differs(original: &PdfPageModel, edited: &PdfPageModel) -> bool {
    let kept = edited
        .objects
        .iter()
        .filter(|o| original.position(o.id).is_some() || !blank(o));
    edited.frame != original.frame || !kept.eq(original.objects.iter())
}

fn set_font(style: &mut TextStyle, name: &str) {
    style.font_family = name.into();
    (style.bold, style.italic) = traits(name);
}

fn blank_object(id: Id, bounds: RectPt, style: TextStyle) -> PageObject {
    let baseline = bounds.y + bounds.h - style.font_size * 0.9;
    PageObject {
        id,
        bounds,
        rotation_deg: 0.0,
        matrix: [1.0, 0.0, 0.0, 1.0, bounds.x, baseline],
        source: Vec::new(),
        kind: ObjectKind::Text(TextBlock {
            content: String::new(),
            style: style.clone(),
            font: FontStatus::Installed,
            spans: vec![Span {
                len: 0,
                style,
                font: FontStatus::Installed,
            }],
        }),
    }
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
                let ObjectKind::Text(now) = &object.kind else {
                    continue;
                };
                let look = Look::of(object.bounds, object.rotation_deg, &now.style);
                let before = original
                    .position(object.id)
                    .and_then(|i| original.objects.get(i));
                let changed = match before {
                    Some(before) => match &before.kind {
                        ObjectKind::Text(was) => {
                            was.content != now.content
                                || was.style.font_family != now.style.font_family
                                || before.rotation_deg != object.rotation_deg
                                || look != Look::of(before.bounds, before.rotation_deg, &was.style)
                        }
                        _ => false,
                    },
                    None => !now.content.trim().is_empty(),
                };
                if changed {
                    out.push(Entry {
                        page,
                        id: object.id.0,
                        content: now.content.clone(),
                        look: Some(look),
                        font: Some(now.style.font_family.clone()),
                        added: before.is_none(),
                    });
                }
            }
        }
        out
    }

    fn remember(&self) {
        let mut texts = self.edits();
        texts.extend(self.pending.iter().cloned());
        let decor = self
            .decorated()
            .then(|| decor_draft::pack(self.history.decor()));
        if texts.is_empty() && decor.is_none() {
            draft::remove(&self.path);
            return;
        }
        let snapshot = EditDraft {
            stamp: annot::Stamp::of(&self.path),
            texts,
            decor,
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
        let changed = self.decorated()
            || self
                .pages
                .iter()
                .any(|(i, model)| self.originals.get(i).is_none_or(|o| differs(o, model)));
        let layered = self.history.decor().get(&page) != self.file.decor().get(&page);
        let mut model = edited.clone();
        let margins = match self.history.decor().get(&page).and_then(|d| d.crop) {
            Some(margins) => {
                model.frame = self.file.crop_frame(page, margins)?;
                margins
            }
            None => self.file.margins(page, original.frame)?,
        };
        let (old, new) = (original.frame.view_size(), model.frame.view_size());
        let mut drawn = Drawn {
            page,
            active,
            shot: None,
            boxes: Vec::new(),
            carets: Vec::new(),
            texts: contents(edited),
            spelling: Vec::new(),
            model,
            grow: [new.0 / old.0, new.1 / old.1],
            margins,
            changed,
            stepped: false,
            notice: None,
            ms: 0,
        };
        if active.is_some() || original != edited || layered {
            let decor = self.history.decor().get(&page);
            let preview = self
                .previewer
                .render_decorated(&self.file, original, edited, active, decor)?;
            drawn.shot = self.renderer.preview(preview.pdf, width);
            if drawn.shot.is_none() {
                return Err(Error::Pdf("pratinjau gagal dirender".into()));
            }
            drawn.boxes = preview.boxes;
            drawn.carets = preview.carets;
        }
        if let Some(id) = active {
            drawn.spelling = self.flags(page, id);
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

    fn flags(&self, page: usize, id: Id) -> Vec<Flag> {
        let Some(text) = self.content(page, id) else {
            return Vec::new();
        };
        match self.spell.get_or_init(Checker::new) {
            Some(checker) => checker.flags(&text),
            None => Vec::new(),
        }
    }

    fn type_text(&mut self, page: usize, id: Id, content: String, width: u32) -> Reply {
        let before = self.content(page, id);
        let applied = if before.as_ref() == Some(&content) {
            Ok(())
        } else {
            self.fresh = None;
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

    fn blank(&self, page: usize, id: Id, at: [f32; 2], span: f32) -> Option<PageObject> {
        let model = self.pages.get(&page)?;
        let gap = |o: &PageObject| {
            let dx = at[0] - (o.bounds.x + o.bounds.w / 2.0);
            let dy = at[1] - (o.bounds.y + o.bounds.h / 2.0);
            dx * dx + dy * dy
        };
        let near = model
            .objects
            .iter()
            .filter_map(|o| match &o.kind {
                ObjectKind::Text(t) if t.font == FontStatus::Installed && o.rotation_deg == 0.0 => {
                    Some((gap(o), &t.style))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let style = match near {
            Some((_, from)) => {
                let mut style = TextStyle::new(from.font_family.clone(), from.font_size);
                (style.color, style.bold, style.italic) = (from.color, from.bold, from.italic);
                style
            }
            None => TextStyle::new(self.file.fonts().pick("Arial", false, false)?, 12.0),
        };
        let size = style.font_size;
        let bounds = RectPt {
            x: at[0],
            y: at[1] - size * 0.6,
            w: span,
            h: size * 1.2,
        };
        Some(blank_object(id, bounds, style))
    }

    fn insert(&mut self, page: usize, id: Id, at: [f32; 2], span: f32, width: u32) -> Reply {
        self.typed = None;
        let Some(object) = self.blank(page, id, at, span) else {
            return Reply::Unwritable {
                page,
                message: "font Arial tidak terpasang".into(),
            };
        };
        let end = self.pages.get(&page).map_or(0, |m| m.objects.len());
        let step = Box::new(Insert::new(end, object));
        if let Err(e) = self.history.apply(&mut self.pages, page, step) {
            return Reply::Unwritable {
                page,
                message: e.to_string(),
            };
        }
        match self.draw(page, Some(id), width) {
            Ok(drawn) => {
                self.fresh = Some((page, id));
                Reply::Drawn(drawn)
            }
            Err(e) => {
                self.history.revert(&mut self.pages);
                Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        }
    }

    fn stray(&self, page: usize, id: Id) -> bool {
        let original = self.originals.get(&page);
        original.is_some_and(|o| o.position(id).is_none())
            && self.content(page, id).is_some_and(|c| c.trim().is_empty())
    }

    fn discard(&mut self, page: usize, id: Id, width: u32) -> Reply {
        if self.fresh.take() == Some((page, id)) {
            self.history.revert(&mut self.pages);
        } else if self.stray(page, id) {
            let step = Box::new(Delete::new(id));
            if self.history.apply(&mut self.pages, page, step).is_ok() {
                self.remember();
            }
        }
        self.typed = None;
        self.shown(page, None, width, false, None)
    }

    fn step(&mut self, page: usize, redo: bool, active: Option<Id>, width: u32) -> Reply {
        self.typed = None;
        self.fresh = None;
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

    fn style_of(&self, page: usize, id: Id) -> Option<TextStyle> {
        let model = self.pages.get(&page)?;
        match &model.objects.get(model.position(id)?)?.kind {
            ObjectKind::Text(text) => Some(text.style.clone()),
            _ => None,
        }
    }

    fn command(&self, page: usize, id: Id, change: Change) -> Result<Option<Set>, Error> {
        let model = self.pages.get(&page).ok_or(Error::NoPage(page))?;
        let at = model.position(id).ok_or(Error::Missing)?;
        let mut rect = model.objects.get(at).ok_or(Error::Missing)?.bounds;
        let old = self.style_of(page, id).ok_or(Error::NotText)?;
        let mut style = old.clone();
        let fonts = self.file.fonts();
        let without = |what: &str| Error::Locked(format!("{} tidak punya {what}", old.font_family));
        match change {
            Change::Turn(..)
            | Change::Resize(..)
            | Change::FlipH
            | Change::FlipV
            | Change::Order(_)
            | Change::Crop(..)
            | Change::Replace(_)
            | Change::Url(_)
            | Change::Dest(_)
            | Change::Kind(_)
            | Change::Frame
            | Change::Remove => return Ok(None),
            Change::Move(dx, dy) => return Ok(Some(Set::bounds(id, rect.moved(dx, dy)))),
            Change::Width(dw) => {
                rect.w = (rect.w + dw).max(8.0);
                return Ok(Some(Set::bounds(id, rect)));
            }
            Change::Left(dx) => {
                let dx = dx.min(rect.w - 8.0);
                rect.x += dx;
                rect.w -= dx;
                return Ok(Some(Set::bounds(id, rect)));
            }
            Change::Family(family) => {
                let name = fonts
                    .pick(&family, old.bold, old.italic)
                    .ok_or_else(|| without("berkas untuk keluarga itu"))?;
                set_font(&mut style, name);
            }
            Change::Bold => {
                let name = fonts
                    .variant(&old.font_family, !old.bold, old.italic)
                    .ok_or_else(|| without("versi tebal atau biasa"))?;
                set_font(&mut style, name);
            }
            Change::Italic => {
                let name = fonts
                    .variant(&old.font_family, old.bold, !old.italic)
                    .ok_or_else(|| without("versi miring atau tegak"))?;
                set_font(&mut style, name);
            }
            Change::Size(d) => style.font_size = (style.font_size + d).clamp(4.0, 144.0),
            Change::Leading(d) => style.line_spacing = (style.line_spacing + d).clamp(0.8, 3.0),
            // Lebih dari 0,15 em terbaca sebagai spasi antarhuruf.
            Change::Tracking(d) => {
                style.char_spacing = (style.char_spacing + d).clamp(0.0, style.font_size * 0.15)
            }
            Change::Align(align) => style.align = align,
            Change::Scale(d) => {
                style.horizontal_scale = (style.horizontal_scale + d).clamp(50.0, 200.0)
            }
            Change::Spacing(d) => {
                style.paragraph_spacing = (style.paragraph_spacing + d).clamp(0.0, 72.0)
            }
            Change::Script(to) => style.script = if old.script == to { Script::Normal } else { to },
            Change::List(to) => style.list = if old.list == to { ListKind::None } else { to },
            Change::Color(color) => style.color = color,
            Change::Underline => style.underline = !old.underline,
            Change::Strike => style.strikethrough = !old.strikethrough,
        }
        Ok((style != old).then(|| Set::style(id, style)))
    }

    fn format(
        &mut self,
        page: usize,
        id: Id,
        change: Change,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        self.typed = None;
        self.fresh = None;
        if let Change::Turn(deg, dx, dy) = change {
            return self.turn(page, id, (deg, dx, dy), active, width);
        }
        let picture = self
            .pages
            .get(&page)
            .and_then(|m| m.objects.get(m.position(id)?))
            .is_some_and(|o| {
                matches!(
                    o.kind,
                    ObjectKind::Image(_) | ObjectKind::Path | ObjectKind::Link(_)
                )
            });
        if picture || matches!(change, Change::Remove) {
            return self.object_change(page, id, change, active, width);
        }
        let step = match self.command(page, id, change) {
            Ok(Some(step)) => step,
            Ok(None) => return self.shown(page, active, width, false, None),
            Err(e) => {
                return Reply::Rejected {
                    page,
                    id,
                    content: self.content(page, id).unwrap_or_default(),
                    message: e.to_string(),
                }
            }
        };
        if let Err(e) = self.history.apply(&mut self.pages, page, Box::new(step)) {
            return Reply::Unwritable {
                page,
                message: e.to_string(),
            };
        }
        match self.draw(page, active, width) {
            Ok(drawn) => {
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                self.history.revert(&mut self.pages);
                Reply::Rejected {
                    page,
                    id,
                    content: self.content(page, id).unwrap_or_default(),
                    message: e.to_string(),
                }
            }
        }
    }

    fn turn(
        &mut self,
        page: usize,
        id: Id,
        (deg, dx, dy): (f32, f32, f32),
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        let found = self
            .pages
            .get(&page)
            .and_then(|m| m.objects.get(m.position(id)?))
            .map(|o| o.bounds);
        let Some(rect) = found else {
            return Reply::Unwritable {
                page,
                message: "kotak tidak ditemukan".into(),
            };
        };
        self.group += 1;
        let group = self.group;
        let steps: [Box<dyn EditCommand>; 2] = [
            Box::new(Set::rotation(id, deg)),
            Box::new(Set::bounds(id, rect.moved(dx, dy))),
        ];
        let mut done = 0;
        let mut result = Ok(());
        for step in steps {
            result = self
                .history
                .apply_grouped(&mut self.pages, page, step, group);
            if result.is_err() {
                break;
            }
            done += 1;
        }
        match result.and_then(|()| self.draw(page, active, width)) {
            Ok(drawn) => {
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                for _ in 0..done {
                    self.history.revert(&mut self.pages);
                }
                Reply::Rejected {
                    page,
                    id,
                    content: self.content(page, id).unwrap_or_default(),
                    message: e.to_string(),
                }
            }
        }
    }

    fn object_change(
        &mut self,
        page: usize,
        id: Id,
        change: Change,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        if matches!(
            change,
            Change::Url(_) | Change::Dest(_) | Change::Kind(_) | Change::Frame
        ) {
            return self.link_change(page, id, change, active, width);
        }
        if let Change::Crop(handle, dx, dy) = change {
            return self.crop(page, id, handle, [dx, dy], active, width);
        }
        if let Change::Replace(path) = &change {
            return self.replace(page, id, path, active, width);
        }
        let found = self
            .pages
            .get(&page)
            .and_then(|m| m.objects.get(m.position(id)?))
            .map(|o| {
                let flips = match &o.kind {
                    ObjectKind::Image(i) => (i.flip_h, i.flip_v),
                    _ => (false, false),
                };
                (o.bounds, o.rotation_deg, flips)
            });
        let Some((rect, deg, (flip_h, flip_v))) = found else {
            return Reply::Unwritable {
                page,
                message: "objek tidak ditemukan".into(),
            };
        };
        let step: Box<dyn EditCommand> = match change {
            Change::Move(dx, dy) => Box::new(Set::bounds(id, rect.moved(dx, dy))),
            Change::Resize(handle, dx, dy, free) => {
                let next = resized(rect, deg, handle, [dx, dy], !free);
                Box::new(Set::bounds(id, next))
            }
            Change::FlipH => Box::new(Set::flip(id, !flip_h, flip_v)),
            Change::FlipV => Box::new(Set::flip(id, flip_h, !flip_v)),
            Change::Remove => Box::new(Delete::new(id)),
            Change::Order(how) => match self.order_target(page, id, how) {
                Some(to) => Box::new(Reorder::new(id, to)),
                None => {
                    let text = "Urutan sudah di batas";
                    return self.shown(page, active, width, false, Some(text.into()));
                }
            },
            _ => {
                let text = "Perubahan ini tidak berlaku untuk gambar";
                return self.shown(page, active, width, false, Some(text.into()));
            }
        };
        if let Err(e) = self.history.apply(&mut self.pages, page, step) {
            return Reply::Unwritable {
                page,
                message: e.to_string(),
            };
        }
        match self.draw(page, active, width) {
            Ok(drawn) => {
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                self.history.revert(&mut self.pages);
                Reply::Rejected {
                    page,
                    id,
                    content: String::new(),
                    message: e.to_string(),
                }
            }
        }
    }

    fn grouped(
        &mut self,
        page: usize,
        steps: Vec<Box<dyn EditCommand>>,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        self.typed = None;
        self.group += 1;
        let group = self.group;
        let mut done = 0;
        let mut result = Ok(());
        for step in steps {
            result = self
                .history
                .apply_grouped(&mut self.pages, page, step, group);
            if result.is_err() {
                break;
            }
            done += 1;
        }
        match result.and_then(|()| self.draw(page, active, width)) {
            Ok(drawn) => {
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                for _ in 0..done {
                    self.history.revert(&mut self.pages);
                }
                Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        }
    }

    fn bulk(
        &mut self,
        page: usize,
        ids: Vec<Id>,
        kind: Bulk,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        self.fresh = None;
        match self.bulk_steps(page, &ids, kind) {
            Ok(steps) => self.grouped(page, steps, active, width),
            Err(e) => Reply::Unwritable {
                page,
                message: e.to_string(),
            },
        }
    }

    fn bulk_steps(
        &self,
        page: usize,
        ids: &[Id],
        kind: Bulk,
    ) -> Result<Vec<Box<dyn EditCommand>>, Error> {
        let model = self.pages.get(&page).ok_or(Error::NoPage(page))?;
        let mut rects = Vec::new();
        for id in ids {
            let at = model.position(*id).ok_or(Error::Missing)?;
            rects.push(model.objects.get(at).ok_or(Error::Missing)?.bounds);
        }
        let mut steps: Vec<Box<dyn EditCommand>> = Vec::new();
        match kind {
            Bulk::Remove => {
                for id in ids {
                    steps.push(Box::new(Delete::new(*id)));
                }
            }
            Bulk::Move(dx, dy) => {
                for (id, r) in ids.iter().zip(&rects) {
                    steps.push(Box::new(Set::bounds(*id, r.moved(dx, dy))));
                }
            }
            Bulk::Align(at) => {
                let edge = *EDGES.get(at).ok_or(Error::Missing)?;
                let moves = shifts(&rects, edge);
                for ((id, r), [dx, dy]) in ids.iter().zip(&rects).zip(moves) {
                    steps.push(Box::new(Set::bounds(*id, r.moved(dx, dy))));
                }
            }
        }
        Ok(steps)
    }

    fn order_target(&self, page: usize, id: Id, how: u8) -> Option<usize> {
        let model = self.pages.get(&page)?;
        let at = model.position(id)?;
        let last = model.objects.len().checked_sub(1)?;
        let is_image = |o: &PageObject| matches!(o.kind, ObjectKind::Image(_));
        match how {
            0 => (at > 0).then_some(0),
            3 => (at < last).then_some(last),
            1 => model.objects.get(..at)?.iter().rposition(is_image),
            _ => model
                .objects
                .get(at + 1..)?
                .iter()
                .position(is_image)
                .map(|i| at + 1 + i),
        }
    }

    fn crop(
        &mut self,
        page: usize,
        id: Id,
        handle: u8,
        delta: [f32; 2],
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        let found = self
            .pages
            .get(&page)
            .and_then(|m| m.objects.get(m.position(id)?))
            .and_then(|o| match &o.kind {
                ObjectKind::Image(i) => {
                    Some((o.bounds, o.rotation_deg, i.crop, (i.flip_h, i.flip_v)))
                }
                _ => None,
            });
        let cut = found.and_then(|(rect, deg, crop, flips)| {
            cropped(rect, crop, deg, flips, grip(handle)?, delta)
        });
        let Some((window, crop)) = cut else {
            let text = "Crop tidak berlaku atau terlalu kecil";
            return self.shown(page, active, width, false, Some(text.into()));
        };
        let steps: Vec<Box<dyn EditCommand>> = vec![
            Box::new(Set::crop(id, Some(crop))),
            Box::new(Set::bounds(id, window)),
        ];
        self.grouped(page, steps, active, width)
    }

    fn replace(
        &mut self,
        page: usize,
        id: Id,
        path: &Path,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        let made = match self.pages.get(&page) {
            Some(model) => decode(path, model, id),
            None => Err(Error::NoPage(page)),
        };
        let data = match made.map(|o| o.kind) {
            Ok(ObjectKind::Image(image)) => image.fresh,
            Ok(_) => None,
            Err(e) => {
                return Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        };
        let Some(data) = data else {
            return Reply::Unwritable {
                page,
                message: "gambar tidak terbaca".into(),
            };
        };
        let steps: Vec<Box<dyn EditCommand>> = vec![Box::new(Set::replace(id, data))];
        self.grouped(page, steps, active, width)
    }

    fn add_link(&mut self, page: usize, id: Id, rect: RectPt, width: u32) -> Reply {
        self.typed = None;
        self.fresh = None;
        let link = Link {
            target: LinkTarget::Uri(String::new()),
            visible_border: false,
            origin: None,
        };
        let object = PageObject {
            id,
            bounds: rect,
            rotation_deg: 0.0,
            matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            source: Vec::new(),
            kind: ObjectKind::Link(link),
        };
        let end = self.pages.get(&page).map_or(0, |m| m.objects.len());
        let step = Box::new(Insert::new(end, object));
        if let Err(e) = self.history.apply(&mut self.pages, page, step) {
            return Reply::Unwritable {
                page,
                message: e.to_string(),
            };
        }
        match self.draw(page, None, width) {
            Ok(drawn) => {
                self.remember();
                Reply::Drawn(drawn)
            }
            Err(e) => {
                self.history.revert(&mut self.pages);
                Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        }
    }

    fn link_change(
        &mut self,
        page: usize,
        id: Id,
        change: Change,
        active: Option<Id>,
        width: u32,
    ) -> Reply {
        let found = self
            .pages
            .get(&page)
            .and_then(|m| m.objects.get(m.position(id)?))
            .and_then(|o| match &o.kind {
                ObjectKind::Link(l) => Some((l.target.clone(), l.visible_border)),
                _ => None,
            });
        let Some((target, framed)) = found else {
            return Reply::Unwritable {
                page,
                message: "link tidak ditemukan".into(),
            };
        };
        let last = self.file.page_count().max(1) - 1;
        let next = match change {
            Change::Url(text) => (LinkTarget::Uri(text.trim().to_string()), framed),
            Change::Dest(d) => {
                let now = match &target {
                    LinkTarget::Page(p) => *p,
                    LinkTarget::Uri(_) => page,
                };
                let to = (now as i64 + i64::from(d)).clamp(0, last as i64) as usize;
                (LinkTarget::Page(to), framed)
            }
            Change::Kind(to_page) => match (&target, to_page) {
                (LinkTarget::Uri(_), true) => (LinkTarget::Page(page), framed),
                (LinkTarget::Page(_), false) => (LinkTarget::Uri(String::new()), framed),
                _ => return self.shown(page, active, width, false, None),
            },
            Change::Frame => (target.clone(), !framed),
            _ => return self.shown(page, active, width, false, None),
        };
        if next == (target, framed) {
            return self.shown(page, active, width, false, None);
        }
        let steps: Vec<Box<dyn EditCommand>> = vec![Box::new(Set::target(id, next.0, next.1))];
        self.grouped(page, steps, active, width)
    }

    fn picture(&mut self, page: usize, id: Id, path: &Path, width: u32) -> Reply {
        self.typed = None;
        self.fresh = None;
        let made = match self.pages.get(&page) {
            Some(model) => decode(path, model, id),
            None => Err(Error::NoPage(page)),
        };
        let object = match made {
            Ok(object) => object,
            Err(e) => {
                return Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        };
        let end = self.pages.get(&page).map_or(0, |m| m.objects.len());
        let step = Box::new(Insert::new(end, object));
        if let Err(e) = self.history.apply(&mut self.pages, page, step) {
            return Reply::Unwritable {
                page,
                message: e.to_string(),
            };
        }
        match self.draw(page, None, width) {
            Ok(drawn) => Reply::Drawn(drawn),
            Err(e) => {
                self.history.revert(&mut self.pages);
                Reply::Unwritable {
                    page,
                    message: e.to_string(),
                }
            }
        }
    }

    fn replay(&mut self, entry: Entry) -> Result<(), Error> {
        self.group += 1;
        self.typed = None;
        let (group, page, id) = (self.group, entry.page, Id(entry.id));
        if entry.added {
            let look = entry.look.ok_or(Error::Missing)?;
            let name = entry.font.as_deref().ok_or(Error::Missing)?;
            let mut style = TextStyle::new(name, 12.0);
            set_font(&mut style, name);
            let end = self.pages.get(&page).map_or(0, |m| m.objects.len());
            let step = Box::new(Insert::new(end, blank_object(id, look.rect(), style)));
            self.history
                .apply_grouped(&mut self.pages, page, step, group)?;
        }
        let step = Box::new(Set::text(id, entry.content));
        self.history
            .apply_grouped(&mut self.pages, page, step, group)?;
        let Some(look) = entry.look else {
            return Ok(());
        };
        let base = self.style_of(page, id).ok_or(Error::Missing)?;
        let mut style = look.style(&base);
        if let Some(name) = &entry.font {
            set_font(&mut style, name);
        }
        let step = Box::new(Set::style(id, style));
        self.history
            .apply_grouped(&mut self.pages, page, step, group)?;
        let step = Box::new(Set::rotation(id, look.turn()));
        self.history
            .apply_grouped(&mut self.pages, page, step, group)?;
        let step = Box::new(Set::bounds(id, look.rect()));
        self.history
            .apply_grouped(&mut self.pages, page, step, group)
    }

    fn restore(
        &mut self,
        page: usize,
        texts: Vec<Entry>,
        decor: Option<Vec<PageLook>>,
        width: u32,
    ) -> Reply {
        if let Some(looks) = decor {
            self.history.set_decor(page, decor_draft::unpack(looks));
        }
        let total = texts.len();
        let mut failed = 0;
        for entry in texts {
            let scanned = !entry.added && pdfedit::is_scan_id(Id(entry.id));
            if scanned && !self.file.has_scan(entry.page) {
                self.pending.push(entry);
                continue;
            }
            let done = self.load(entry.page).and_then(|()| self.replay(entry));
            if done.is_err() {
                failed += 1;
            }
        }
        self.remember();
        let notice = if total == 0 {
            "Perubahan halaman dipulihkan".to_string()
        } else if failed == 0 {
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
            .write_decorated(&self.pages, self.history.decor(), tmp)
            .map_err(|e| e.to_string())?;
        fs::rename(tmp, &job.dest).map_err(|e| e.to_string())?;
        self.file.reload(&job.dest).map_err(|e| e.to_string())?;
        self.file.clear_scans();
        self.pending.clear();
        self.path = job.dest.clone();
        self.originals.clear();
        self.pages.clear();
        self.history = HistoryManager::new(self.file.decor().clone());
        self.previewer = Previewer::default();
        self.typed = None;
        Ok(saved)
    }
}
