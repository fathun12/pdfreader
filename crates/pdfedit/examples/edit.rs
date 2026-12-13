use std::path::Path;

use pdfedit::{HistoryManager, InstalledFonts, PageSink, PageSource, Pages, PdfFile, Set};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, number, block, text, out] = args.as_slice() else {
        return Err("pakai: edit <pdf> <halaman> <kotak dari 0> <teks baru> <hasil.pdf>".into());
    };
    let index = number.parse::<usize>()? - 1;
    let mut file = PdfFile::open(Path::new(path), InstalledFonts::system())?;
    let page = file.page(index)?;
    let id = page
        .objects
        .get(block.parse::<usize>()?)
        .ok_or("kotak tidak ada")?
        .id;
    let mut pages = Pages::from([(index, page)]);
    let step = Box::new(Set::text(id, text.clone()));
    HistoryManager::default().apply(&mut pages, index, step)?;
    file.write(&pages, Path::new(out))?;
    println!("tersimpan: {out}");
    Ok(())
}
