// Font TrueType tanpa bentuk huruf untuk teks tak terlihat: 2 glyph kosong,
// lebar 500/1000, ascent 800, descent -200. Hanya tabel yang wajib untuk PDF.
const UNITS: i16 = 1000;
const WIDTH: i16 = 500;

pub(crate) fn font() -> Vec<u8> {
    let tables: [(&[u8; 4], Vec<u8>); 6] = [
        (b"glyf", Vec::new()),
        (b"head", head()),
        (b"hhea", hhea()),
        (b"hmtx", shorts(&[WIDTH, 0, WIDTH, 0])),
        (b"loca", shorts(&[0, 0, 0])),
        (b"maxp", maxp()),
    ];
    let mut out = 0x0001_0000_u32.to_be_bytes().to_vec();
    out.extend(shorts(&[tables.len() as i16, 64, 2, 32]));
    let mut body = Vec::new();
    let mut head_at = 0;
    for (tag, data) in &tables {
        let offset = 12 + 16 * tables.len() + body.len();
        if *tag == b"head" {
            head_at = offset;
        }
        out.extend_from_slice(*tag);
        for value in [checksum(data), offset as u32, data.len() as u32] {
            out.extend(value.to_be_bytes());
        }
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend(body);
    let adjust = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
    out
}

fn head() -> Vec<u8> {
    let mut t = Vec::with_capacity(54);
    for value in [0x0001_0000_u32, 0x0001_0000, 0, 0x5F0F_3CF5] {
        t.extend(value.to_be_bytes());
    }
    t.extend(shorts(&[3, UNITS]));
    t.extend([0; 16]);
    // bbox kosong, macStyle, lowestRecPPEM, fontDirectionHint, loca pendek, glyphDataFormat.
    t.extend(shorts(&[0, 0, 0, 0, 0, 8, 2, 0, 0]));
    t
}

fn hhea() -> Vec<u8> {
    let mut t = 0x0001_0000_u32.to_be_bytes().to_vec();
    t.extend(shorts(&[
        800, -200, 0, WIDTH, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2,
    ]));
    t
}

fn maxp() -> Vec<u8> {
    let mut t = 0x0001_0000_u32.to_be_bytes().to_vec();
    t.extend(shorts(&[2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]));
    t
}

fn shorts(values: &[i16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum: u32, part| {
        let mut word = [0; 4];
        word[..part.len()].copy_from_slice(part);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

#[cfg(test)]
mod tests {
    use super::{checksum, font};

    #[test]
    fn whole_font_checksum_is_magic() {
        let font = font();
        assert_eq!(font.len(), 248);
        assert_eq!(checksum(&font), 0xB1B0_AFBA);
    }
}
