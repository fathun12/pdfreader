use annot::Art;
use serde::{Deserialize, Serialize};

use super::Signature;
use crate::config;

const FILE: &str = "signatures.json";
const LEGACY: &str = "signature.json";
pub const MAX: usize = 2;

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub art: Art,
    pub size: [f32; 2],
}

/// Tanda tangan tersimpan. File lama (satu tanda tangan) jadi slot pertama.
pub fn load() -> Vec<Saved> {
    if let Some(list) = config::read::<Vec<Saved>>(FILE) {
        return list.into_iter().take(MAX).collect();
    }
    config::read::<Signature>(LEGACY)
        .map(|s| {
            let (art, size) = s.into_art();
            vec![Saved { art, size }]
        })
        .unwrap_or_default()
}

pub fn save(list: &[Saved]) {
    config::write(FILE, &list.to_vec());
}
