use crate::{Line, Page};

pub struct Para {
    pub text: String,
    pub rtl: bool,
}

/// Teks dianggap RTL bila huruf Arab atau Ibrani lebih banyak dari huruf lain.
pub fn is_rtl(text: &str) -> bool {
    let (mut rtl, mut other) = (0_usize, 0_usize);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
        {
            rtl += 1;
        } else {
            other += 1;
        }
    }
    rtl > other
}

pub fn twips(points: f32) -> i32 {
    (points * 20.0).round().clamp(720.0, 31_680.0) as i32
}

/// Karakter yang tidak sah di XML dibuang; sisanya di-escape.
pub fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{FFFE}' | '\u{FFFF}' => {}
            _ if (c as u32) < 0x20 => {}
            _ => out.push(c),
        }
    }
    out
}

/// Baris disusun menjadi paragraf: jarak vertikal, arah tulisan, dan akhir kalimat
/// pada baris pendek memisahkan paragraf.
pub fn paragraphs(page: &Page) -> Vec<Para> {
    let widest = page.lines.iter().map(|l| l.rect[2]).fold(0.0_f32, f32::max);
    let mut out: Vec<Para> = Vec::new();
    let mut prev: Option<&Line> = None;
    for line in &page.lines {
        let text = line.text.trim();
        if text.is_empty() {
            continue;
        }
        let joins = prev.is_some_and(|p| continues(p, line, widest));
        match out.last_mut().filter(|_| joins) {
            Some(para) => append(para, text),
            None => out.push(Para {
                text: text.to_string(),
                rtl: line.rtl,
            }),
        }
        prev = Some(line);
    }
    out
}

fn continues(prev: &Line, next: &Line, widest: f32) -> bool {
    let height = prev.rect[3].max(next.rect[3]).max(1.0);
    let gap = next.rect[1] - (prev.rect[1] + prev.rect[3]);
    let short = prev.rect[2] < widest * 0.7;
    let ended = prev
        .text
        .trim_end()
        .ends_with(['.', '!', '?', ':', ';', '\u{061F}']);
    prev.rtl == next.rtl && gap > -height * 0.5 && gap < height * 0.6 && !(short && ended)
}

fn append(para: &mut Para, text: &str) {
    let hyphen = para.text.ends_with('-') && text.chars().next().is_some_and(char::is_lowercase);
    if hyphen {
        para.text.pop();
    } else {
        para.text.push(' ');
    }
    para.text.push_str(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f32) -> Line {
        Line {
            text: text.into(),
            rect: [72.0, y, 400.0, 12.0],
            rtl: false,
            cells: Vec::new(),
        }
    }

    fn page(lines: Vec<Line>) -> Page {
        Page {
            width: 612.0,
            height: 792.0,
            lines,
        }
    }

    #[test]
    fn close_lines_make_one_paragraph() {
        let paras = paragraphs(&page(vec![line("satu", 100.0), line("dua", 113.0)]));
        assert_eq!(paras.len(), 1);
        assert_eq!(paras[0].text, "satu dua");
    }

    #[test]
    fn far_lines_make_two_paragraphs() {
        let paras = paragraphs(&page(vec![line("satu", 100.0), line("dua", 140.0)]));
        assert_eq!(paras.len(), 2);
    }

    #[test]
    fn detects_direction() {
        assert!(is_rtl("\u{0641}\u{0635}\u{0644}"));
        assert!(!is_rtl("hello"));
    }

    #[test]
    fn xml_escapes() {
        assert_eq!(xml("a<b&c"), "a&lt;b&amp;c");
    }
}
