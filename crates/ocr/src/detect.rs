use image::imageops::{resize, FilterType};
use image::RgbImage;
use ort::session::Session;
use ort::value::Tensor;

use crate::error::Error;
use crate::input::to_chw;

const SIDE: f32 = 1536.0;
const THRESHOLD: f32 = 0.3;
const MIN_SCORE: f32 = 0.6;
const MIN_PIXELS: usize = 10;
const MIN_HEIGHT: usize = 4;

/// Kotak baris teks [x0, y0, x1, y1] dalam piksel gambar.
pub(crate) fn detect(
    session: &mut Session,
    image: &RgbImage,
    unclip: f32,
) -> Result<Vec<[u32; 4]>, Error> {
    let (w, h) = image.dimensions();
    let shrink = (SIDE / w.max(h) as f32).min(1.0);
    let fit = |v: u32| ((v as f32 * shrink / 32.0).round().max(1.0) as u32) * 32;
    let (nw, nh) = (fit(w), fit(h));
    let small = resize(image, nw, nh, FilterType::Triangle);
    let data = to_chw(&small, [0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let input =
        Tensor::from_array(([1usize, 3, nh as usize, nw as usize], data)).map_err(Error::model)?;
    let outputs = session
        .run(ort::inputs!["x" => input])
        .map_err(Error::model)?;
    let (_, prob) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(Error::model)?;
    let scale = (w as f32 / nw as f32, h as f32 / nh as f32);
    let boxes = blobs(prob, nw as usize, nh as usize)
        .into_iter()
        .map(|blob| grow(blob, unclip, scale, (w, h)))
        .collect();
    Ok(boxes)
}

// Daerah tersambung di peta probabilitas, sebagai [x0, y0, x1, y1] inklusif.
fn blobs(prob: &[f32], w: usize, h: usize) -> Vec<[usize; 4]> {
    if prob.len() < w * h {
        return Vec::new();
    }
    let mut seen = vec![false; w * h];
    let mut found = Vec::new();
    for start in 0..w * h {
        if seen[start] || prob[start] <= THRESHOLD {
            continue;
        }
        let mut bounds = [w, h, 0, 0];
        let (mut count, mut sum) = (0usize, 0.0f32);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            let [x0, y0, x1, y1] = bounds;
            bounds = [x0.min(x), y0.min(y), x1.max(x), y1.max(y)];
            count += 1;
            sum += prob[i];
            let near = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then_some(i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then_some(i + w),
            ];
            for j in near.into_iter().flatten() {
                if !seen[j] && prob[j] > THRESHOLD {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let tall = bounds[3] - bounds[1] + 1 >= MIN_HEIGHT;
        if tall && count >= MIN_PIXELS && sum / count as f32 >= MIN_SCORE {
            found.push(bounds);
        }
    }
    found
}

// Detektor DB menghasilkan kotak yang menyusut; dilebarkan lagi sebesar `unclip`.
fn grow(
    [x0, y0, x1, y1]: [usize; 4],
    unclip: f32,
    (fx, fy): (f32, f32),
    (w, h): (u32, u32),
) -> [u32; 4] {
    let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
    let d = bw * bh * unclip / (2.0 * (bw + bh));
    [
        ((x0 as f32 - d) * fx).max(0.0) as u32,
        ((y0 as f32 - d) * fy).max(0.0) as u32,
        (((x1 + 1) as f32 + d) * fx).min(w as f32) as u32,
        (((y1 + 1) as f32 + d) * fy).min(h as f32) as u32,
    ]
}
