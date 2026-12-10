use std::collections::hash_map::Entry;
use std::collections::HashMap;

use image::RgbImage;
use ort::session::Session;

use crate::error::Error;
use crate::model_pack::Pack;
use crate::recognize::Recognizer;
use crate::{bidi, detect, layout, Lang, Line, Page, Scan};

/// Model dimuat saat pertama dipakai.
pub(crate) struct Models<F> {
    open: F,
    detector: Option<Session>,
    recognizers: HashMap<Lang, Recognizer>,
}

impl<F: Fn(&str) -> Result<Session, Error>> Models<F> {
    pub fn new(open: F) -> Self {
        Self {
            open,
            detector: None,
            recognizers: HashMap::new(),
        }
    }

    pub fn read(&mut self, pack: &Pack, scan: &Scan, lang: Lang) -> Result<Page, Error> {
        let image = rgb(scan)?;
        let detector = match &mut self.detector {
            Some(session) => session,
            slot => slot.insert((self.open)("det_v6_small.onnx")?),
        };
        let recognizer = match self.recognizers.entry(lang) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => {
                let session = (self.open)(&format!("rec_{}.onnx", lang.id()))?;
                let dict = pack.model(&format!("rec_{}_dict.txt", lang.id()));
                slot.insert(Recognizer::new(session, &dict)?)
            }
        };
        let rtl = lang == Lang::Arabic;
        // Nilai dari spike: kotak Arab yang terlalu lebar saling menimpa.
        let unclip = if rtl { 0.4 } else { 1.5 };
        let boxes = layout::order(detect::detect(detector, &image, unclip)?, rtl);

        let mut lines = Vec::new();
        for b in boxes {
            let [x0, y0, x1, y1] = b;
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let mut text = recognizer.read(&image, b)?;
            if rtl {
                text = bidi::to_logical(&text);
            }
            if text.trim().is_empty() {
                continue;
            }
            let rect = [x0, y0, x1 - x0, y1 - y0].map(|v| v as f32 / scan.scale);
            lines.push(Line { text, rect });
        }
        Ok(Page { lines })
    }
}

fn rgb(scan: &Scan) -> Result<RgbImage, Error> {
    if scan.rgba.len() != scan.width as usize * scan.height as usize * 4 {
        return Err(Error::BadScan);
    }
    let data = scan
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, _]| [r, g, b])
        .collect();
    RgbImage::from_raw(scan.width, scan.height, data).ok_or(Error::BadScan)
}
