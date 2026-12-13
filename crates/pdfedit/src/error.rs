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
    #[error("PDF: {0}")]
    Pdf(String),
}

pub(crate) fn pdf(error: lopdf::Error) -> Error {
    Error::Pdf(error.to_string())
}
