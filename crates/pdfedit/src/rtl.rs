fn rtl_char(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

fn digit(c: char) -> bool {
    matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}')
}

fn ltr(c: char) -> bool {
    digit(c) || c == '%' || (c.is_alphanumeric() && !rtl_char(c))
}

fn joiner(piece: &str) -> bool {
    let mut chars = piece.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(c), None) if " :*./+-\u{066B}\u{066C}".contains(c)
    )
}

pub(crate) fn mostly_rtl(text: &str) -> bool {
    let (mut rtl, mut other) = (0, 0);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if rtl_char(c) {
            rtl += 1;
        } else {
            other += 1;
        }
    }
    rtl > other
}

pub(crate) fn logical(mut pieces: Vec<String>) -> String {
    let joined = pieces.concat();
    if !mostly_rtl(&joined) {
        return joined;
    }
    pieces.reverse();
    let starts_ltr = |p: &String| p.chars().next().is_some_and(ltr);
    let mut i = 0;
    while i < pieces.len() {
        if !starts_ltr(&pieces[i]) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        for (j, p) in pieces.iter().enumerate().skip(i + 1) {
            if starts_ltr(p) {
                end = j + 1;
            } else if !joiner(p) {
                break;
            }
        }
        pieces[i..end].reverse();
        i = end;
    }
    pieces.concat()
}
