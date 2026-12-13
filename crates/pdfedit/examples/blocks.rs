use std::path::Path;
use std::time::Instant;

use pdfedit::{InstalledFonts, ObjectKind, PageSource, PdfFile};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, number] = args.as_slice() else {
        return Err("pakai: blocks <pdf> <halaman>".into());
    };
    let start = Instant::now();
    let fonts = InstalledFonts::system();
    let scan = start.elapsed().as_millis();
    let start = Instant::now();
    let page = PdfFile::open(Path::new(path), fonts)?.page(number.parse::<usize>()? - 1)?;
    println!("font {scan} ms, halaman {} ms", start.elapsed().as_millis());
    for object in &page.objects {
        if let ObjectKind::Text(text) = &object.kind {
            let b = object.bounds;
            let head: String = text.content.chars().take(50).collect();
            println!(
                "[{:.0},{:.0} {:.0}x{:.0}] {} {} {:?} {:?} | {head}",
                b.x,
                b.y,
                b.w,
                b.h,
                text.style.font_family,
                text.style.font_size,
                text.font,
                text.style.align,
            );
        }
    }
    Ok(())
}
