use crate::error::Error;

// Pengkodean WinAnsi (Windows-1252) untuk font Helvetica pengganti.
const SPECIAL: &[(char, u8)] = &[
    ('€', 0x80),
    ('‚', 0x82),
    ('ƒ', 0x83),
    ('„', 0x84),
    ('…', 0x85),
    ('†', 0x86),
    ('‡', 0x87),
    ('ˆ', 0x88),
    ('‰', 0x89),
    ('Š', 0x8A),
    ('‹', 0x8B),
    ('Œ', 0x8C),
    ('Ž', 0x8E),
    ('‘', 0x91),
    ('’', 0x92),
    ('“', 0x93),
    ('”', 0x94),
    ('•', 0x95),
    ('–', 0x96),
    ('—', 0x97),
    ('˜', 0x98),
    ('™', 0x99),
    ('š', 0x9A),
    ('›', 0x9B),
    ('œ', 0x9C),
    ('ž', 0x9E),
    ('Ÿ', 0x9F),
];

pub(crate) fn encode(text: &str) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ﬁ' => out.extend_from_slice(b"fi"),
            'ﬂ' => out.extend_from_slice(b"fl"),
            '\n' | '\r' | '\t' => out.push(b' '),
            c if c.is_control() => {}
            c => out.push(byte(c).ok_or(Error::Char(c))?),
        }
    }
    Ok(out)
}

fn byte(c: char) -> Option<u8> {
    let code = u32::from(c);
    match code {
        0x20..=0x7E | 0xA0..=0xFF => u8::try_from(code).ok(),
        _ => SPECIAL.iter().find(|(ch, _)| *ch == c).map(|&(_, b)| b),
    }
}

#[cfg(test)]
mod tests {
    use super::encode;

    #[test]
    fn encodes_latin_and_rejects_others() {
        assert_eq!(encode("Aé€").unwrap(), vec![b'A', 0xE9, 0x80]);
        assert!(encode("مرحبا").is_err());
    }
}
