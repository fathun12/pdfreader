use std::fs;
use std::path::{Path, PathBuf};

use crate::error::Error;
use crate::merge::{merge, Part};

/// Halaman (dari 0) dibagi per `per` halaman; sisanya masuk kelompok terakhir.
pub fn by_count(total: usize, per: usize) -> Vec<Vec<usize>> {
    let per = per.max(1);
    (0..total)
        .step_by(per)
        .map(|from| (from..from.saturating_add(per).min(total)).collect())
        .collect()
}

/// Kelompok dari tiap titik potong sampai titik berikutnya. Halaman sebelum titik
/// pertama menjadi kelompok sendiri.
pub fn by_starts(total: usize, starts: &[usize]) -> Vec<Vec<usize>> {
    let mut cuts: Vec<usize> = starts.iter().copied().filter(|&s| s < total).collect();
    cuts.sort_unstable();
    cuts.dedup();
    if cuts.first() != Some(&0) {
        cuts.insert(0, 0);
    }
    let ends = cuts.iter().skip(1).copied().chain([total]);
    cuts.iter()
        .zip(ends)
        .map(|(&from, to)| (from..to).collect::<Vec<usize>>())
        .filter(|group| !group.is_empty())
        .collect()
}

/// Menulis tiap kelompok ke `dir` sebagai `{stem}-N.pdf` (N diberi nol di depan).
/// Ditolak bila ada file tujuan yang sudah ada; bila satu file gagal, yang sudah
/// tertulis dihapus lagi.
pub fn split(
    src: &Path,
    dir: &Path,
    stem: &str,
    groups: &[Vec<usize>],
) -> Result<Vec<PathBuf>, Error> {
    if groups.is_empty() {
        return Err(Error::Empty);
    }
    let width = groups.len().to_string().len();
    let targets: Vec<PathBuf> = (1..=groups.len())
        .map(|n| dir.join(format!("{stem}-{n:0width$}.pdf")))
        .collect();
    if let Some(taken) = targets.iter().find(|t| t.exists()) {
        return Err(Error::Exists(file_name(taken)));
    }
    for (index, (target, pages)) in targets.iter().zip(groups).enumerate() {
        let part = Part {
            path: src.to_path_buf(),
            pages: pages.clone(),
        };
        if let Err(e) = merge(&[part], target) {
            for done in &targets[..index] {
                let _ = fs::remove_file(done);
            }
            return Err(e);
        }
    }
    Ok(targets)
}

/// Halaman terpilih (dari 0, urut sesuai daftar) menjadi satu PDF baru.
pub fn extract(src: &Path, dest: &Path, pages: &[usize]) -> Result<(), Error> {
    let part = Part {
        path: src.to_path_buf(),
        pages: pages.to_vec(),
    };
    merge(&[part], dest)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lopdf::Document;

    use super::*;
    use crate::testing::sample;

    #[test]
    fn groups_pages() {
        assert_eq!(by_count(5, 2), vec![vec![0, 1], vec![2, 3], vec![4]]);
        assert_eq!(by_count(3, usize::MAX), vec![vec![0, 1, 2]]);
        assert_eq!(
            by_starts(6, &[2, 4]),
            vec![vec![0, 1], vec![2, 3], vec![4, 5]]
        );
        assert_eq!(by_starts(4, &[0, 2, 2, 9]), vec![vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn writes_one_file_per_group() {
        let dir = std::env::temp_dir().join("pdfreader-split-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.pdf");
        sample(&src, 5);
        let files = split(&src, &dir, "a", &by_count(5, 2)).unwrap();
        let counts: Vec<usize> = files
            .iter()
            .map(|f| Document::load(f).unwrap().get_pages().len())
            .collect();
        assert_eq!(counts, [2, 2, 1]);
        assert!(split(&src, &dir, "a", &by_count(5, 2)).is_err());
        let one = dir.join("one.pdf");
        extract(&src, &one, &[4, 0]).unwrap();
        assert_eq!(Document::load(&one).unwrap().get_pages().len(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
