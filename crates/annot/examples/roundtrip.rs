use std::error::Error;
use std::path::{Path, PathBuf};

use annot::{Kind, Store};

fn load(path: &Path) -> Result<Store, Box<dyn Error>> {
    let mut store = Store::default();
    for found in annot::load(path)? {
        store.import(found);
    }
    Ok(store)
}

fn notes(store: &Store) -> Vec<String> {
    store.iter().filter_map(|a| a.note.clone()).collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let src = PathBuf::from(std::env::args().nth(1).ok_or("pakai: roundtrip <pdf>")?);
    let copy = std::env::temp_dir().join("roundtrip.pdf");
    std::fs::copy(&src, &copy)?;

    let mut store = load(&copy)?;
    println!(
        "awal: {} anotasi, komentar {:?}",
        store.iter().count(),
        notes(&store)
    );

    let id = store.add(
        0,
        Kind::Note {
            point: [100.0, 100.0],
        },
        [255, 229, 138],
    );
    store.set_note(id, Some("satu".to_string()));
    let saved = annot::save(&copy, &copy, &store.plan())?;
    println!("simpan 1: tertulis {}", saved.len());

    let mut store = load(&copy)?;
    println!(
        "muat ulang: {} anotasi, komentar {:?}, dirty = {}",
        store.iter().count(),
        notes(&store),
        store.dirty()
    );
    let target = store
        .iter()
        .find(|a| a.note.as_deref() == Some("satu"))
        .map(|a| a.id)
        .ok_or("komentar satu tidak terbaca")?;
    store.set_note(target, Some("dua".to_string()));
    let saved = annot::save(&copy, &copy, &store.plan())?;
    println!("simpan 2: tertulis {}", saved.len());

    let store = load(&copy)?;
    println!(
        "akhir: {} anotasi, komentar {:?}",
        store.iter().count(),
        notes(&store)
    );
    Ok(())
}
