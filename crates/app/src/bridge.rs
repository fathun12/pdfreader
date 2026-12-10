use engine::PageBitmap;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::Pixmap;

pub fn to_image(bitmap: &PageBitmap) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &bitmap.rgba,
        bitmap.width,
        bitmap.height,
    ))
}

/// Pixmap halaman selalu opak, jadi premultiplied sama dengan biasa.
pub fn from_pixmap(pixmap: &Pixmap) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        pixmap.data(),
        pixmap.width(),
        pixmap.height(),
    ))
}
