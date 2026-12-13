use crate::mark::{script_scale, Mark};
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

/// Potongan teks menjadi baris, baris menjadi kotak paragraf. Kotak yang pernah ditulis
/// aplikasi dikenali dari penandanya.
pub(crate) fn build(runs: Vec<Run>) -> Vec<PageObject> {
    let (marked, plain): (Vec<Run>, Vec<Run>) = runs.into_iter().partition(|r| r.mark.is_some());
    let mut blocks: Vec<Vec<Line>> = Vec::new();
    for line in lines(plain) {
        match blocks.iter().rposition(|b| fits(b, &line)) {
            Some(at) => blocks[at].push(line),
            None => blocks.push(vec![line]),
        }
    }
    let mut boxes: Vec<(i64, Vec<Run>)> = Vec::new();
    for run in marked {
        let Some(key) = run.mark.map(|m| m.key) else {
            continue;
        };
        match boxes.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(run),
            None => boxes.push((key, vec![run])),
        }
    }
    blocks
        .into_iter()
        .filter_map(object)
        .chain(boxes.into_iter().filter_map(|(_, runs)| rebuilt(&runs)))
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

fn rounded(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn style_of(run: &Run, size: f32) -> TextStyle {
    let mut style = TextStyle::new(&run.family, rounded(size));
    (style.color, style.bold, style.italic) = (run.color, run.bold, run.italic);
    style
}

fn object(block: Vec<Line>) -> Option<PageObject> {
    let mut content = String::new();
    let mut spans = Vec::new();
    for line in &block {
        if !content.ends_with('-') {
            space(&mut content, &mut spans);
        }
        let joined: String = line.runs.iter().map(|(_, r)| r.text.as_str()).collect();
        let rtl = crate::rtl::mostly_rtl(&joined);
        let mut ordered: Vec<&(f32, Run)> = line.runs.iter().collect();
        if rtl {
            ordered.reverse();
        }
        let mut end = if rtl { f32::MIN } else { f32::MAX };
        for item in ordered {
            let (u, run) = (item.0, &item.1);
            let gap = if rtl { end - (u + run.width) } else { u - end };
            if gap > 0.2 * run.size && !run.text.starts_with(' ') {
                space(&mut content, &mut spans);
            }
            end = if rtl { u } else { u + run.width };
            let mut style = style_of(run, run.size);
            if run.scale > 0.0 {
                style.horizontal_scale = rounded(run.scale * 100.0);
            }
            add(&mut content, &mut spans, &run.text, style, run.status);
        }
    }
    let mut style = spans.iter().max_by_key(|s| s.len)?.style.clone();
    style.align = align(&block);
    if let [first, second, ..] = &block[..] {
        style.line_spacing = (first.v - second.v) / first.size;
    }
    let runs: Vec<&Run> = block
        .iter()
        .flat_map(|l| l.runs.iter().map(|(_, r)| r))
        .collect();
    let first = runs.first()?;
    let placed = (block.first()?.angle, bounds(&runs), first.matrix);
    finish(content, spans, style, placed, &runs)
}

fn rebuilt(runs: &[Run]) -> Option<PageObject> {
    let first = runs.first()?;
    let mark = first.mark?;
    let mut content = String::new();
    let mut spans = Vec::new();
    let mut para = 0;
    let mut baseline: Option<f32> = None;
    for run in logical_runs(runs) {
        let Some(m) = run.mark.filter(|m| !m.marker) else {
            continue;
        };
        let breaks = usize::try_from(m.para - para).unwrap_or(0);
        if breaks > 0 {
            (para, baseline) = (m.para, None);
        }
        let y = run.origin[1] * run.dir[0] - run.origin[0] * run.dir[1];
        if baseline.is_some_and(|old| (old - y).abs() > 0.5) && !content.ends_with('-') {
            space(&mut content, &mut spans);
        }
        baseline = Some(y);
        let mut style = style_of(run, run.size / script_scale(m.script));
        style.align = m.align;
        style.line_spacing = m.line_spacing;
        style.paragraph_spacing = m.paragraph_spacing;
        style.char_spacing = m.char_spacing;
        style.horizontal_scale = m.scale;
        style.script = m.script;
        style.list = m.list;
        style.underline = m.underline;
        style.strikethrough = m.strike;
        let text = "\n".repeat(breaks) + &run.text;
        add(&mut content, &mut spans, &text, style, run.status);
    }
    let style = spans.iter().max_by_key(|s| s.len)?.style.clone();
    let all: Vec<&Run> = runs.iter().collect();
    let mut rect = if mark.angle == 0.0 {
        bounds(&all)
    } else {
        unturned(&all, &mark)
    };
    (rect.x, rect.w) = (mark.x, mark.width);
    if mark.angle != 0.0 {
        rect.h = mark.top - rect.y;
    }
    let mut matrix = first.matrix;
    (matrix[4], matrix[5]) = (mark.x + mark.indent, mark.y);
    finish(content, spans, style, (mark.angle, rect, matrix), &all)
}

fn logical_runs(runs: &[Run]) -> Vec<&Run> {
    let line = |r: &Run| r.origin[1] * r.dir[0] - r.origin[0] * r.dir[1];
    let mut out: Vec<&Run> = Vec::with_capacity(runs.len());
    let mut i = 0;
    while i < runs.len() {
        let para = runs[i].mark.map(|m| m.para);
        let y = line(&runs[i]);
        let mut j = i + 1;
        while j < runs.len()
            && runs[j].mark.map(|m| m.para) == para
            && (line(&runs[j]) - y).abs() <= 0.5
        {
            j += 1;
        }
        let mut group: Vec<&Run> = runs[i..j].iter().collect();
        let joined: String = group.iter().map(|r| r.text.as_str()).collect();
        if group.len() > 1 && crate::rtl::mostly_rtl(&joined) {
            group.reverse();
        }
        out.extend(group);
        i = j;
    }
    out
}

/// `placed` = sudut, kotak, matriks.
fn finish(
    content: String,
    spans: Vec<Span>,
    style: TextStyle,
    placed: (f32, RectPt, [f32; 6]),
    runs: &[&Run],
) -> Option<PageObject> {
    if content.trim().is_empty() {
        return None;
    }
    let any = |status| spans.iter().any(|s| s.font == status);
    let font = if any(FontStatus::Missing) {
        FontStatus::Missing
    } else if any(FontStatus::EmbeddedOnly) {
        FontStatus::EmbeddedOnly
    } else {
        FontStatus::Installed
    };
    let (rotation_deg, bounds, matrix) = placed;
    Some(PageObject {
        id: Id(0),
        bounds,
        rotation_deg,
        matrix,
        source: runs.iter().map(|r| r.source.clone()).collect(),
        kind: ObjectKind::Text(TextBlock {
            content,
            style,
            font,
            spans,
        }),
    })
}

fn corners(runs: &[&Run]) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    for r in runs {
        let ([x, y], [dx, dy]) = (r.origin, r.dir);
        for along in [0.0, r.width] {
            for up in [r.ascent * r.size, r.descent * r.size] {
                out.push([x + dx * along - dy * up, y + dy * along + dx * up]);
            }
        }
    }
    out
}

fn extent(points: impl IntoIterator<Item = [f32; 2]>) -> RectPt {
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for point in points {
        for i in 0..2 {
            low[i] = low[i].min(point[i]);
            high[i] = high[i].max(point[i]);
        }
    }
    RectPt {
        x: low[0],
        y: low[1],
        w: high[0] - low[0],
        h: high[1] - low[1],
    }
}

fn bounds(runs: &[&Run]) -> RectPt {
    extent(corners(runs))
}

fn unturned(runs: &[&Run], mark: &Mark) -> RectPt {
    let (sin, cos) = (-mark.angle).to_radians().sin_cos();
    let (px, py) = (mark.x, mark.top);
    extent(corners(runs).into_iter().map(|[x, y]| {
        let (dx, dy) = (x - px, y - py);
        [px + dx * cos - dy * sin, py + dx * sin + dy * cos]
    }))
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
