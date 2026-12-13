#[derive(Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("halaman {0} belum dibaca")]
    NoPage(usize),
    #[error("objek tidak ditemukan")]
    Missing,
    #[error("objek ini bukan teks")]
    NotText,
    #[error("PDF terenkripsi tidak didukung")]
    Encrypted,
    #[error("PDF bertanda tangan digital tidak bisa diedit: tanda tangannya akan rusak")]
    Signed,
    #[error("PDF: {0}")]
    Pdf(String),
    #[error("{0}")]
    Locked(String),
    #[error("belum didukung: {0}")]
    Unsupported(String),
    #[error("font {0} tidak boleh ditanam di PDF (izin font)")]
    EmbedDenied(String),
    #[error("font tidak punya huruf {0:?}")]
    NoGlyph(char),
    #[error("font: {0}")]
    Font(String),
    #[error("berkas: {0}")]
    Io(String),
}

pub(crate) fn pdf(error: lopdf::Error) -> Error {
    Error::Pdf(error.to_string())
}
