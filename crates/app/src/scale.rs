//! Skala tampilan: skala Windows dikali pembesaran bawaan aplikasi. Slint membaca
//! SLINT_SCALE_FACTOR saat jendela dibuat dan memakainya sebagai pengganti skala sistem,
//! jadi nilainya harus sudah memuat skala Windows.

use std::env;

const ENV: &str = "SLINT_SCALE_FACTOR";
const ZOOM: f32 = 1.15;
const BASE_DPI: f32 = 96.0;

#[link(name = "user32")]
extern "system" {
    fn GetDpiForSystem() -> u32;
}

/// Dipanggil sekali di awal main, sebelum jendela dibuat. Variabel yang sudah diisi dari
/// luar (untuk uji) tidak ditimpa.
pub fn apply() {
    if env::var_os(ENV).is_some() {
        return;
    }
    // SAFETY: fungsi tanpa argumen dan tidak menyentuh memori kita.
    let dpi = unsafe { GetDpiForSystem() };
    let windows = if dpi == 0 { 1.0 } else { dpi as f32 / BASE_DPI };
    env::set_var(ENV, format!("{:.3}", windows * ZOOM));
}
