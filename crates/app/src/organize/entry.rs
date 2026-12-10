use engine::PageSize;

pub const A4: PageSize = (595.0, 842.0);

#[derive(Clone, PartialEq)]
pub struct Entry {
    /// Halaman sumber (dari 0); None = halaman kosong baru.
    pub source: Option<usize>,
    /// Putaran tambahan searah jarum jam: 0, 90, 180, atau 270.
    pub turn: i32,
    /// Ukuran tampil dalam point, sudah termasuk putaran.
    pub size: PageSize,
    pub selected: bool,
}

pub fn originals(sizes: &[PageSize]) -> Vec<Entry> {
    sizes
        .iter()
        .enumerate()
        .map(|(i, &size)| Entry {
            source: Some(i),
            turn: 0,
            size,
            selected: false,
        })
        .collect()
}

pub fn rotate(entries: &mut [Entry], delta: i32) -> bool {
    let mut changed = false;
    for e in entries.iter_mut().filter(|e| e.selected) {
        if e.source.is_some() {
            e.turn = (e.turn + delta).rem_euclid(360);
        }
        e.size = (e.size.1, e.size.0);
        changed = true;
    }
    changed
}

/// Halaman terakhir tidak boleh habis.
pub fn delete(entries: &mut Vec<Entry>) -> bool {
    let left = entries.iter().filter(|e| !e.selected).count();
    if left == 0 || left == entries.len() {
        return false;
    }
    entries.retain(|e| !e.selected);
    true
}

/// Halaman kosong disisipkan setelah halaman terpilih terakhir (atau di akhir),
/// berukuran sama dengan halaman sebelumnya, lalu menjadi satu-satunya yang terpilih.
pub fn blank(entries: &mut Vec<Entry>) -> bool {
    let at = entries
        .iter()
        .rposition(|e| e.selected)
        .map_or(entries.len(), |i| i + 1);
    let size = at
        .checked_sub(1)
        .and_then(|i| entries.get(i))
        .or_else(|| entries.first())
        .map_or(A4, |e| e.size);
    for e in entries.iter_mut() {
        e.selected = false;
    }
    entries.insert(
        at,
        Entry {
            source: None,
            turn: 0,
            size,
            selected: true,
        },
    );
    true
}

/// Memindahkan semua yang terpilih ke celah `gap` (0..=jumlah), urutannya tetap.
pub fn relocate(entries: &mut Vec<Entry>, gap: usize) -> bool {
    let old = entries.clone();
    let before = old.iter().take(gap).filter(|e| e.selected).count();
    let (moving, mut rest): (Vec<Entry>, Vec<Entry>) =
        old.iter().cloned().partition(|e| e.selected);
    let at = gap.saturating_sub(before).min(rest.len());
    let tail = rest.split_off(at);
    rest.extend(moving);
    rest.extend(tail);
    let changed = rest != old;
    *entries = rest;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(count: usize, selected: &[usize]) -> Vec<Entry> {
        let mut entries = originals(&vec![(10.0, 20.0); count]);
        for &i in selected {
            entries[i].selected = true;
        }
        entries
    }

    fn order(entries: &[Entry]) -> Vec<usize> {
        entries.iter().filter_map(|e| e.source).collect()
    }

    #[test]
    fn moves_selection_to_gap() {
        let mut entries = sample(5, &[0, 1]);
        assert!(relocate(&mut entries, 4));
        assert_eq!(order(&entries), [2, 3, 0, 1, 4]);
        let mut entries = sample(5, &[3]);
        assert!(relocate(&mut entries, 0));
        assert_eq!(order(&entries), [3, 0, 1, 2, 4]);
        let mut entries = sample(3, &[1]);
        assert!(!relocate(&mut entries, 1));
    }

    #[test]
    fn keeps_at_least_one_page() {
        let mut entries = sample(2, &[0, 1]);
        assert!(!delete(&mut entries));
        let mut entries = sample(3, &[1]);
        assert!(delete(&mut entries));
        assert_eq!(order(&entries), [0, 2]);
    }
}
