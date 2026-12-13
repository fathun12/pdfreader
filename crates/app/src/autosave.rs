use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::thread::{self, JoinHandle};

use annot::Draft;

use crate::state;

/// Berkas draft dan isinya; None berarti dihapus.
type Message = (PathBuf, Option<Draft>);

struct Writer {
    tx: Sender<Message>,
    thread: JoinHandle<()>,
}

thread_local! {
    static WRITER: RefCell<Option<Writer>> = const { RefCell::new(None) };
}

pub fn start() {
    let (tx, rx) = channel::<Message>();
    let thread = thread::spawn(move || {
        for (file, draft) in rx {
            let Some(draft) = draft else {
                let _ = fs::remove_file(&file);
                continue;
            };
            if let Err(e) = draft.write(&file) {
                eprintln!("draft: {e}");
            }
        }
    });
    WRITER.set(Some(Writer { tx, thread }));
}

pub fn tick() {
    if let Some((pdf, draft)) = state::with(|s| s.take_draft()) {
        send((draft_file(&pdf), draft));
    }
}

pub fn remove(pdf: &Path) {
    send((draft_file(pdf), None));
}

/// Menulis perubahan terakhir lalu menunggu penulis selesai.
pub fn stop() {
    tick();
    if let Some(writer) = WRITER.take() {
        drop(writer.tx);
        let _ = writer.thread.join();
    }
}

pub fn read(pdf: &Path) -> Option<Draft> {
    Draft::read(&draft_file(pdf))
}

/// Menyisihkan draft yang tidak cocok lagi dengan filenya, tanpa membuangnya.
pub fn set_aside(pdf: &Path) -> Option<PathBuf> {
    let file = draft_file(pdf);
    let kept = file.with_extension("lama.json");
    fs::rename(file, &kept).ok()?;
    Some(kept)
}

fn send(message: Message) {
    WRITER.with_borrow(|writer| {
        if let Some(writer) = writer {
            let _ = writer.tx.send(message);
        }
    });
}

pub fn draft_file(pdf: &Path) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let full = std::path::absolute(pdf).unwrap_or_else(|_| pdf.to_path_buf());
    // FNV-1a: hasilnya tetap sama antarversi Rust.
    let key = full
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
    base.join("pdfreader")
        .join("recovery")
        .join(format!("{key:016x}.json"))
}
