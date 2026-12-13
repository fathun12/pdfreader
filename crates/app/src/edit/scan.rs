use pdfedit::ScanLine;

use super::reader::Request;
use super::{send, with, ScanStep};
use crate::app::MainWindow;
use crate::controllers::dialog::toast::{self, Kind};
use crate::state;

fn stop(window: &MainWindow) {
    with(|s| s.scanning = false);
    window.set_edit_busy(false);
}

pub(super) fn step(window: &MainWindow, page: usize, width: u32) {
    match state::with(|s| s.edit_scan(page)) {
        ScanStep::Wait => {}
        ScanStep::Start if with(|s| std::mem::replace(&mut s.started, true)) == Some(false) => {
            window.invoke_ocr_start("latin".into());
        }
        ScanStep::Ask if with(|s| std::mem::replace(&mut s.asked, true)) == Some(false) => {
            state::with(|s| s.edit_scan_ask(page));
        }
        ScanStep::Start | ScanStep::Ask => {
            stop(window);
            let text = "OCR tidak menghasilkan teks di halaman ini";
            toast::show(window, Kind::Info, text);
        }
        ScanStep::NoPack => {
            stop(window);
            let text = "OCR pack belum terpasang: tutup Edit PDF, unduh lewat banner OCR";
            toast::show(window, Kind::Info, text);
        }
        ScanStep::Failed(message) => {
            stop(window);
            toast::show(window, Kind::Error, message);
        }
        ScanStep::Ready(lang, found) => {
            stop(window);
            if lang != ocr::Lang::Latin {
                let text = "Edit teks Arab pada scan belum tersedia";
                toast::show(window, Kind::Info, text);
                return;
            }
            let lines = found
                .lines
                .into_iter()
                .map(|l| ScanLine {
                    text: l.text,
                    rect: l.rect,
                })
                .collect();
            send(Request::Scan { page, lines, width });
        }
    }
}
