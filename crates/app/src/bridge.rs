use engine::PageBitmap;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

pub fn to_image(bitmap: &PageBitmap) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &bitmap.rgba,
        bitmap.width,
        bitmap.height,
    ))
}
