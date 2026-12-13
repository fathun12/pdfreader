use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;

use crate::document::{Document, Engine, PageSize};
use crate::error::Error;
use crate::outline::OutlineEntry;
use crate::page_cache::PageCache;
use crate::render::{PageBitmap, Task};
use crate::search::{Hit, Job};
use crate::text::PageText;

const CACHE_BYTES: usize = 128 * 1024 * 1024;

enum Command {
    Open(PathBuf),
    Render(Vec<Task>),
    Search(String),
    Text(i32),
    Detach,
    Attach(PathBuf),
    Textless,
    Capture {
        path: PathBuf,
        page: i32,
        width: u32,
        reply: Sender<Option<(PageBitmap, f32)>>,
    },
    Preview {
        bytes: Vec<u8>,
        width: u32,
        reply: Sender<Option<PageBitmap>>,
    },
    ReadText {
        path: PathBuf,
        page: i32,
        reply: Sender<Option<PageText>>,
    },
    PrintOpen {
        path: PathBuf,
        reply: Sender<Option<i32>>,
    },
    PrintPage {
        page: i32,
        width: u32,
        height: u32,
        reply: Sender<Option<PageBitmap>>,
    },
    PrintClose {
        reply: Sender<()>,
    },
}

pub enum Event {
    Opened {
        path: PathBuf,
        sizes: Vec<PageSize>,
    },
    Outline(Vec<OutlineEntry>),
    Rendered {
        page: i32,
        width: u32,
        bitmap: Arc<PageBitmap>,
    },
    /// Satu strip halaman (zoom besar); `y` dalam piksel dari atas halaman.
    Stripped {
        page: i32,
        width: u32,
        y: u32,
        bitmap: Arc<PageBitmap>,
    },
    PageFailed {
        page: i32,
        message: String,
    },
    OpenFailed {
        path: PathBuf,
        message: String,
    },
    SearchHits {
        query: String,
        hits: Vec<Hit>,
    },
    SearchDone {
        query: String,
    },
    PageText {
        page: i32,
        text: Arc<PageText>,
    },
    /// Halaman tanpa lapisan teks (hasil scan), urut naik.
    Textless(Vec<usize>),
    /// Dokumen sudah ditutup; file boleh ditimpa.
    Detached,
}

/// Pengecekan halaman scan, satu halaman per langkah.
#[derive(Default)]
struct TextScan {
    next: i32,
    found: Vec<usize>,
}

#[derive(Clone)]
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
        self.render_strips(Vec::new(), pages);
    }

    /// Strip lebih dulu, lalu halaman utuh. Satu daftar, karena daftar baru membuang sisa yang lama.
    pub fn render_strips(&self, strips: Vec<Task>, pages: Vec<(i32, u32)>) {
        let mut tasks = strips;
        tasks.extend(
            pages
                .into_iter()
                .map(|(page, width)| Task::page(page, width)),
        );
        let _ = self.tx.send(Command::Render(tasks));
    }

    /// Cari di seluruh dokumen. Teks kosong membatalkan pencarian yang berjalan.
    pub fn search(&self, query: String) {
        let _ = self.tx.send(Command::Search(query));
    }

    /// Minta teks satu halaman (dari 0). Hasil datang sebagai `Event::PageText`.
    pub fn text(&self, page: i32) {
        let _ = self.tx.send(Command::Text(page));
    }

    /// Menutup dokumen (melepas file) lalu mengirim `Event::Detached`.
    pub fn detach(&self) {
        let _ = self.tx.send(Command::Detach);
    }

    /// Membuka ulang file tanpa `Event::Opened`: tampilan dan anotasi aplikasi tetap.
    pub fn attach(&self, path: PathBuf) {
        let _ = self.tx.send(Command::Attach(path));
    }

    /// Minta daftar halaman tanpa teks. Hasil datang sebagai `Event::Textless`.
    pub fn textless(&self) {
        let _ = self.tx.send(Command::Textless);
    }

    /// Merender satu halaman untuk OCR dan menunggu hasilnya (memblokir pemanggil).
    /// Gagal bila yang terbuka bukan `path` atau dokumen sedang dilepas.
    pub fn capture(&self, path: &Path, page: i32, width: u32) -> Option<(PageBitmap, f32)> {
        let (reply, answer) = channel();
        let path = path.to_path_buf();
        let command = Command::Capture {
            path,
            page,
            width,
            reply,
        };
        self.tx.send(command).ok()?;
        answer.recv().ok()?
    }

    /// Merender halaman pertama PDF di memori dan menunggu hasilnya (memblokir pemanggil).
    pub fn preview(&self, bytes: Vec<u8>, width: u32) -> Option<PageBitmap> {
        let (reply, answer) = channel();
        let command = Command::Preview {
            bytes,
            width,
            reply,
        };
        self.tx.send(command).ok()?;
        answer.recv().ok()?
    }

    /// Teks satu halaman (dari 0) dan menunggu hasilnya (memblokir pemanggil).
    /// None bila yang terbuka bukan `path` atau halaman gagal dibaca.
    pub fn read_text(&self, path: &Path, page: i32) -> Option<PageText> {
        let (reply, answer) = channel();
        let command = Command::ReadText {
            path: path.to_path_buf(),
            page,
            reply,
        };
        self.tx.send(command).ok()?;
        answer.recv().ok()?
    }
}

impl Worker {
    /// Membuka salinan untuk dicetak dan mengembalikan jumlah halamannya (memblokir).
    /// None bila salinan gagal dibuka.
    pub fn print_open(&self, path: &Path) -> Option<i32> {
        let (reply, answer) = channel();
        let command = Command::PrintOpen {
            path: path.to_path_buf(),
            reply,
        };
        self.tx.send(command).ok()?;
        answer.recv().ok()?
    }

    /// Satu halaman (dari 0) yang muat di kotak `width` x `height` piksel (memblokir).
    pub fn print_page(&self, page: i32, width: u32, height: u32) -> Option<PageBitmap> {
        let (reply, answer) = channel();
        let command = Command::PrintPage {
            page,
            width,
            height,
            reply,
        };
        self.tx.send(command).ok()?;
        answer.recv().ok()?
    }

    /// Menutup salinan cetak dan menunggu sampai filenya terlepas (memblokir).
    pub fn print_close(&self) {
        let (reply, answer) = channel();
        if self.tx.send(Command::PrintClose { reply }).is_ok() {
            let _ = answer.recv();
        }
    }
}

// Perintah selalu didahulukan. Saat antrean perintah kosong, dikerjakan satu
// langkah: render, lalu cek halaman scan, lalu cari.
fn run(rx: &Receiver<Command>, emit: &dyn Fn(Event)) {
    let engine = Engine::load();
    let mut doc: Option<Document> = None;
    let mut cache = PageCache::new(CACHE_BYTES);
    let mut queue: VecDeque<Task> = VecDeque::new();
    let mut scan: Option<TextScan> = None;
    let mut job: Option<Job> = None;
    let mut loaded: Option<PathBuf> = None;
    let mut printing: Option<Document> = None;
    loop {
        let busy = !queue.is_empty() || (doc.is_some() && (scan.is_some() || job.is_some()));
        let command = match next_command(rx, busy) {
            Ok(command) => command,
            Err(()) => return,
        };
        let Some(command) = command else {
            if let Some(task) = queue.pop_front() {
                if let Some(open) = &doc {
                    render(open, &mut cache, task, emit);
                }
            } else if let Some(open) = &doc {
                match scan.take() {
                    Some(task) => scan = step_scan(open, task, emit),
                    None => job = job.and_then(|j| advance(doc.as_ref(), j, emit)),
                }
            }
            continue;
        };
        match command {
            Command::Open(path) => {
                cache.clear();
                queue.clear();
                scan = None;
                job = None;
                doc = open(&engine, &path, emit);
                loaded = doc.as_ref().map(|_| path);
            }
            Command::Render(pages) => queue = pages.into(),
            Command::Search(query) => job = start_search(doc.as_ref(), &query),
            Command::Detach => {
                doc = None;
                queue.clear();
                job = None;
                loaded = None;
                emit(Event::Detached);
            }
            Command::Attach(path) => {
                doc = reopen(&engine, &path, emit);
                loaded = doc.as_ref().map(|_| path);
            }
            Command::Textless => scan = Some(TextScan::default()),
            Command::Capture {
                path,
                page,
                width,
                reply,
            } => {
                let shot = doc
                    .as_ref()
                    .filter(|_| loaded.as_ref() == Some(&path))
                    .and_then(|d| d.render_scan(page, width).ok());
                let _ = reply.send(shot);
            }
            Command::Preview {
                bytes,
                width,
                reply,
            } => {
                let shot = engine
                    .as_ref()
                    .ok()
                    .and_then(|e| e.open_bytes(bytes).ok())
                    .and_then(|d| d.render(0, width).ok());
                let _ = reply.send(shot);
            }
            Command::ReadText { path, page, reply } => {
                let text = doc
                    .as_ref()
                    .filter(|_| loaded.as_ref() == Some(&path))
                    .and_then(|d| d.page_text(page).ok());
                let _ = reply.send(text);
            }
            Command::PrintOpen { path, reply } => {
                printing = engine.as_ref().ok().and_then(|e| e.open(&path).ok());
                let _ = reply.send(printing.as_ref().map(Document::page_count));
            }
            Command::PrintPage {
                page,
                width,
                height,
                reply,
            } => {
                let shot = printing
                    .as_ref()
                    .and_then(|d| d.render_fit(page, width, height).ok());
                let _ = reply.send(shot);
            }
            Command::PrintClose { reply } => {
                printing = None;
                let _ = reply.send(());
            }
            Command::Text(page) => {
                if let Some(text) = doc.as_ref().and_then(|d| d.page_text(page).ok()) {
                    emit(Event::PageText {
                        page,
                        text: Arc::new(text),
                    });
                }
            }
        }
    }
}

// Saat masih ada pekerjaan, antrean kosong berarti `Ok(None)`: lanjutkan pekerjaan.
fn next_command(rx: &Receiver<Command>, busy: bool) -> Result<Option<Command>, ()> {
    if !busy {
        return rx.recv().map(Some).map_err(|_| ());
    }
    match rx.try_recv() {
        Ok(command) => Ok(Some(command)),
        Err(TryRecvError::Empty) => Ok(None),
        Err(TryRecvError::Disconnected) => Err(()),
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
            emit(Event::Outline(doc.outline()));
            Some(doc)
        }
        Err(message) => {
            emit(Event::OpenFailed {
                path: path.to_path_buf(),
                message,
            });
            None
        }
    }
}

fn reopen(engine: &Result<Engine, Error>, path: &Path, emit: &dyn Fn(Event)) -> Option<Document> {
    let opened = engine
        .as_ref()
        .map_err(ToString::to_string)
        .and_then(|e| e.open(path).map_err(|e| e.to_string()));
    match opened {
        Ok(doc) => Some(doc),
        Err(message) => {
            emit(Event::OpenFailed {
                path: path.to_path_buf(),
                message,
            });
            None
        }
    }
}

fn start_search(doc: Option<&Document>, query: &str) -> Option<Job> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    doc.map(|_| Job::new(query.to_string()))
}

// Satu halaman per langkah. Mengembalikan pekerjaan bila masih ada halaman tersisa.
fn advance(doc: Option<&Document>, mut job: Job, emit: &dyn Fn(Event)) -> Option<Job> {
    let query = job.query().to_string();
    match job.step(doc?) {
        Some(hits) => {
            if !hits.is_empty() {
                emit(Event::SearchHits { query, hits });
            }
            Some(job)
        }
        None => {
            emit(Event::SearchDone { query });
            None
        }
    }
}

fn step_scan(doc: &Document, mut scan: TextScan, emit: &dyn Fn(Event)) -> Option<TextScan> {
    if scan.next >= doc.page_count() {
        emit(Event::Textless(scan.found));
        return None;
    }
    if doc.is_textless(scan.next) {
        if let Ok(page) = usize::try_from(scan.next) {
            scan.found.push(page);
        }
    }
    scan.next += 1;
    Some(scan)
}

fn render(doc: &Document, cache: &mut PageCache, task: Task, emit: &dyn Fn(Event)) {
    let bitmap = match cache.get(task) {
        Some(hit) => hit,
        None => match draw(doc, task) {
            Ok(bitmap) => {
                let bitmap = Arc::new(bitmap);
                cache.insert(task, Arc::clone(&bitmap));
                bitmap
            }
            Err(e) => {
                emit(Event::PageFailed {
                    page: task.page,
                    message: e.to_string(),
                });
                return;
            }
        },
    };
    let (page, width) = (task.page, task.width);
    match task.strip {
        Some((y, _)) => emit(Event::Stripped {
            page,
            width,
            y,
            bitmap,
        }),
        None => emit(Event::Rendered {
            page,
            width,
            bitmap,
        }),
    }
}

fn draw(doc: &Document, task: Task) -> Result<PageBitmap, Error> {
    match task.strip {
        Some((y, height)) => doc.render_strip(task.page, task.width, y, height),
        None => doc.render(task.page, task.width),
    }
}
