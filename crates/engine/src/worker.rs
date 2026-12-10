use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use crate::document::{Document, Engine, PageSize};
use crate::error::Error;
use crate::page_cache::PageCache;
use crate::render::PageBitmap;

const CACHE_BYTES: usize = 128 * 1024 * 1024;

enum Command {
    Open(PathBuf),
    Render(Vec<(i32, u32)>),
}

pub enum Event {
    Opened {
        path: PathBuf,
        sizes: Vec<PageSize>,
    },
    Rendered {
        page: i32,
        width: u32,
        bitmap: Arc<PageBitmap>,
    },
    PageFailed {
        page: i32,
        message: String,
    },
    OpenFailed(String),
}

pub struct Worker {
    tx: Sender<Command>,
}

impl Worker {
    pub fn spawn(on_event: impl Fn(Event) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        thread::spawn(move || run(&rx, &on_event));
        Self { tx }
    }

    pub fn open(&self, path: PathBuf) {
        let _ = self.tx.send(Command::Open(path));
    }

    /// Daftar (halaman dari 0, lebar px), urut dari yang paling penting.
    pub fn render(&self, pages: Vec<(i32, u32)>) {
        let _ = self.tx.send(Command::Render(pages));
    }
}

fn run(rx: &Receiver<Command>, emit: &dyn Fn(Event)) {
    let engine = Engine::load();
    let mut doc: Option<Document> = None;
    let mut cache = PageCache::new(CACHE_BYTES);
    let mut next = rx.recv().ok();
    while let Some(command) = next {
        next = match command {
            Command::Open(path) => {
                cache.clear();
                doc = open(&engine, &path, emit);
                None
            }
            Command::Render(pages) => render(doc.as_ref(), &mut cache, &pages, rx, emit),
        };
        if next.is_none() {
            next = rx.recv().ok();
        }
    }
}

fn open(engine: &Result<Engine, Error>, path: &Path, emit: &dyn Fn(Event)) -> Option<Document> {
    let opened = engine
        .as_ref()
        .map_err(ToString::to_string)
        .and_then(|e| e.open(path).map_err(|e| e.to_string()))
        .and_then(|doc| {
            doc.page_sizes()
                .map(|sizes| (doc, sizes))
                .map_err(|e| e.to_string())
        });
    match opened {
        Ok((doc, sizes)) => {
            emit(Event::Opened {
                path: path.to_path_buf(),
                sizes,
            });
            Some(doc)
        }
        Err(message) => {
            emit(Event::OpenFailed(message));
            None
        }
    }
}

// Mengembalikan perintah baru bila datang di tengah jalan: sisa daftar lama dibuang.
fn render(
    doc: Option<&Document>,
    cache: &mut PageCache,
    pages: &[(i32, u32)],
    rx: &Receiver<Command>,
    emit: &dyn Fn(Event),
) -> Option<Command> {
    let doc = doc?;
    for &(page, width) in pages {
        if let Ok(command) = rx.try_recv() {
            return Some(command);
        }
        let bitmap = match cache.get((page, width)) {
            Some(hit) => hit,
            None => match doc.render(page, width) {
                Ok(bitmap) => {
                    let bitmap = Arc::new(bitmap);
                    cache.insert((page, width), Arc::clone(&bitmap));
                    bitmap
                }
                Err(e) => {
                    emit(Event::PageFailed {
                        page,
                        message: e.to_string(),
                    });
                    continue;
                }
            },
        };
        emit(Event::Rendered {
            page,
            width,
            bitmap,
        });
    }
    None
}
