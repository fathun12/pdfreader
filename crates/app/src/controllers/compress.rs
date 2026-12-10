use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use slint::ComponentHandle;

use super::dialog;
use crate::app::{apply, MainWindow};
use crate::autosave;
use crate::state;

const TITLE: &str = "Kompres PDF";

/// Memadatkan dokumen aktif di thread, lalu menawarkan hasilnya bila lebih kecil.
pub fn start(window: &MainWindow) {
    let (update, begun) = state::with(|s| s.compress_begin());
    apply(window, &update);
    let Some((src, plan)) = begun else {
        return;
    };
    let weak = window.as_weak();
    thread::spawn(move || {
        let tmp = src.with_extension("pdf.small");
        let result = squeeze(&src, &tmp, &plan);
        let _ = weak.upgrade_in_event_loop(move |window| measured(&window, &src, tmp, result));
    });
}

/// pdfium sudah melepas file: hasil kompres menggantikan file asli.
pub fn detached(window: &MainWindow) {
    let Some((src, tmp)) = state::with(|s| s.take_squeeze()) else {
        return;
    };
    let update = match fs::rename(&tmp, &src) {
        Ok(()) => {
            autosave::remove(&src);
            state::with(|s| s.compress_done(&src))
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            let update = state::with(|s| s.abort_save(&src));
            tell(MessageLevel::Error, &format!("Gagal menimpa file: {e}"));
            update
        }
    };
    apply(window, &update);
}

// Anotasi yang belum tersimpan ikut dipadatkan, seperti Atur halaman.
fn squeeze(src: &Path, tmp: &Path, plan: &annot::Plan) -> Result<pdfops::Sizes, String> {
    if plan.is_empty() {
        return pdfops::compress(src, tmp).map_err(|e| e.to_string());
    }
    let staged = src.with_extension("ann.tmp");
    annot::save(src, &staged, plan).map_err(|e| e.to_string())?;
    let done = pdfops::compress(&staged, tmp);
    let _ = fs::remove_file(&staged);
    done.map_err(|e| e.to_string())
}

fn measured(window: &MainWindow, src: &Path, tmp: PathBuf, result: Result<pdfops::Sizes, String>) {
    let sizes = match result {
        Ok(sizes) => sizes,
        Err(message) => {
            state::with(|s| s.compress_cancel());
            tell(MessageLevel::Error, &message);
            return;
        }
    };
    let change = format!("{} → {}", size(sizes.before), size(sizes.after));
    if sizes.after >= sizes.before {
        discard(&tmp);
        let text = format!(
            "Hasil tidak lebih kecil ({change}). PDF scan dan PDF yang sudah padat \
             hampir tidak bisa dihemat. File tidak diubah."
        );
        tell(MessageLevel::Info, &text);
        return;
    }
    let saved = 100.0 * (sizes.before - sizes.after) as f64 / sizes.before as f64;
    let question = format!("{change}, hemat {saved:.1}%.\nFile asli akan ditimpa. Lanjutkan?");
    if !confirm(&question.replace('.', ",").replace(",\n", ".\n")) {
        discard(&tmp);
        return;
    }
    if !state::with(|s| s.compress_still(src)) {
        discard(&tmp);
        tell(
            MessageLevel::Warning,
            "Dokumen atau anotasinya berubah selama kompres. File tidak diubah, ulangi kompres.",
        );
        return;
    }
    let update = state::with(|s| s.compress_replace(tmp));
    apply(window, &update);
}

fn discard(tmp: &Path) {
    let _ = fs::remove_file(tmp);
    state::with(|s| s.compress_cancel());
}

fn size(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        format!("{kb:.0} KB")
    } else {
        format!("{:.1} MB", kb / 1024.0)
    }
}

fn tell(level: MessageLevel, text: &str) {
    let _ = dialog::show(
        MessageDialog::new()
            .set_level(level)
            .set_title(TITLE)
            .set_description(text),
    );
}

fn confirm(text: &str) -> bool {
    let answer = dialog::show(
        MessageDialog::new()
            .set_title(TITLE)
            .set_description(text)
            .set_buttons(MessageButtons::YesNo),
    );
    answer == MessageDialogResult::Yes
}
