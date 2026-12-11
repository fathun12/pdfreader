use std::fmt::Write as _;
use std::io::Write;

use crate::text::{paragraphs, twips};
use crate::{Error, Page};

const HEAD: &str = "{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl{\\f0\\fswiss\\fcharset0 Calibri;}{\\f1\\fswiss\\fcharset178 Arial;}}\\fs24\n";

pub fn write_rtf(pages: &[Page], mut out: impl Write) -> Result<(), Error> {
    let (width, height) = pages
        .first()
        .map_or((612.0, 792.0), |p| (p.width, p.height));
    out.write_all(HEAD.as_bytes())?;
    let paper = format!(
        "\\paperw{}\\paperh{}\\margl1134\\margr1134\\margt1134\\margb1134\n",
        twips(width),
        twips(height)
    );
    out.write_all(paper.as_bytes())?;
    for (index, page) in pages.iter().enumerate() {
        let paras = paragraphs(page);
        if paras.is_empty() && index > 0 {
            out.write_all(b"\\pard\\pagebb\\par\n")?;
        }
        for (n, para) in paras.iter().enumerate() {
            let mut line = String::from("\\pard");
            if para.rtl {
                line.push_str("\\rtlpar");
            }
            if index > 0 && n == 0 {
                line.push_str("\\pagebb");
            }
            line.push(' ');
            if para.rtl {
                line.push_str("{\\rtlch\\af1 ");
            }
            escape(&para.text, &mut line);
            if para.rtl {
                line.push('}');
            }
            line.push_str("\\par\n");
            out.write_all(line.as_bytes())?;
        }
    }
    out.write_all(b"}")?;
    out.flush()?;
    Ok(())
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            ' '..='~' => out.push(c),
            _ if c.is_control() => {}
            _ => {
                let mut units = [0_u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let signed = *unit as i16;
                    let _ = write!(out, "\\u{signed}?");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_unicode_and_specials() {
        let mut out = String::new();
        escape("a{b}\u{0627}", &mut out);
        assert_eq!(out, "a\\{b\\}\\u1575?");
    }
}
