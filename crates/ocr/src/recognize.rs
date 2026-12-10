use std::fs;
use std::path::Path;

use image::imageops::{crop_imm, resize, FilterType};
use image::RgbImage;
use ort::session::Session;
use ort::value::Tensor;

use crate::error::Error;
use crate::input::to_chw;

const HEIGHT: u32 = 48;

pub(crate) struct Recognizer {
    session: Session,
    dict: Vec<String>,
}

impl Recognizer {
    pub fn new(session: Session, dict: &Path) -> Result<Self, Error> {
        let dict = fs::read_to_string(dict)?
            .lines()
            .map(String::from)
            .collect();
        Ok(Self { session, dict })
    }

    /// Teks satu baris dalam urutan visual.
    pub fn read(&mut self, image: &RgbImage, [x0, y0, x1, y1]: [u32; 4]) -> Result<String, Error> {
        let crop = crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image();
        let ratio = crop.width() as f32 / crop.height() as f32;
        let width = ((HEIGHT as f32 * ratio).ceil() as u32).clamp(16, 2400);
        let line = resize(&crop, width, HEIGHT, FilterType::Triangle);
        let data = to_chw(&line, [0.5; 3], [0.5; 3]);
        let input = Tensor::from_array(([1usize, 3, HEIGHT as usize, width as usize], data))
            .map_err(Error::model)?;
        let outputs = self
            .session
            .run(ort::inputs!["x" => input])
            .map_err(Error::model)?;
        let (shape, probs) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(Error::model)?;
        let text = decode(probs, (shape[2] as usize).max(1), &self.dict);
        Ok(text)
    }
}

// CTC: kelas 0 = kosong, kelas berulang digabung, kelas di luar kamus = spasi.
fn decode(probs: &[f32], classes: usize, dict: &[String]) -> String {
    let offset = usize::from(classes != dict.len());
    let (mut text, mut last) = (String::new(), 0);
    for row in probs.chunks(classes) {
        let best = row
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(i, _)| i);
        if best != 0 && best != last {
            text.push_str(dict.get(best - offset).map_or(" ", String::as_str));
        }
        last = best;
    }
    text
}
