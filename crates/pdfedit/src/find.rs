pub fn occurrences(content: &str, query: &str, case: bool) -> Vec<usize> {
    let fold = |c: char| {
        if case {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let text: Vec<char> = content.chars().map(fold).collect();
    let needle: Vec<char> = query.chars().map(fold).collect();
    let mut out = Vec::new();
    let mut at = 0;
    while !needle.is_empty() && at + needle.len() <= text.len() {
        if text[at..].starts_with(&needle) {
            out.push(at);
            at += needle.len();
        } else {
            at += 1;
        }
    }
    out
}

pub fn replaced(content: &str, at: usize, len: usize, with: &str) -> String {
    let mut out: String = content.chars().take(at).collect();
    out.push_str(with);
    out.extend(content.chars().skip(at + len));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_replaces_by_character() {
        assert_eq!(occurrences("Aku aku AKU", "aku", false), [0, 4, 8]);
        assert_eq!(occurrences("Aku aku", "aku", true), [4]);
        assert_eq!(occurrences("aaaa", "aa", true), [0, 2]);
        assert_eq!(replaced("Halo dunia", 5, 5, "bumi"), "Halo bumi");
    }
}
