use crate::app::{apply, MainWindow, PaletteRow};
use crate::controllers::{compress, conversion, print, searchable, tabs};
use crate::state::{self, State};
use convert::Format;

#[derive(Clone, Copy)]
pub enum Command {
    Open,
    Save,
    SaveAs,
    CloseTab,
    Undo,
    Redo,
    Panel(&'static str),
    Tool(&'static str),
    Zoom(&'static str),
    EditPdf,
    Organize,
    Merge,
    Split,
    Compress,
    Searchable,
    Convert(Format),
    Print,
    Theme,
}

pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub keys: &'static str,
    pub command: Command,
}

const fn entry(
    id: &'static str,
    name: &'static str,
    keys: &'static str,
    command: Command,
) -> Entry {
    Entry {
        id,
        name,
        keys,
        command,
    }
}

const ALL: &[Entry] = &[
    entry("open", "Buka PDF", "Ctrl+O", Command::Open),
    entry("save", "Simpan", "Ctrl+S", Command::Save),
    entry("save-as", "Simpan sebagai", "Ctrl+Shift+S", Command::SaveAs),
    entry("close-tab", "Tutup tab", "Ctrl+W", Command::CloseTab),
    entry("undo", "Urungkan", "Ctrl+Z", Command::Undo),
    entry("redo", "Ulangi", "Ctrl+Y", Command::Redo),
    entry(
        "find",
        "Cari di dokumen",
        "Ctrl+F",
        Command::Panel("search"),
    ),
    entry("thumbs", "Panel thumbnail", "", Command::Panel("thumbs")),
    entry("outline", "Panel daftar isi", "", Command::Panel("outline")),
    entry("comments", "Panel komentar", "", Command::Panel("comments")),
    entry("settings", "Pengaturan", "", Command::Panel("settings")),
    entry("print", "Cetak", "Ctrl+P", Command::Print),
    entry("theme", "Ganti tema terang atau gelap", "", Command::Theme),
    entry("tool-select", "Alat: Pilih", "", Command::Tool("select")),
    entry("tool-zoom", "Alat: Zoom", "", Command::Tool("zoom")),
    entry(
        "tool-highlight",
        "Alat: Sorot",
        "",
        Command::Tool("highlight"),
    ),
    entry(
        "tool-underline",
        "Alat: Garis bawah",
        "",
        Command::Tool("underline"),
    ),
    entry("tool-note", "Alat: Catatan", "", Command::Tool("note")),
    entry("tool-draw", "Alat: Gambar", "", Command::Tool("draw")),
    entry("tool-eraser", "Alat: Hapus", "", Command::Tool("eraser")),
    entry("sign", "Alat: Tanda tangan", "", Command::Tool("sign")),
    entry("zoom-in", "Perbesar", "Ctrl+=", Command::Zoom("in")),
    entry("zoom-out", "Perkecil", "Ctrl+-", Command::Zoom("out")),
    entry(
        "fit-width",
        "Lebar halaman",
        "Ctrl+0",
        Command::Zoom("fit-width"),
    ),
    entry(
        "fit-page",
        "Satu halaman",
        "Ctrl+9",
        Command::Zoom("fit-page"),
    ),
    entry("editpdf", "Edit PDF", "", Command::EditPdf),
    entry("organize", "Atur halaman", "", Command::Organize),
    entry("merge", "Gabung PDF", "", Command::Merge),
    entry("split", "Pecah atau ekstrak PDF", "", Command::Split),
    entry("compress", "Kompres PDF", "", Command::Compress),
    entry(
        "searchable",
        "Simpan sebagai PDF dapat dicari (OCR)",
        "",
        Command::Searchable,
    ),
    entry(
        "convert-docx",
        "Konversi ke Word (.docx)",
        "",
        Command::Convert(Format::Docx),
    ),
    entry(
        "convert-pptx",
        "Konversi ke PowerPoint (.pptx)",
        "",
        Command::Convert(Format::Pptx),
    ),
    entry(
        "convert-xlsx",
        "Konversi ke Excel (.xlsx)",
        "",
        Command::Convert(Format::Xlsx),
    ),
    entry(
        "convert-jpeg",
        "Konversi ke JPEG (satu file per halaman)",
        "",
        Command::Convert(Format::Jpeg),
    ),
    entry(
        "convert-rtf",
        "Konversi ke RTF",
        "",
        Command::Convert(Format::Rtf),
    ),
];

/// Perintah yang namanya memuat semua kata di `query`.
pub fn rows(query: &str) -> Vec<PaletteRow> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    ALL.iter()
        .filter(|e| {
            let name = e.name.to_lowercase();
            words.iter().all(|word| name.contains(*word))
        })
        .map(|e| PaletteRow {
            id: e.id.into(),
            name: e.name.into(),
            keys: e.keys.into(),
        })
        .collect()
}

pub fn find(id: &str) -> Option<Command> {
    ALL.iter().find(|e| e.id == id).map(|e| e.command)
}

pub fn run(window: &MainWindow, command: Command) {
    match command {
        Command::Open => window.invoke_open_file(),
        Command::Save => window.invoke_save(),
        Command::SaveAs => window.invoke_save_as(),
        Command::CloseTab => tabs::close(window, state::with(|s| s.active_tab())),
        Command::Undo => apply(window, &state::with(State::undo)),
        Command::Redo => apply(window, &state::with(State::redo)),
        Command::Panel(name) => window.set_panel(name.into()),
        Command::Tool(name) => window.set_tool(name.into()),
        Command::Zoom(key) => window.invoke_zoom_key(key.into()),
        Command::EditPdf => crate::edit::open(window),
        Command::Organize => window.invoke_organize(),
        Command::Merge => window.invoke_merge(),
        Command::Split => window.invoke_split(),
        Command::Compress => compress::start(window),
        Command::Searchable => searchable::start(window),
        Command::Convert(format) => conversion::start(window, format),
        Command::Print => print::start(window),
        Command::Theme => window.invoke_toggle_theme(),
    }
    // Mode layar penuh dan kolom cari mengatur fokusnya sendiri.
    let own_focus = matches!(command, Command::Panel("search"))
        || window.get_editing()
        || state::with(|s| s.locked());
    if !own_focus {
        window.invoke_focus_pages();
    }
}
