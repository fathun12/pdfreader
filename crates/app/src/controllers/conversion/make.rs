//! Kerja konversi di thread sendiri: baca halaman lewat worker, tulis ke tujuan.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use convert::{Deck, Format, Shot};
use engine::PageText;

use super::lines;
use crate::state::ConvertJob;

const DPI: f32 = 150.0;
const QUALITY: u8 = 88;
const CLOSED: &str = "Dokumen ditutup atau diganti selama konversi";

pub struct Outcome {
    pub text: String,
    /// Berhasil, tetapi ada hal yang perlu diketahui pengguna.
    pub warn: bool,
}

pub fn run(
    job: &ConvertJob,
    format: Format,
    dest: &Path,
    progress: &dyn Fn(usize, usize),
) -> Result<Outcome, String> {
    match format {
        Format::Jpeg => images(job, dest, progress),
        Format::Pptx => deck(job, dest, progress),
        _ => text(job, format, dest, progress),
    }
}

fn text(
    job: &ConvertJob,
    format: Format,
    dest: &Path,
    progress: &dyn Fn(usize, usize),
) -> Result<Outcome, String> {
    let total = job.sizes.len();
    let mut pages = Vec::with_capacity(total);
    let mut empty = 0;
    for (index, &size) in job.sizes.iter().enumerate() {
        let page = match job.ocr.get(&index) {
            Some(page) => page.clone(),
            None => lines::page(&read(job, index)?, size),
        };
        if page.lines.is_empty() {
            empty += 1;
        }
        pages.push(page);
        tick(progress, index + 1, total);
    }
    if empty == total {
        return Err(
            "PDF ini tidak punya teks. Jalankan OCR dulu lewat banner di atas halaman".into(),
        );
    }
    write_file(dest, |out| {
        let written = match format {
            Format::Docx => convert::write_docx(&pages, out),
            Format::Xlsx => convert::write_xlsx(&pages, out),
            _ => convert::write_rtf(&pages, out),
        };
        written.map_err(|e| e.to_string())
    })?;
    let label = format.label();
    let name = file_name(dest);
    Ok(if empty > 0 {
        Outcome {
            text: format!(
                "{label} tersimpan: {name}. {empty} dari {total} halaman tanpa teks (scan belum di-OCR?)"
            ),
            warn: true,
        }
    } else {
        Outcome {
            text: format!("{label} tersimpan: {name}"),
            warn: false,
        }
    })
}

fn deck(job: &ConvertJob, dest: &Path, progress: &dyn Fn(usize, usize)) -> Result<Outcome, String> {
    let total = job.sizes.len();
    write_file(dest, |out| {
        let mut deck = Deck::new(out);
        for (index, &(width, height)) in job.sizes.iter().enumerate() {
            let bytes = page_jpeg(job, index)?;
            deck.add(width, height, &bytes).map_err(|e| e.to_string())?;
            tick(progress, index + 1, total);
        }
        deck.finish().map_err(|e| e.to_string())
    })?;
    Ok(Outcome {
        text: format!(
            "PowerPoint tersimpan: {} ({total} slide berisi gambar, tanpa anotasi)",
            file_name(dest)
        ),
        warn: false,
    })
}

fn images(
    job: &ConvertJob,
    dir: &Path,
    progress: &dyn Fn(usize, usize),
) -> Result<Outcome, String> {
    let total = job.sizes.len();
    let paths: Vec<PathBuf> = (1..=total)
        .map(|n| dir.join(format!("{}-{n:03}.jpg", job.stem)))
        .collect();
    if let Some(taken) = paths.iter().find(|p| p.exists()) {
        return Err(format!(
            "Sudah ada file {} di folder itu. Pilih folder lain",
            file_name(taken)
        ));
    }
    let mut written: Vec<&PathBuf> = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let saved = page_jpeg(job, index).and_then(|bytes| {
            fs::write(path, bytes).map_err(|e| format!("Gagal menyimpan {}: {e}", path.display()))
        });
        if let Err(message) = saved {
            let _ = fs::remove_file(path);
            for file in &written {
                let _ = fs::remove_file(file);
            }
            return Err(message);
        }
        written.push(path);
        tick(progress, index + 1, total);
    }
    let folder = dir.file_name().map_or_else(
        || dir.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    Ok(Outcome {
        text: format!("{total} gambar JPEG tersimpan di {folder} (tanpa anotasi)"),
        warn: false,
    })
}

fn read(job: &ConvertJob, index: usize) -> Result<PageText, String> {
    let page = i32::try_from(index).map_err(|e| e.to_string())?;
    job.worker
        .read_text(&job.path, page)
        .ok_or_else(|| format!("Halaman {} tidak bisa dibaca. {CLOSED}", index + 1))
}

fn page_jpeg(job: &ConvertJob, index: usize) -> Result<Vec<u8>, String> {
    let &(points, _) = job.sizes.get(index).ok_or("Halaman tidak ada")?;
    let page = i32::try_from(index).map_err(|e| e.to_string())?;
    let (bitmap, _) = job
        .worker
        .capture(&job.path, page, pixel_width(points))
        .ok_or_else(|| format!("Halaman {} gagal dirender. {CLOSED}", index + 1))?;
    let shot = Shot {
        width: bitmap.width,
        height: bitmap.height,
        rgba: bitmap.rgba,
    };
    convert::encode_jpeg(&shot, QUALITY).map_err(|e| e.to_string())
}

fn pixel_width(points: f32) -> u32 {
    (points * DPI / 72.0).round().clamp(400.0, 3200.0) as u32
}

// Ditulis ke NAMA.part dulu, lalu diganti nama: file tujuan tidak pernah setengah jadi.
fn write_file(
    dest: &Path,
    write: impl FnOnce(BufWriter<File>) -> Result<(), String>,
) -> Result<(), String> {
    let mut name = dest.as_os_str().to_owned();
    name.push(".part");
    let part = PathBuf::from(name);
    let file = File::create(&part).map_err(|e| format!("Gagal membuat file: {e}"))?;
    let result = write(BufWriter::new(file))
        .and_then(|()| fs::rename(&part, dest).map_err(|e| format!("Gagal menyimpan: {e}")));
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn tick(progress: &dyn Fn(usize, usize), done: usize, total: usize) {
    if done.is_multiple_of(50) && done < total {
        progress(done, total);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}
