use crate::ranges;

pub type Groups = Vec<Vec<usize>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ranges,
    Count,
    Bookmarks,
    Extract,
}

impl Mode {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "ranges" => Some(Self::Ranges),
            "count" => Some(Self::Count),
            "bookmarks" => Some(Self::Bookmarks),
            "extract" => Some(Self::Extract),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Ranges => "ranges",
            Self::Count => "count",
            Self::Bookmarks => "bookmarks",
            Self::Extract => "extract",
        }
    }
}

/// Mode pecah/ekstrak: pilihan mode, isian, dan kelompok halaman hasilnya.
pub struct Splitter {
    mode: Mode,
    text: String,
    pages: usize,
    /// Halaman (dari 0) tujuan bookmark tingkat atas.
    tops: Vec<usize>,
    busy: bool,
}

impl Splitter {
    pub fn new(pages: usize, tops: Vec<usize>) -> Self {
        Self {
            mode: Mode::Ranges,
            text: String::new(),
            pages,
            tops,
            busy: false,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.text.clear();
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
    }

    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Isian masih kosong pada mode yang butuh isian: kesalahannya hanya petunjuk.
    pub fn blank(&self) -> bool {
        self.mode != Mode::Bookmarks && self.text.trim().is_empty()
    }

    /// Kelompok halaman (dari 0), satu kelompok per file hasil.
    pub fn plan(&self) -> Result<Groups, String> {
        let text = self.text.trim();
        match self.mode {
            Mode::Ranges => {
                required(text, "Isi rentang, mis. 1-3, 4-6")?;
                ranges::groups(text, self.pages)
            }
            Mode::Count => {
                let per = text
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or("Isi jumlah halaman per file, mis. 10")?;
                Ok(pdfops::by_count(self.pages, per))
            }
            Mode::Bookmarks if self.tops.is_empty() => Err("Dokumen tidak punya bookmark".into()),
            Mode::Bookmarks => Ok(pdfops::by_starts(self.pages, &self.tops)),
            Mode::Extract => {
                required(text, "Isi halaman, mis. 1-3, 5")?;
                Ok(vec![ranges::parse(text, self.pages)?])
            }
        }
    }

    /// Kelompok yang siap dijalankan; None bila belum valid atau sedang bekerja.
    pub fn groups(&self) -> Option<Groups> {
        if self.busy {
            return None;
        }
        self.plan().ok()
    }
}

fn required(text: &str, hint: &str) -> Result<(), String> {
    if text.is_empty() {
        Err(hint.to_string())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splitter(mode: Mode, text: &str) -> Splitter {
        let mut s = Splitter::new(6, vec![2, 4]);
        s.set_mode(mode);
        s.set_text(text);
        s
    }

    #[test]
    fn plans_each_mode() {
        assert_eq!(
            splitter(Mode::Ranges, "1-2, 5").plan(),
            Ok(vec![vec![0, 1], vec![4]])
        );
        assert_eq!(
            splitter(Mode::Count, "4").plan(),
            Ok(vec![vec![0, 1, 2, 3], vec![4, 5]])
        );
        assert_eq!(
            splitter(Mode::Bookmarks, "").plan(),
            Ok(vec![vec![0, 1], vec![2, 3], vec![4, 5]])
        );
        assert_eq!(splitter(Mode::Extract, "6, 1").plan(), Ok(vec![vec![5, 0]]));
    }

    #[test]
    fn rejects_bad_input() {
        let bad = [
            (Mode::Ranges, ""),
            (Mode::Ranges, "9"),
            (Mode::Count, "0"),
            (Mode::Count, "x"),
            (Mode::Extract, ""),
            (Mode::Extract, "1,1"),
        ];
        for (mode, text) in bad {
            assert!(splitter(mode, text).plan().is_err(), "{text}");
        }
        let mut none = Splitter::new(6, Vec::new());
        none.set_mode(Mode::Bookmarks);
        assert!(none.plan().is_err());
    }
}
