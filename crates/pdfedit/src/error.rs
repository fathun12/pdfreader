#[derive(Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("halaman {0} belum dibaca")]
    NoPage(usize),
    #[error("objek tidak ditemukan")]
    Missing,
    #[error("objek ini bukan teks")]
    NotText,
}
