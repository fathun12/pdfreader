use image::RgbImage;

/// Gambar ke tensor [3, tinggi, lebar] berurutan BGR, seperti model PaddleOCR.
pub(crate) fn to_chw(image: &RgbImage, mean: [f32; 3], std: [f32; 3]) -> Vec<f32> {
    let mut data = Vec::with_capacity((image.width() * image.height() * 3) as usize);
    for (k, channel) in [2usize, 1, 0].into_iter().enumerate() {
        data.extend(
            image
                .pixels()
                .map(|p| (f32::from(p[channel]) / 255.0 - mean[k]) / std[k]),
        );
    }
    data
}
