use crate::model::{Span, TextStyle};

/// Sifat kotak yang berubah diteruskan ke semua potongan.
pub(crate) fn restyle(spans: &[Span], old: &TextStyle, new: &TextStyle) -> Vec<Span> {
    spans
        .iter()
        .map(|span| {
            let mut span = span.clone();
            if old.font_size != new.font_size {
                span.style.font_size = new.font_size;
            }
            if old.color != new.color {
                span.style.color = new.color;
            }
            if old.char_spacing != new.char_spacing {
                span.style.char_spacing = new.char_spacing;
            }
            if old.horizontal_scale != new.horizontal_scale {
                span.style.horizontal_scale = new.horizontal_scale;
            }
            if old.paragraph_spacing != new.paragraph_spacing {
                span.style.paragraph_spacing = new.paragraph_spacing;
            }
            if old.script != new.script {
                span.style.script = new.script;
            }
            if old.list != new.list {
                span.style.list = new.list;
            }
            if old.underline != new.underline {
                span.style.underline = new.underline;
            }
            if old.strikethrough != new.strikethrough {
                span.style.strikethrough = new.strikethrough;
            }
            if old.font_family != new.font_family {
                span.style.font_family = new.font_family.clone();
                (span.style.bold, span.style.italic) = (new.bold, new.italic);
            }
            span
        })
        .collect()
}

/// Gaya mengikuti suntingan: awalan dan akhiran yang sama tetap bergaya lama,
/// bagian yang berubah memakai gaya huruf sebelum titik suntingan.
pub(crate) fn reconcile(spans: &[Span], old: &str, new: &str) -> Vec<Span> {
    if spans.is_empty() {
        return Vec::new();
    }
    let (a, b): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let middle = b.len() - head - tail;
    let mut out = cut(spans, 0, head);
    if middle > 0 {
        let template = &spans[span_at(spans, head.saturating_sub(1))];
        out.push(Span {
            len: middle,
            ..template.clone()
        });
    }
    out.extend(cut(spans, a.len() - tail, a.len()));
    let mut merged: Vec<Span> = Vec::new();
    for span in out {
        match merged.last_mut() {
            Some(last) if last.style == span.style && last.font == span.font => {
                last.len += span.len
            }
            _ => merged.push(span),
        }
    }
    // Kotak yang dikosongkan tetap ingat gayanya untuk ketikan berikutnya.
    if merged.is_empty() {
        merged.push(Span {
            len: 0,
            ..spans[0].clone()
        });
    }
    merged
}

fn span_at(spans: &[Span], at: usize) -> usize {
    let mut end = 0;
    for (i, span) in spans.iter().enumerate() {
        end += span.len;
        if at < end {
            return i;
        }
    }
    spans.len() - 1
}

fn cut(spans: &[Span], from: usize, to: usize) -> Vec<Span> {
    let mut out = Vec::new();
    let mut start = 0;
    for span in spans {
        let end = start + span.len;
        let (lo, hi) = (from.max(start), to.min(end));
        if lo < hi {
            out.push(Span {
                len: hi - lo,
                ..span.clone()
            });
        }
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::reconcile;
    use crate::model::{FontStatus, Span, TextStyle};

    fn span(len: usize, bold: bool) -> Span {
        let mut style = TextStyle::new("Arial", 10.0);
        style.bold = bold;
        Span {
            len,
            style,
            font: FontStatus::Installed,
        }
    }

    #[test]
    fn edit_inside_a_span_keeps_neighbours() {
        let spans = [span(3, false), span(4, true)];
        let out = reconcile(&spans, "abcdefg", "abcdXXfg");
        let shape: Vec<(usize, bool)> = out.iter().map(|s| (s.len, s.style.bold)).collect();
        assert_eq!(shape, [(3, false), (5, true)]);
    }

    #[test]
    fn typing_at_the_end_continues_the_last_style() {
        let out = reconcile(&[span(3, true)], "abc", "abcd");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len, 4);
    }
}
