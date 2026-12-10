use pdfium_render::prelude::{PdfPage, PdfRenderConfig};

use crate::error::Error;

pub struct PageBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub(crate) fn render_page(page: &PdfPage, width: u32) -> Result<PageBitmap, Error> {
    // Teks LCD (subpiksel) membuat huruf kecil tajam di layar.
    let config = PdfRenderConfig::new()
        .set_target_width(width as i32)
        .render_annotations(true)
        .use_lcd_text_rendering(true)
        .set_text_smoothing(true)
        .set_image_smoothing(true)
        .set_path_smoothing(true);
    let bitmap = page.render_with_config(&config)?;
    Ok(PageBitmap {
        width: bitmap.width() as u32,
        height: bitmap.height() as u32,
        rgba: bitmap.as_rgba_bytes(),
    })
}
