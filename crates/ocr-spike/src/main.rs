use engine::Engine;
use image::{
    imageops::{crop_imm, resize, FilterType},
    RgbImage,
};
use ort::{session::Session, value::Tensor};
use std::{error::Error, fs, path::Path, time::Instant};

type Res<T> = Result<T, Box<dyn Error>>;

fn to_chw(img: &RgbImage, mean: [f32; 3], std: [f32; 3]) -> Vec<f32> {
    let mut v = Vec::with_capacity(img.pixels().len() * 3);
    for c in [2usize, 1, 0] {
        let k = 2 - c;
        v.extend(
            img.pixels()
                .map(|p| (p[c] as f32 / 255.0 - mean[k]) / std[k]),
        );
    }
    v
}

fn detect(det: &mut Session, img: &RgbImage, side: f32, unclip: f32) -> Res<Vec<[u32; 4]>> {
    let (w, h) = img.dimensions();
    let s = (side / w.max(h) as f32).min(1.0);
    let nw = ((w as f32 * s / 32.0).round().max(1.0) as u32) * 32;
    let nh = ((h as f32 * s / 32.0).round().max(1.0) as u32) * 32;
    let small = resize(img, nw, nh, FilterType::Triangle);
    let data = to_chw(&small, [0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let input = Tensor::from_array(([1usize, 3, nh as usize, nw as usize], data))?;
    let out = det.run(ort::inputs!["x" => input])?;
    let (_, prob) = out[0].try_extract_tensor::<f32>()?;

    let (nw, nh) = (nw as usize, nh as usize);
    let mut seen = vec![false; nw * nh];
    let mut boxes = Vec::new();
    for start in 0..nw * nh {
        if seen[start] || prob[start] <= 0.3 {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (nw, nh, 0, 0);
        let (mut n, mut sum) = (0usize, 0f32);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % nw, i / nw);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            n += 1;
            sum += prob[i];
            let near = [
                (x > 0, i.wrapping_sub(1)),
                (x + 1 < nw, i + 1),
                (y > 0, i.wrapping_sub(nw)),
                (y + 1 < nh, i + nw),
            ];
            for (ok, j) in near {
                if ok && !seen[j] && prob[j] > 0.3 {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        if n < 10 || sum / (n as f32) < 0.6 || bh < 4.0 {
            continue;
        }
        let d = bw * bh * unclip / (2.0 * (bw + bh));
        let (fx, fy) = (w as f32 / nw as f32, h as f32 / nh as f32);
        boxes.push([
            ((x0 as f32 - d) * fx).max(0.0) as u32,
            ((y0 as f32 - d) * fy).max(0.0) as u32,
            (((x1 + 1) as f32 + d) * fx).min(w as f32) as u32,
            (((y1 + 1) as f32 + d) * fy).min(h as f32) as u32,
        ]);
    }
    boxes.sort_by_key(|b| (b[1] / 20, b[0]));
    Ok(boxes)
}

fn recognize_split(
    rec: &mut Session,
    dict: &[String],
    img: &RgbImage,
    b: [u32; 4],
    max_w: f32,
) -> Res<String> {
    let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
    let parts = ((48.0 * bw as f32 / bh as f32) / max_w).ceil().max(1.0) as u32;
    let step = bw / parts;
    let mut text = String::new();
    for i in 0..parts {
        let x = b[0] + i * step;
        let w = if i + 1 == parts { b[2] - x } else { step };
        let piece = crop_imm(img, x, b[1], w, bh).to_image();
        text.push_str(&recognize_img(rec, dict, &piece)?);
    }
    Ok(text)
}

fn recognize_gaps(
    rec: &mut Session,
    dict: &[String],
    img: &RgbImage,
    b: [u32; 4],
    max_w: f32,
) -> Res<String> {
    let bh = b[3] - b[1];
    let max_src = ((max_w * bh as f32 / 48.0) as u32).max(16);
    let ink: Vec<u32> = (b[0]..b[2])
        .map(|x| {
            (b[1]..b[3])
                .filter(|&y| {
                    let p = img.get_pixel(x, y);
                    (p[0] as u32 + p[1] as u32 + p[2] as u32) < 384
                })
                .count() as u32
        })
        .collect();
    let mut xs = vec![b[0]];
    let mut start = b[0];
    while b[2] - start > max_src {
        let cut = (start + max_src / 2..=start + max_src)
            .min_by_key(|&x| ink[(x - b[0]) as usize])
            .unwrap_or(start + max_src);
        xs.push(cut);
        start = cut;
    }
    xs.push(b[2]);
    let mut text = String::new();
    for p in xs.windows(2) {
        let piece = crop_imm(img, p[0], b[1], p[1] - p[0], bh).to_image();
        text.push_str(&recognize_img(rec, dict, &piece)?);
    }
    Ok(text)
}

fn recognize(rec: &mut Session, dict: &[String], img: &RgbImage, b: [u32; 4]) -> Res<String> {
    let crop = crop_imm(img, b[0], b[1], b[2] - b[0], b[3] - b[1]).to_image();
    recognize_img(rec, dict, &crop)
}

fn recognize_img(rec: &mut Session, dict: &[String], crop: &RgbImage) -> Res<String> {
    let w = ((48.0 * crop.width() as f32 / crop.height() as f32).ceil() as u32).clamp(16, 2400);
    let data = to_chw(
        &resize(crop, w, 48, FilterType::Triangle),
        [0.5; 3],
        [0.5; 3],
    );
    let input = Tensor::from_array(([1usize, 3, 48, w as usize], data))?;
    let out = rec.run(ort::inputs!["x" => input])?;
    let (shape, probs) = out[0].try_extract_tensor::<f32>()?;
    let (t, c) = (shape[1] as usize, shape[2] as usize);

    let offset = usize::from(c != dict.len());
    let (mut text, mut last) = (String::new(), 0);
    for row in probs.chunks(c).take(t) {
        let k = (0..c)
            .max_by(|&a, &b| row[a].total_cmp(&row[b]))
            .unwrap_or(0);
        if k != 0 && k != last {
            text.push_str(dict.get(k - offset).map_or(" ", |s| s.as_str()));
        }
        last = k;
    }
    Ok(text)
}

fn to_logical(visual: &str) -> String {
    let keep = |c: char| c.is_ascii_alphanumeric() || " :*./%+-".contains(c);
    let mut parts: Vec<String> = Vec::new();
    let mut run = String::new();
    for c in visual.chars() {
        if keep(c) {
            run.push(c);
        } else {
            if !run.is_empty() {
                parts.push(std::mem::take(&mut run));
            }
            parts.push(c.to_string());
        }
    }
    if !run.is_empty() {
        parts.push(run);
    }
    parts.into_iter().rev().collect()
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().collect();
    let usage = "pakai: ocr-spike <pdf> <halaman> <latin|arabic> <det_mobile|det_v6_small>";
    let pdf = a.get(1).ok_or(usage)?;
    let page: i32 = a.get(2).ok_or(usage)?.parse()?;
    let lang = a.get(3).ok_or(usage)?;
    let det_name = a.get(4).ok_or(usage)?;

    let t_page = Instant::now();
    let engine = Engine::load()?;
    let doc = engine.open(Path::new(pdf))?;
    let bmp = doc.render(page - 1, 1600)?;
    let rgb: Vec<u8> = bmp
        .rgba
        .chunks(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let img = RgbImage::from_raw(bmp.width, bmp.height, rgb).ok_or("bitmap tidak valid")?;
    println!(
        "{pdf} hal {page}/{} -> {}x{} ({} ms render) | {lang} | {det_name}",
        doc.page_count(),
        img.width(),
        img.height(),
        t_page.elapsed().as_millis()
    );

    img.save(std::env::temp_dir().join("ocr-page.png"))?;
    let side: f32 = std::env::var("DET_SIDE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(960.0);
    let env = ort::init_from("vendor/onnxruntime.dll")?.build()?;
    let t_load = Instant::now();
    let mut det =
        Session::builder(&env)?.commit_from_file(format!("vendor/models/{det_name}.onnx"))?;
    let mut rec =
        Session::builder(&env)?.commit_from_file(format!("vendor/models/rec_{lang}.onnx"))?;
    let dict: Vec<String> = fs::read_to_string(format!("vendor/models/rec_{lang}_dict.txt"))?
        .lines()
        .map(String::from)
        .collect();
    println!(
        "muat model: {} ms | dict={}",
        t_load.elapsed().as_millis(),
        dict.len()
    );

    let t0 = Instant::now();
    let unclip: f32 = std::env::var("UNCLIP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.5);
    let boxes = detect(&mut det, &img, side, unclip)?;
    println!(
        "deteksi: {} baris, {} ms",
        boxes.len(),
        t0.elapsed().as_millis()
    );

    let t1 = Instant::now();
    let crops = std::env::temp_dir().join("ocr-crops");
    fs::create_dir_all(&crops)?;
    for (i, b) in boxes.iter().enumerate() {
        crop_imm(&img, b[0], b[1], b[2] - b[0], b[3] - b[1])
            .to_image()
            .save(crops.join(format!("{i:02}.png")))?;
        let raw = recognize(&mut rec, &dict, &img, *b)?;
        let fix = |s: String| {
            if lang.as_str() == "arabic" {
                to_logical(&s)
            } else {
                s
            }
        };
        println!("{i:02} {:?}\n  A: {}", b, fix(raw));
        for w in [128.0, 192.0, 256.0] {
            let s = recognize_gaps(&mut rec, &dict, &img, *b, w)?;
            println!("  gap {w}: {}", fix(s));
        }
    }
    println!("pengenalan: {} ms", t1.elapsed().as_millis());
    Ok(())
}
