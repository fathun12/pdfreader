#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("PDF: {0}")]
    Pdf(#[from] lopdf::Error),
    #[error("berkas: {0}")]
    Io(#[from] std::io::Error),
    #[error("PDF terenkripsi, anotasi tidak bisa disimpan")]
    Encrypted,
}
