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

fn detect(det: &mut Session, img: &RgbImage) -> Res<Vec<[u32; 4]>> {
    let (w, h) = img.dimensions();
    let s = (960.0 / w.max(h) as f32).min(1.0);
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
        let d = bw * bh * 1.5 / (2.0 * (bw + bh));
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

fn recognize(rec: &mut Session, dict: &[String], img: &RgbImage, b: [u32; 4]) -> Res<String> {
    let crop = crop_imm(img, b[0], b[1], b[2] - b[0], b[3] - b[1]).to_image();
    let w = ((48.0 * crop.width() as f32 / crop.height() as f32).ceil() as u32).clamp(16, 2400);
    let data = to_chw(
        &resize(&crop, w, 48, FilterType::Triangle),
        [0.5; 3],
        [0.5; 3],
    );
    let input = Tensor::from_array(([1usize, 3, 48, w as usize], data))?;
    let out = rec.run(ort::inputs!["x" => input])?;
    let (shape, probs) = out[0].try_extract_tensor::<f32>()?;
    let (t, c) = (shape[1] as usize, shape[2] as usize);

    let (mut text, mut last) = (String::new(), 0);
    for row in probs.chunks(c).take(t) {
        let k = (0..c)
            .max_by(|&a, &b| row[a].total_cmp(&row[b]))
            .unwrap_or(0);
        if k != 0 && k != last {
            text.push_str(dict.get(k - 1).map_or(" ", |s| s.as_str()));
        }
        last = k;
    }
    Ok(text)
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
    let boxes = detect(&mut det, &img)?;
    println!(
        "deteksi: {} baris, {} ms",
        boxes.len(),
        t0.elapsed().as_millis()
    );

    let t1 = Instant::now();
    for b in &boxes {
        println!("{:?}  {}", b, recognize(&mut rec, &dict, &img, *b)?);
    }
    println!("pengenalan: {} ms", t1.elapsed().as_millis());
    Ok(())
}
