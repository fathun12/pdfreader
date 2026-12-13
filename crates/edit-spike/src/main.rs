mod check;
mod paths;
mod samples;

use std::path::Path;
use std::time::Instant;

use pdfium_render::prelude::Pdfium;

pub type R<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> R<()> {
    let library = Pdfium::pdfium_platform_library_name_at_path("vendor");
    let pdfium = Pdfium::new(Pdfium::bind_to_library(library)?);
    let dir = Path::new("target").join("spike");
    std::fs::create_dir_all(&dir)?;

    let mut cases = samples::all(&pdfium, &dir)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [file, page] = args.as_slice() {
        let page = page.parse::<i32>()? - 1;
        let (original, ordinal) = paths::pick(&pdfium, Path::new(file), page)?;
        println!("teks nyata: '{original}' (objek teks ke-{ordinal})");
        cases.push(samples::Case {
            name: "nyata",
            path: file.into(),
            page,
            ordinal,
            original,
        });
    }

    for case in &cases {
        let new: String = case.original.chars().rev().collect();
        for way in ["A", "B"] {
            let out = dir.join(format!("{}-{way}.pdf", case.name));
            let start = Instant::now();
            let done = if way == "A" {
                paths::pdfium_way(&pdfium, case, &new, &out)
            } else {
                paths::lopdf_way(case, &out)
            }
            .and_then(|()| check::shot(&pdfium, &out, case.page));
            let ms = start.elapsed().as_millis();
            let report = done.and_then(|_| check::report(&pdfium, case, &new, &out));
            match report {
                Ok(line) => println!("{:9} {way}: {line} {ms}ms", case.name),
                Err(e) => println!("{:9} {way}: GAGAL {e}", case.name),
            }
        }
    }
    Ok(())
}
