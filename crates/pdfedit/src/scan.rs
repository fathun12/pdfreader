use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use ttf_parser::Face;

use crate::bridge::PageSource;
use crate::coords::{Frame, PX_PER_PT};
use crate::diff::fresh_state;
use crate::error::{pdf, Error};
use crate::matrix::Matrix;
use crate::model::{
    ColorRgba, FontStatus, Id, ObjectKind, PageObject, PdfPageModel, RectPt, SourceOp, Span,
    TextBlock, TextStyle,
};
use crate::obj::key;
use crate::patch::references;
use crate::read::{frame_of, PdfFile};

const SCAN: usize = usize::MAX;
const BASE: u32 = 1_000_000;
const MAX_PIXELS: i64 = 40_000_000;

/// Satu baris hasil OCR: x, y, lebar, tinggi dalam point, asal kiri-atas halaman tampil.
pub struct ScanLine {
    pub text: String,
    pub rect: [f32; 4],
}

/// Gambar scan yang sudah dirender 1:1.
pub struct ScanShot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// PDF berisi gambar scan saja, untuk didekode pdfium pada ukuran aslinya.
pub struct ScanProbe {
    pub pdf: Vec<u8>,
    pub width: u32,
    page: ObjectId,
    image: ObjectId,
    matrix: Matrix,
}

struct Mask {
    id: Id,
    area: [usize; 4],
    paper: [u8; 3],
}

pub(crate) struct ScanPage {
    page: ObjectId,
    image: ObjectId,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    masks: Vec<Mask>,
    pub(crate) objects: Vec<PageObject>,
}

pub(crate) type Patched = Option<(ObjectId, Vec<Id>, Stream)>;

pub fn is_scan_id(id: Id) -> bool {
    id.0 >= BASE
}

pub(crate) fn is_scan(object: &PageObject) -> bool {
    object.source.first().is_some_and(|s| s.index == SCAN)
}

fn locked(message: &str) -> Error {
    Error::Locked(message.into())
}

fn largest(model: &PdfPageModel) -> Option<(&PageObject, u32)> {
    let (w, h) = model.frame.view_size();
    let area = |o: &PageObject| o.bounds.w * o.bounds.h;
    model
        .objects
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Image(i) if i.key != 0 => Some((o, i.key)),
            _ => None,
        })
        .filter(|(o, _)| area(o) >= w * h * 0.5)
        .max_by(|a, b| area(a.0).total_cmp(&area(b.0)))
}

struct Grid {
    m: Matrix,
    w: usize,
    h: usize,
}

impl Grid {
    fn col(&self, x: f32) -> usize {
        let v = (x - self.m[4]) / self.m[0] * self.w as f32;
        v.round().clamp(0.0, self.w as f32) as usize
    }

    fn row(&self, y: f32) -> usize {
        let v = (1.0 - (y - self.m[5]) / self.m[3]) * self.h as f32;
        v.round().clamp(0.0, self.h as f32) as usize
    }

    fn x(&self, col: usize) -> f32 {
        self.m[4] + self.m[0] * col as f32 / self.w as f32
    }

    fn y(&self, row: usize) -> f32 {
        self.m[5] + self.m[3] * (1.0 - row as f32 / self.h as f32)
    }
}

struct Ink {
    left: usize,
    right: usize,
    top: usize,
    base: usize,
    color: [u8; 3],
    paper: [u8; 3],
}

struct Found {
    text: String,
    area: [usize; 4],
    ink: Ink,
}

fn lum(p: &[u8]) -> u8 {
    ((u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10) as u8
}

fn average(sum: [u64; 3], count: u64, empty: u8) -> [u8; 3] {
    if count == 0 {
        return [empty; 3];
    }
    sum.map(|v| (v / count) as u8)
}

fn analyze(rgba: &[u8], width: usize, [x0, y0, x1, y1]: [usize; 4]) -> Option<Ink> {
    let at = |x: usize, y: usize| &rgba[(y * width + x) * 4..][..3];
    let mut levels: Vec<u8> = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| lum(at(x, y))))
        .collect();
    levels.sort_unstable();
    let cut = levels.get(levels.len() * 3 / 4)?.saturating_sub(60);
    let mut rows = vec![0usize; y1 - y0];
    let (mut left, mut right) = (x1, x0);
    let (mut dark, mut light) = ([0u64; 3], [0u64; 3]);
    let (mut darks, mut lights) = (0u64, 0u64);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = at(x, y);
            let ink = lum(p) < cut;
            let sum = if ink { &mut dark } else { &mut light };
            for (total, &v) in sum.iter_mut().zip(p) {
                *total += u64::from(v);
            }
            if ink {
                darks += 1;
                rows[y - y0] += 1;
                (left, right) = (left.min(x), right.max(x));
            } else {
                lights += 1;
            }
        }
    }
    let peak = *rows.iter().max()?;
    if peak < 2 || darks < 8 {
        return None;
    }
    Some(Ink {
        left,
        right,
        top: y0 + rows.iter().position(|&n| n >= 2)?,
        base: y0 + rows.iter().rposition(|&n| n * 4 >= peak)?,
        color: average(dark, darks, 0),
        paper: average(light, lights, 255),
    })
}

/// Kotak baris yang bertumpuk dibagi di tengah supaya huruf baris tetangga tidak ikut terhapus.
fn separate(areas: &mut [[usize; 4]]) {
    for i in 0..areas.len() {
        for j in 0..areas.len() {
            let (a, b) = (areas[i], areas[j]);
            let above = a[1] + a[3] < b[1] + b[3];
            if above && a[0] < b[2] && b[0] < a[2] && a[3] > b[1] {
                let middle = (a[3] + b[1]) / 2;
                areas[i][3] = middle;
                areas[j][1] = middle;
            }
        }
    }
}

fn detect(
    grid: &Grid,
    rgba: &[u8],
    frame: Frame,
    lines: &[ScanLine],
    taken: &[RectPt],
) -> Vec<Found> {
    let mut texts = Vec::new();
    let mut areas = Vec::new();
    for line in lines {
        let r = frame.rect_from_px(line.rect.map(|v| v * PX_PER_PT), 1.0);
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let covered = taken
            .iter()
            .any(|t| cx >= t.x && cx <= t.x + t.w && cy >= t.y && cy <= t.y + t.h);
        let area = [
            grid.col(r.x),
            grid.row(r.y + r.h),
            grid.col(r.x + r.w),
            grid.row(r.y),
        ];
        if !covered && area[2] > area[0] && area[3] > area[1] {
            texts.push(line.text.trim().to_string());
            areas.push(area);
        }
    }
    separate(&mut areas);
    texts
        .into_iter()
        .zip(areas)
        .filter(|(text, area)| !text.is_empty() && area[3] > area[1])
        .filter_map(|(text, area)| {
            let ink = analyze(rgba, grid.w, area)?;
            Some(Found { text, area, ink })
        })
        .collect()
}

fn natural(face: &Face, text: &str) -> f32 {
    let units: f32 = text
        .chars()
        .filter_map(|c| face.glyph_hor_advance(face.glyph_index(c)?))
        .map(f32::from)
        .sum();
    units / f32::from(face.units_per_em())
}

fn compose(grid: &Grid, face: &Face, family: &str, found: &[Found]) -> Vec<PageObject> {
    let spots: Vec<(f32, f32, f32)> = found
        .iter()
        .map(|f| {
            let base = grid.y(f.ink.base + 1);
            (grid.x(f.ink.left), grid.x(f.ink.right + 1), base)
        })
        .collect();
    found
        .iter()
        .zip(&spots)
        .zip(BASE..)
        .map(|((f, &(left, right, baseline)), id)| {
            let wide = right - left;
            let tall = grid.y(f.ink.top) - baseline;
            let by_height = (tall / 0.72).clamp(4.0, 144.0);
            let em = natural(face, &f.text).max(0.1);
            let size = (wide / em)
                .clamp(by_height * 0.8, by_height * 1.4)
                .clamp(4.0, 144.0);
            let size = (size * 10.0).round() / 10.0;
            let [r, g, b] = f.ink.color;
            let mut style = TextStyle::new(family, size);
            style.color = ColorRgba { r, g, b, a: 255 };
            style.horizontal_scale = (wide / (em * size) * 100.0).clamp(80.0, 125.0).round();
            let mut edge = spots
                .iter()
                .filter(|s| (s.0 - left).abs() < 30.0)
                .fold(right, |m, s| m.max(s.1));
            let next = spots
                .iter()
                .filter(|s| (s.2 - baseline).abs() < size * 0.7 && s.0 > right)
                .fold(f32::MAX, |m, s| m.min(s.0));
            edge = edge.min(next - 2.0).max(right);
            let len = f.text.chars().count();
            PageObject {
                id: Id(id),
                bounds: RectPt {
                    x: left,
                    y: baseline - size * 0.3,
                    w: edge - left + size,
                    h: size * 1.2,
                },
                rotation_deg: 0.0,
                matrix: [1.0, 0.0, 0.0, 1.0, left, baseline],
                source: vec![SourceOp {
                    form: None,
                    index: SCAN,
                    state: fresh_state(),
                    key: None,
                }],
                kind: ObjectKind::Text(TextBlock {
                    content: f.text.clone(),
                    style: style.clone(),
                    font: FontStatus::Installed,
                    spans: vec![Span {
                        len,
                        style,
                        font: FontStatus::Installed,
                    }],
                }),
            }
        })
        .collect()
}

impl ScanPage {
    fn encode(&self, gone: &[Id]) -> Result<Stream, Error> {
        let mut rgba = self.rgba.clone();
        for mask in self.masks.iter().filter(|m| gone.contains(&m.id)) {
            let [x0, y0, x1, y1] = mask.area;
            for y in y0..y1 {
                let row = &mut rgba[(y * self.width + x0) * 4..(y * self.width + x1) * 4];
                for p in row.as_chunks_mut::<4>().0 {
                    p[..3].copy_from_slice(&mask.paper);
                }
            }
        }
        let pixels = rgba.as_chunks::<4>().0;
        let gray = pixels.iter().all(|p| p[0] == p[1] && p[1] == p[2]);
        let binary = gray && pixels.iter().all(|p| p[0] < 8 || p[0] > 247);
        let data: Vec<u8> = if binary {
            rgba.chunks(self.width * 4)
                .flat_map(|row| {
                    row.as_chunks::<4>().0.chunks(8).map(|eight| {
                        eight
                            .iter()
                            .enumerate()
                            .fold(0u8, |byte, (i, p)| byte | (u8::from(p[0] > 127) << (7 - i)))
                    })
                })
                .collect()
        } else if gray {
            pixels.iter().map(|p| p[0]).collect()
        } else {
            pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()
        };
        let space = if gray { "DeviceGray" } else { "DeviceRGB" };
        let dict = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => self.width as i64,
            "Height" => self.height as i64,
            "ColorSpace" => space,
            "BitsPerComponent" => if binary { 1 } else { 8 },
        };
        let mut stream = Stream::new(dict, data);
        stream.compress().map_err(pdf)?;
        Ok(stream)
    }
}

pub(crate) fn erase(
    scan: &ScanPage,
    doc: &mut Document,
    original: &PdfPageModel,
    edited: &PdfPageModel,
    force: Option<Id>,
    cache: &mut Patched,
) -> Result<(), Error> {
    let gone: Vec<Id> = original
        .objects
        .iter()
        .filter(|o| is_scan(o))
        .filter(|old| {
            let new = edited.objects.iter().find(|o| o.id == old.id);
            force == Some(old.id) || new != Some(*old)
        })
        .map(|o| o.id)
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    let hit = cache
        .as_ref()
        .filter(|(page, ids, _)| *page == scan.page && *ids == gone)
        .map(|(_, _, stream)| stream.clone());
    let stream = match hit {
        Some(stream) => stream,
        None => {
            let stream = scan.encode(&gone)?;
            *cache = Some((scan.page, gone, stream.clone()));
            stream
        }
    };
    doc.objects.insert(scan.image, Object::Stream(stream));
    if let Ok(Object::Dictionary(page)) = doc.get_object_mut(scan.page) {
        page.remove(b"Thumb");
    }
    Ok(())
}

impl PdfFile {
    pub fn has_scan(&self, index: usize) -> bool {
        self.scans.contains_key(&index)
    }

    pub fn clear_scans(&mut self) {
        self.scans.clear();
    }

    /// Halaman bergambar besar yang teksnya belum ada, atau hanya teks tulisan aplikasi.
    pub fn scan_candidate(&self, model: &PdfPageModel) -> bool {
        let marked = model
            .objects
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Text(_)))
            .all(|o| o.source.iter().all(|s| s.key.is_some()));
        !self.has_scan(model.page_index) && marked && largest(model).is_some()
    }

    pub fn scan_probe(&self, index: usize) -> Result<ScanProbe, Error> {
        let page = self.page_id(index)?;
        if frame_of(&self.doc, page).rotate() != 0 {
            return Err(locked("teks scan di halaman terputar belum bisa diedit"));
        }
        if self.hidden_text(page)? {
            return Err(locked(
                "halaman ini sudah punya lapisan teks tersembunyi: teks scan belum bisa diedit",
            ));
        }
        let model = self.page(index)?;
        let (object, number) =
            largest(&model).ok_or_else(|| locked("halaman ini bukan satu gambar scan utuh"))?;
        let [a, b, c, d, ..] = object.matrix;
        if a <= 0.0 || d <= 0.0 || b.abs() > 1e-3 || c.abs() > 1e-3 {
            return Err(locked("gambar scan diputar atau dicerminkan"));
        }
        let (&image, value) = self
            .doc
            .objects
            .range((number, 0)..=(number, u16::MAX))
            .next()
            .ok_or(Error::Missing)?;
        let dict = &value.as_stream().map_err(pdf)?.dict;
        let stencil = key(&self.doc, dict, b"ImageMask").and_then(|o| o.as_bool().ok());
        if stencil == Some(true) || dict.get(b"SMask").is_ok() || dict.get(b"Mask").is_ok() {
            return Err(locked("gambar scan bertopeng belum bisa diedit"));
        }
        if references(&self.doc, image) > 1 {
            return Err(locked("gambar scan dipakai di beberapa tempat"));
        }
        let side = |name: &[u8]| key(&self.doc, dict, name).and_then(|o| o.as_i64().ok());
        let (w, h) = side(b"Width")
            .zip(side(b"Height"))
            .filter(|&(w, h)| w > 0 && h > 0 && w.saturating_mul(h) <= MAX_PIXELS)
            .ok_or_else(|| locked("ukuran gambar scan tidak didukung"))?;
        let mut out = crate::preview::single(&self.doc, page)?;
        let body = format!("q {w} 0 0 {h} 0 0 cm /PRScan Do Q").into_bytes();
        let content = out.add_object(Stream::new(dictionary! {}, body));
        match out.get_object_mut(page).map_err(pdf)? {
            Object::Dictionary(d) => {
                let size = [0, 0, w, h].map(Object::Integer).to_vec();
                d.set("MediaBox", Object::Array(size));
                d.remove(b"CropBox");
                d.remove(b"Rotate");
                let images = dictionary! { "PRScan" => image };
                d.set("Resources", dictionary! { "XObject" => images });
                d.set("Contents", content);
            }
            _ => return Err(Error::Unsupported("objek bukan halaman".into())),
        }
        let mut bytes = Vec::new();
        out.save_to(&mut bytes)
            .map_err(|e| Error::Io(e.to_string()))?;
        Ok(ScanProbe {
            pdf: bytes,
            width: u32::try_from(w).map_err(|_| Error::Missing)?,
            page,
            image,
            matrix: object.matrix,
        })
    }

    pub fn set_scan(
        &mut self,
        index: usize,
        probe: ScanProbe,
        shot: ScanShot,
        lines: &[ScanLine],
        font: &str,
    ) -> Result<Vec<PageObject>, Error> {
        let (w, h) = (shot.width as usize, shot.height as usize);
        if w == 0 || h == 0 || shot.rgba.len() != w * h * 4 {
            return Err(Error::Pdf("gambar scan tidak terbaca".into()));
        }
        let family = self
            .fonts
            .pick(font, false, false)
            .or_else(|| self.fonts.pick("Arial", false, false))
            .map(String::from)
            .ok_or_else(|| locked("font untuk teks scan tidak terpasang"))?;
        let file = self
            .fonts
            .file(&family)
            .ok_or_else(|| locked("berkas font untuk teks scan tidak ditemukan"))?;
        let data = std::fs::read(&file.path).map_err(|e| Error::Io(e.to_string()))?;
        let face = Face::parse(&data, file.index).map_err(|e| Error::Font(e.to_string()))?;
        let taken: Vec<RectPt> = self
            .page(index)?
            .objects
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Text(_)))
            .map(|o| o.bounds)
            .collect();
        let grid = Grid {
            m: probe.matrix,
            w,
            h,
        };
        let frame = frame_of(&self.doc, probe.page);
        let found = detect(&grid, &shot.rgba, frame, lines, &taken);
        let objects = compose(&grid, &face, &family, &found);
        let masks = found
            .iter()
            .zip(&objects)
            .map(|(f, o)| Mask {
                id: o.id,
                area: f.area,
                paper: f.ink.paper,
            })
            .collect();
        self.scans.insert(
            index,
            ScanPage {
                page: probe.page,
                image: probe.image,
                width: w,
                height: h,
                rgba: shot.rgba,
                masks,
                objects: objects.clone(),
            },
        );
        Ok(objects)
    }
}
