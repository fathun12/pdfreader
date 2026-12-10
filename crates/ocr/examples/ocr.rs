use std::collections::HashMap;
use std::error::Error;
use std::fmt::Write;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Instant;

use engine::Engine;
use ocr::{Event, Lang, Pack, Scan, Worker, RENDER_WIDTH};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "pakai: ocr <pdf> <latin|arabic> <halaman>...";
    let [pdf, lang, numbers @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let lang = Lang::from_id(lang).ok_or(usage)?;

    let engine = Engine::load()?;
    let doc = engine.open(Path::new(pdf))?;
    let sizes = doc.page_sizes()?;
    let mut pages = Vec::new();
    let mut scans = HashMap::new();
    for number in numbers {
        let page = number.parse::<usize>()?.checked_sub(1).ok_or(usage)?;
        let &(width, _) = sizes.get(page).ok_or("halaman di luar dokumen")?;
        let bitmap = doc.render(i32::try_from(page)?, RENDER_WIDTH)?;
        let scan = Scan {
            scale: bitmap.width as f32 / width,
            width: bitmap.width,
            height: bitmap.height,
            rgba: bitmap.rgba,
        };
        scans.insert(page, scan);
        pages.push(page);
    }

    let (tx, rx) = channel();
    let worker = Worker::spawn(
        Pack::find()?,
        move |page| scans.remove(&page),
        move |event| {
            let _ = tx.send(event);
        },
    );
    let total = pages.len();
    let mut start = Instant::now();
    worker.want(ocr::file_key(Path::new(pdf))?, lang, pages);

    let mut report = String::new();
    for _ in 0..total {
        match rx.recv()? {
            Event::Done {
                page, text, cached, ..
            } => {
                println!(
                    "hal {}: {} baris, {} ms, cache: {cached}",
                    page + 1,
                    text.lines.len(),
                    start.elapsed().as_millis()
                );
                writeln!(report, "== hal {}", page + 1)?;
                for line in text.lines {
                    let [x, y, w, h] = line.rect;
                    writeln!(report, "[{x:.0} {y:.0} {w:.0} {h:.0}] {}", line.text)?;
                }
            }
            Event::Failed { page, message, .. } => println!("hal {}: GAGAL {message}", page + 1),
        }
        start = Instant::now();
    }
    let out = std::env::temp_dir().join("ocr.txt");
    std::fs::write(&out, report)?;
    println!("teks: {}", out.display());
    Ok(())
}
