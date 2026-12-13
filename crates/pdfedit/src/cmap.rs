use std::collections::HashMap;

enum Token {
    Hex(String),
    Open,
    Close,
    Word(String),
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let hex: String = chars
                    .by_ref()
                    .take_while(|&c| c != '>')
                    .filter(|c| !c.is_whitespace())
                    .collect();
                out.push(Token::Hex(hex));
            }
            '[' => out.push(Token::Open),
            ']' => out.push(Token::Close),
            c if c.is_whitespace() => {}
            _ => {
                let mut word = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || matches!(n, '<' | '[' | ']') {
                        break;
                    }
                    word.push(n);
                    chars.next();
                }
                out.push(Token::Word(word));
            }
        }
    }
    out
}

fn units(hex: &str) -> Vec<u16> {
    hex.as_bytes()
        .chunks(4)
        .filter_map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect()
}

fn text(hex: &str) -> String {
    String::from_utf16_lossy(&units(hex))
}

fn code(hex: &str) -> Option<u32> {
    u32::from_str_radix(hex, 16).ok()
}

fn range(map: &mut HashMap<u32, String>, lo: u32, hi: u32, dst: &str) {
    let mut u = units(dst);
    let Some(last) = u.last().copied() else {
        return;
    };
    for k in 0..=hi.saturating_sub(lo).min(0xFFFF) {
        if let Some(x) = u.last_mut() {
            *x = last.wrapping_add(k as u16);
        }
        map.insert(lo + k, String::from_utf16_lossy(&u));
    }
}

/// ToUnicode CMap: kode karakter -> teks (bfchar dan bfrange).
pub(crate) fn parse(data: &[u8]) -> HashMap<u32, String> {
    let t = tokens(&String::from_utf8_lossy(data));
    let mut map = HashMap::new();
    let mut i = 0;
    while i < t.len() {
        match &t[i] {
            Token::Word(w) if w == "beginbfchar" => {
                i += 1;
                while let (Some(Token::Hex(a)), Some(Token::Hex(b))) = (t.get(i), t.get(i + 1)) {
                    if let Some(c) = code(a) {
                        map.insert(c, text(b));
                    }
                    i += 2;
                }
            }
            Token::Word(w) if w == "beginbfrange" => {
                i += 1;
                while let (Some(Token::Hex(lo)), Some(Token::Hex(hi))) = (t.get(i), t.get(i + 1)) {
                    let (Some(lo), Some(hi)) = (code(lo), code(hi)) else {
                        break;
                    };
                    match t.get(i + 2) {
                        Some(Token::Hex(dst)) => {
                            range(&mut map, lo, hi, dst);
                            i += 3;
                        }
                        Some(Token::Open) => {
                            i += 3;
                            let mut at = lo;
                            while let Some(Token::Hex(d)) = t.get(i) {
                                map.insert(at, text(d));
                                at += 1;
                                i += 1;
                            }
                            i += 1;
                        }
                        _ => break,
                    }
                }
            }
            _ => i += 1,
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_chars_and_ranges() {
        let data = b"1 beginbfchar\n<0003> <0020>\nendbfchar\n\
            1 beginbfrange\n<0010> <0012> <0041>\nendbfrange\n\
            1 beginbfrange\n<0020> <0021> [<0061> <0062>]\nendbfrange\n";
        let map = parse(data);
        assert_eq!(map[&3], " ");
        assert_eq!(map[&0x11], "B");
        assert_eq!(map[&0x21], "b");
    }
}
