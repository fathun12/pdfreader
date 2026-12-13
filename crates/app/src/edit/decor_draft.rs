use pdfedit::{Band, ColorRgba, DecorMap, PageDecor, Watermark};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct BandLook {
    texts: [String; 3],
    font: String,
    size: f32,
    color: [u8; 3],
    margin: f32,
    start: u32,
}

#[derive(Serialize, Deserialize)]
struct MarkLook {
    text: String,
    font: String,
    size: f32,
    color: [u8; 3],
    opacity: f32,
    angle: f32,
}

#[derive(Serialize, Deserialize)]
pub(super) struct PageLook {
    page: usize,
    header: Option<BandLook>,
    footer: Option<BandLook>,
    watermark: Option<MarkLook>,
    background: Option<[u8; 3]>,
    #[serde(default)]
    crop: Option<[f32; 4]>,
}

fn parts(c: ColorRgba) -> [u8; 3] {
    [c.r, c.g, c.b]
}

fn color([r, g, b]: [u8; 3]) -> ColorRgba {
    ColorRgba { r, g, b, a: 255 }
}

fn band_look(b: &Band) -> BandLook {
    BandLook {
        texts: [b.left.clone(), b.center.clone(), b.right.clone()],
        font: b.font.clone(),
        size: b.size,
        color: parts(b.color),
        margin: b.margin,
        start: b.start,
    }
}

fn band(look: BandLook) -> Band {
    let [left, center, right] = look.texts;
    Band {
        left,
        center,
        right,
        font: look.font,
        size: look.size,
        color: color(look.color),
        margin: look.margin,
        start: look.start,
    }
}

pub(super) fn pack(map: &DecorMap) -> Vec<PageLook> {
    map.iter()
        .map(|(&page, d)| PageLook {
            page,
            header: d.header.as_ref().map(band_look),
            footer: d.footer.as_ref().map(band_look),
            watermark: d.watermark.as_ref().map(|m| MarkLook {
                text: m.text.clone(),
                font: m.font.clone(),
                size: m.size,
                color: parts(m.color),
                opacity: m.opacity,
                angle: m.angle,
            }),
            background: d.background.map(parts),
            crop: d.crop,
        })
        .collect()
}

pub(super) fn unpack(list: Vec<PageLook>) -> DecorMap {
    list.into_iter()
        .map(|look| {
            let decor = PageDecor {
                header: look.header.map(band),
                footer: look.footer.map(band),
                watermark: look.watermark.map(|m| Watermark {
                    text: m.text,
                    font: m.font,
                    size: m.size,
                    color: color(m.color),
                    opacity: m.opacity,
                    angle: m.angle,
                }),
                background: look.background.map(color),
                crop: look.crop,
            };
            (look.page, decor)
        })
        .collect()
}
