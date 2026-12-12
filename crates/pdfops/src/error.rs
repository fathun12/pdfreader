#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("PDF: {0}")]
    Pdf(#[from] lopdf::Error),
    #[error("berkas: {0}")]
    Io(#[from] std::io::Error),
    #[error("PDF terenkripsi tidak didukung")]
    Encrypted,
    #[error("tidak ada halaman tersisa")]
    Empty,
    #[error("halaman {0} tidak ada di file sumber")]
    Missing(usize),
    #[error("halaman {0} dipakai dua kali")]
    Duplicate(usize),
    #[error("hasil punya {found} halaman, seharusnya {expected}")]
    Mismatch { found: usize, expected: usize },
    #[error("teks ini tidak bisa diedit: bukan teks biasa di halaman (hasil scan, teks tak terlihat, atau di dalam objek lain)")]
    NotEditable,
    #[error("karakter '{0}' belum didukung, hanya huruf Latin")]
    Char(char),
    #[error("file sudah ada: {0}")]
    Exists(String),
}
