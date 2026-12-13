use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::thread;

use pdfedit::{Error, InstalledFonts, PageSource, PdfFile, PdfPageModel};

pub(super) struct Request {
    pub path: PathBuf,
    pub page: usize,
    pub reload: bool,
    pub ticket: u64,
}

/// Satu thread pembaca, supaya pindai font cukup sekali.
pub(super) fn spawn(
    done: impl Fn(u64, Result<PdfPageModel, String>) + Send + 'static,
) -> Sender<Request> {
    let (sender, receiver) = channel::<Request>();
    thread::spawn(move || {
        let mut slot = None;
        for request in receiver {
            let result = read(&mut slot, &request).map_err(|e| e.to_string());
            done(request.ticket, result);
        }
    });
    sender
}

fn read(slot: &mut Option<(PathBuf, PdfFile)>, request: &Request) -> Result<PdfPageModel, Error> {
    let file = match slot.take() {
        Some((path, mut file)) => {
            if request.reload || path != request.path {
                file.reload(&request.path)?;
            }
            file
        }
        None => PdfFile::open(&request.path, InstalledFonts::system())?,
    };
    let page = file.page(request.page);
    *slot = Some((request.path.clone(), file));
    page
}
