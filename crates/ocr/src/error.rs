use std::fmt::Display;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("OCR pack belum lengkap: {0}")]
    Missing(String),
    #[error("model: {0}")]
    Model(String),
    #[error("berkas: {0}")]
    Io(#[from] std::io::Error),
    #[error("gambar halaman tidak tersedia atau tidak valid")]
    BadScan,
    #[error("unduhan: {0}")]
    Download(String),
}

impl Error {
    pub(crate) fn model(e: impl Display) -> Self {
        Self::Model(e.to_string())
    }
}
