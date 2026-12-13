use crate::model::{
    FontStatus, Id, ObjectKind, PageObject, RectPt, Span, TextAlign, TextBlock, TextStyle,
};
use crate::show::Run;

struct Line {
    /// Posisi awal tiap potongan di sepanjang garis dasar.
    runs: Vec<(f32, Run)>,
    angle: f32,
    u0: f32,
    u1: f32,
    v: f32,
    size: f32,
}

/// Potongan teks menjadi baris, baris menjadi kotak paragraf.
pub(crate) fn build(runs: Vec<Run>) -> Vec<PageObject> {
    let mut blocks: Vec<Vec<Line>> = Vec::new();
    for line in lines(runs) {
        match blocks.iter().rposition(|b| fits(b, &line)) {
            Some(at) => blocks[at].push(line),
            None => blocks.push(vec![line]),
        }
    }
    blocks
        .into_iter()
        .filter_map(object)
        .zip(1..)
        .map(|(mut o, id)| {
            o.id = Id(id);
            o
        })
        .collect()
}

fn lines(runs: Vec<Run>) -> Vec<Line> {
    let mut items: Vec<(f32, f32, f32, Run)> = runs
        .into_iter()
        .map(|r| {
            let ([x, y], [dx, dy]) = (r.origin, r.dir);
            let angle = dy.atan2(dx).to_degrees().round();
            (angle, x * dx + y * dy, y * dx - x * dy, r)
        })
        .collect();
    items.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.2.total_cmp(&a.2)));
    let mut rows: Vec<Vec<(f32, f32, f32, Run)>> = Vec::new();
    for item in items {
        match rows.last_mut() {
            Some(row)
                if row[0].0 == item.0
                    && (row[0].2 - item.2).abs() < 0.5 * row[0].3.size.max(item.3.size) =>
            {
                row.push(item)
            }
            _ => rows.push(vec![item]),
        }
    }
    let mut lines: Vec<Line> = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
        let start = lines.len();
        for (angle, u, v, run) in row {
            let (end, size) = (u + run.width, run.size);
            match lines[start..].last_mut() {
                // Celah lebar berarti kolom lain.
                Some(line) if u - line.u1 <= 1.2 * line.size.max(size) => {
                    line.u1 = line.u1.max(end);
                    if size > line.size {
                        (line.size, line.v) = (size, v);
                    }
                    line.runs.push((u, run));
                }
                _ => lines.push(Line {
                    runs: vec![(u, run)],
                    angle,
                    u0: u,
                    u1: end,
                    v,
                    size,
                }),
            }
        }
    }
    lines
}

fn fits(block: &[Line], line: &Line) -> bool {
    let [.., last] = block else { return false };
    let u0 = block.iter().fold(f32::MAX, |m, l| m.min(l.u0));
    let u1 = block.iter().fold(f32::MIN, |m, l| m.max(l.u1));
    let limit = match block {
        [.., before, _] => (before.v - last.v) * 1.25,
        _ => line.size * 1.8,
    };
    let pitch = last.v - line.v;
    last.angle == line.angle
        && (last.size - line.size).abs() <= 0.15 * last.size
        && pitch > 0.5 * line.size
        && pitch <= limit
        && line.u0 < u1
        && line.u1 > u0
}

fn add(
    content: &mut String,
    spans: &mut Vec<Span>,
    text: &str,
    style: TextStyle,
    font: FontStatus,
) {
    content.push_str(text);
    let len = text.chars().count();
    match spans.last_mut() {
        Some(s) if s.style == style && s.font == font => s.len += len,
        _ => spans.push(Span { len, style, font }),
    }
}

fn space(content: &mut String, spans: &mut [Span]) {
    if let Some(span) = spans.last_mut() {
        if !content.ends_with(' ') {
            content.push(' ');
            span.len += 1;
        }
    }
}

fn object(block: Vec<Line>) -> Option<PageObject> {
    let mut content = String::new();
    let mut spans = Vec::new();
    for line in &block {
        if !content.ends_with('-') {
            space(&mut content, &mut spans);
        }
        let mut end = f32::MAX;
        for (u, run) in &line.runs {
            if u - end > 0.2 * run.size && !run.text.starts_with(' ') {
                space(&mut content, &mut spans);
            }
            end = u + run.width;
            let mut style = TextStyle::new(&run.family, (run.size * 100.0).round() / 100.0);
            (style.color, style.bold, style.italic) = (run.color, run.bold, run.italic);
            add(&mut content, &mut spans, &run.text, style, run.status);
        }
    }
    if content.trim().is_empty() {
        return None;
    }
    let mut style = spans.iter().max_by_key(|s| s.len)?.style.clone();
    style.align = align(&block);
    if let [first, second, ..] = &block[..] {
        style.line_spacing = (first.v - second.v) / first.size;
    }
    let any = |status| spans.iter().any(|s| s.font == status);
    let font = if any(FontStatus::Missing) {
        FontStatus::Missing
    } else if any(FontStatus::EmbeddedOnly) {
        FontStatus::EmbeddedOnly
    } else {
        FontStatus::Installed
    };
    let runs = || block.iter().flat_map(|l| l.runs.iter().map(|(_, r)| r));
    let first = runs().next()?;
    Some(PageObject {
        id: Id(0),
        bounds: bounds(runs()),
        rotation_deg: block.first()?.angle,
        matrix: first.matrix,
        source: runs().map(|r| r.source.clone()).collect(),
        kind: ObjectKind::Text(TextBlock {
            content,
            style,
            font,
            spans,
        }),
    })
}

fn bounds<'a>(runs: impl Iterator<Item = &'a Run>) -> RectPt {
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for r in runs {
        let ([x, y], [dx, dy]) = (r.origin, r.dir);
        for along in [0.0, r.width] {
            for up in [r.ascent * r.size, r.descent * r.size] {
                let point = [x + dx * along - dy * up, y + dy * along + dx * up];
                for i in 0..2 {
                    low[i] = low[i].min(point[i]);
                    high[i] = high[i].max(point[i]);
                }
            }
        }
    }
    RectPt {
        x: low[0],
        y: low[1],
        w: high[0] - low[0],
        h: high[1] - low[1],
    }
}

fn align(block: &[Line]) -> TextAlign {
    let Some(first) = block.first().filter(|_| block.len() > 1) else {
        return TextAlign::Left;
    };
    let near = |lines: &[Line], at: fn(&Line) -> f32| {
        lines
            .iter()
            .all(|l| (at(l) - at(first)).abs() < first.size * 0.5)
    };
    let body = &block[..block.len() - 1];
    if near(block, |l| l.u0) {
        if block.len() > 2 && near(body, |l| l.u1) {
            TextAlign::Justify
        } else {
            TextAlign::Left
        }
    } else if near(block, |l| (l.u0 + l.u1) / 2.0) {
        TextAlign::Center
    } else if near(block, |l| l.u1) {
        TextAlign::Right
    } else {
        TextAlign::Left
    }
}
