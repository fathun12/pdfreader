use std::collections::HashSet;

/// Teks rentang ("1-3, 5, 8-") menjadi indeks halaman dari 0, sesuai urutan tulisan.
/// Kosong berarti semua halaman. Halaman yang muncul dua kali ditolak.
pub fn parse(text: &str, count: usize) -> Result<Vec<usize>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok((0..count).collect());
    }
    let mut pages = Vec::new();
    for part in text.split(',') {
        let (from, to) = bounds(part.trim(), count)?;
        pages.extend(from - 1..to);
    }
    let mut seen = HashSet::new();
    let repeated = pages.iter().find(|&&page| !seen.insert(page)).copied();
    match repeated {
        Some(page) => Err(format!("halaman {} terulang", page + 1)),
        None => Ok(pages),
    }
}

fn bounds(part: &str, count: usize) -> Result<(usize, usize), String> {
    let number = |s: &str| {
        s.trim()
            .parse::<usize>()
            .map_err(|_| format!("\"{part}\" tidak valid"))
    };
    let (from, to) = match part.split_once('-') {
        None => (number(part)?, number(part)?),
        Some((a, b)) if b.trim().is_empty() => (number(a)?, count),
        Some((a, b)) => (number(a)?, number(b)?),
    };
    if from == 0 || from > to || to > count {
        return Err(format!("\"{part}\" di luar 1-{count}"));
    }
    Ok((from, to))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_ranges() {
        assert_eq!(parse("", 3), Ok(vec![0, 1, 2]));
        assert_eq!(parse("1-2, 5", 6), Ok(vec![0, 1, 4]));
        assert_eq!(parse("3-", 5), Ok(vec![2, 3, 4]));
        assert_eq!(parse(" 2 ", 2), Ok(vec![1]));
        assert_eq!(parse("4, 1-2", 5), Ok(vec![3, 0, 1]));
    }

    #[test]
    fn rejects_bad_input() {
        for text in ["0", "6", "4-2", "1-9", "1,1", "2-3,3", "a", "1,", "-3"] {
            assert!(parse(text, 5).is_err(), "{text}");
        }
    }
}
