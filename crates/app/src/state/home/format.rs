use std::path::Path;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const TWO_DAYS: u64 = 2 * DAY;
const WEEK: u64 = 7 * DAY;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

/// Waktu relatif sampai seminggu, sesudahnya tanggal. 0 berarti tidak diketahui.
pub(super) fn when(at: u64, now: u64) -> String {
    if at == 0 {
        return "-".into();
    }
    let ago = now.saturating_sub(at);
    match ago {
        0..MINUTE => "Baru saja".into(),
        MINUTE..HOUR => format!("{} menit lalu", ago / MINUTE),
        HOUR..DAY => format!("{} jam lalu", ago / HOUR),
        DAY..TWO_DAYS => "Kemarin".into(),
        TWO_DAYS..WEEK => format!("{} hari lalu", ago / DAY),
        _ => date(at),
    }
}

pub(super) fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * KB;
    match bytes {
        0 => "-".into(),
        1..KB => format!("{bytes} B"),
        KB..MB => format!("{} KB", bytes / KB),
        _ => format!("{:.1} MB", bytes as f64 / MB as f64).replace('.', ","),
    }
}

pub(super) fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

pub(super) fn folder(path: &Path) -> String {
    path.parent()
        .map_or_else(String::new, |d| d.display().to_string())
}

// Hari sipil dari jumlah hari sejak 1970-01-01 (UTC).
fn date(at: u64) -> String {
    let z = (at / DAY) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let label = usize::try_from(month - 1)
        .ok()
        .and_then(|i| MONTHS.get(i))
        .copied()
        .unwrap_or("");
    format!("{day} {label} {year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0), "1 Jan 1970");
        assert_eq!(date(946_684_800), "1 Jan 2000");
    }

    #[test]
    fn relative_times() {
        assert_eq!(when(0, 5), "-");
        assert_eq!(when(1000, 1030), "Baru saja");
        assert_eq!(when(1000, 1000 + 90 * 60), "1 jam lalu");
        assert_eq!(when(1000, 1000 + DAY + 5), "Kemarin");
    }

    #[test]
    fn sizes() {
        assert_eq!(size(0), "-");
        assert_eq!(size(512), "512 B");
        assert_eq!(size(1536), "1 KB");
        assert_eq!(size(1_572_864), "1,5 MB");
    }
}
