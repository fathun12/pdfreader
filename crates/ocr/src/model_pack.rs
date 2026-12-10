use std::path::{Path, PathBuf};

use crate::error::Error;

const FILES: [&str; 6] = [
    "onnxruntime.dll",
    "models/det_v6_small.onnx",
    "models/rec_latin.onnx",
    "models/rec_latin_dict.txt",
    "models/rec_arabic.onnx",
    "models/rec_arabic_dict.txt",
];

/// Folder berisi onnxruntime.dll dan model.
pub struct Pack {
    root: PathBuf,
}

impl Pack {
    /// Dicari di samping exe, di folder unduhan, lalu di `vendor`.
    pub fn find() -> Result<Self, Error> {
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        let vendor = PathBuf::from("vendor");
        let complete = beside_exe
            .into_iter()
            .chain([local_dir(), vendor])
            .find(|dir| missing(dir).is_empty());
        match complete {
            Some(root) => Ok(Self { root }),
            None => Err(Error::Missing(missing(&local_dir()).join(", "))),
        }
    }

    pub(crate) fn dll(&self) -> PathBuf {
        self.root.join("onnxruntime.dll")
    }

    pub(crate) fn model(&self, name: &str) -> PathBuf {
        self.root.join("models").join(name)
    }
}

/// Tempat OCR pack hasil unduhan.
pub(crate) fn local_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("pdfreader").join("pack")
}

pub(crate) fn missing(dir: &Path) -> Vec<&'static str> {
    FILES
        .into_iter()
        .filter(|f| !dir.join(f).is_file())
        .collect()
}
