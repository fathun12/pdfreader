use pdfium_render::prelude::{PdfiumError, PdfiumInternalError};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("pdfium.dll tidak ditemukan")]
    LibraryNotFound,
    #[error("PDF ini dilindungi password")]
    Encrypted,
    #[error("{0}")]
    Pdfium(PdfiumError),
}

impl From<PdfiumError> for Error {
    fn from(e: PdfiumError) -> Self {
        match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                Self::Encrypted
            }
            other => Self::Pdfium(other),
        }
    }
}
