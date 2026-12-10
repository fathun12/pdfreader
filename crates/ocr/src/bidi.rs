/// Urutan visual (kiri ke kanan) ke urutan logis untuk baris Arab.
/// Rangkaian angka dan huruf Latin tetap dibaca dari kiri.
pub(crate) fn to_logical(visual: &str) -> String {
    let mut chars: Vec<char> = visual.chars().rev().collect();
    let mut i = 0;
    while i < chars.len() {
        if !is_ltr(chars[i]) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        for (j, &c) in chars.iter().enumerate().skip(i + 1) {
            if is_ltr(c) {
                end = j + 1;
            } else if !is_joiner(c) {
                break;
            }
        }
        chars[i..end].reverse();
        i = end;
    }
    chars.into_iter().collect()
}

fn is_ltr(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '%' | '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

// Ikut rangkaian hanya bila diapit karakter kiri-ke-kanan.
fn is_joiner(c: char) -> bool {
    " :*./+-\u{066B}\u{066C}".contains(c)
}

#[cfg(test)]
mod tests {
    use super::to_logical;

    #[test]
    fn keeps_digit_order() {
        assert_eq!(to_logical("١٩٨ مقر"), "رقم ١٩٨");
        assert_eq!(to_logical("١٠ نم ٢٠"), "٢٠ من ١٠");
    }
}
