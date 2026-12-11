use pdfium_render::prelude::{PdfBitmap, PdfBitmapFormat, PdfPage, PdfRenderConfig};

use crate::error::Error;

pub struct PageBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Satu permintaan render: halaman utuh, atau satu strip (y, tinggi) dalam piksel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Task {
    pub page: i32,
    pub width: u32,
    pub strip: Option<(u32, u32)>,
}

impl Task {
    pub fn page(page: i32, width: u32) -> Self {
        Self {
            page,
            width,
            strip: None,
        }
    }

    pub fn strip(page: i32, width: u32, y: u32, height: u32) -> Self {
        Self {
            page,
            width,
            strip: Some((y, height)),
        }
    }
}

/// Tinggi halaman penuh dalam piksel bila lebarnya `width`. Dipakai render dan
/// tata letak strip supaya keduanya selalu sama.
pub fn full_height(width: u32, page_w: f32, page_h: f32) -> u32 {
    (width as f32 * page_h / page_w.max(1.0)).round().max(1.0) as u32
}

// Teks LCD (subpiksel) membuat huruf kecil tajam di layar.
fn config() -> PdfRenderConfig {
    PdfRenderConfig::new()
        .render_annotations(true)
        .use_lcd_text_rendering(true)
        .set_text_smoothing(true)
        .set_image_smoothing(true)
        .set_path_smoothing(true)
}

fn finish(bitmap: &PdfBitmap) -> PageBitmap {
    PageBitmap {
        width: bitmap.width() as u32,
        height: bitmap.height() as u32,
        rgba: bitmap.as_rgba_bytes(),
    }
}

pub(crate) fn render_page(page: &PdfPage, width: u32) -> Result<PageBitmap, Error> {
    let bitmap = page.render_with_config(&config().set_target_width(width as i32))?;
    Ok(finish(&bitmap))
}

/// Satu strip: bitmap seukuran strip, halaman penuh digeser ke atas sejauh `y`.
pub(crate) fn render_strip(
    page: &PdfPage,
    width: u32,
    y: u32,
    height: u32,
) -> Result<PageBitmap, Error> {
    let full = full_height(width, page.width().value, page.height().value);
    let config = config()
        .set_fixed_size(width as i32, full as i32)
        .set_origin(0, -(y as i32));
    let mut bitmap = PdfBitmap::empty(width as i32, height.max(1) as i32, PdfBitmapFormat::BGRA)?;
    page.render_into_bitmap_with_config(&mut bitmap, &config)?;
    Ok(finish(&bitmap))
}
