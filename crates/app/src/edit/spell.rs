#![allow(unused_unsafe)]

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Globalization::{
    ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};

const LANGUAGES: [&str; 2] = ["id-ID", "en-US"];
const SUGGESTED: usize = 5;
const SUGGESTING: usize = 8;

pub(super) struct Flag {
    pub start: usize,
    pub len: usize,
    pub word: String,
    pub words: Vec<String>,
}

pub(super) struct Checker {
    checker: ISpellChecker,
}

fn chars(text: &str, start: u32, len: u32) -> Option<(usize, usize)> {
    let end = start.checked_add(len)?;
    let (mut unit, mut from, mut to) = (0u32, None, None);
    for (i, c) in text.chars().enumerate() {
        if unit == start {
            from = Some(i);
        }
        if unit == end {
            to = Some(i);
        }
        unit += c.len_utf16() as u32;
    }
    let count = text.chars().count();
    if unit == start {
        from = from.or(Some(count));
    }
    if unit == end {
        to = Some(count);
    }
    let from = from?;
    Some((from, to?.checked_sub(from)?))
}

impl Checker {
    pub fn new() -> Option<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let factory: ISpellCheckerFactory =
                CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            for tag in LANGUAGES {
                let name = HSTRING::from(tag);
                if factory.IsSupported(&name).is_ok_and(|b| b.as_bool()) {
                    let checker = factory.CreateSpellChecker(&name).ok()?;
                    return Some(Self { checker });
                }
            }
        }
        None
    }

    pub fn flags(&self, text: &str) -> Vec<Flag> {
        let mut out = Vec::new();
        let Ok(errors) = (unsafe { self.checker.Check(&HSTRING::from(text)) }) else {
            return out;
        };
        loop {
            let mut slot: Option<ISpellingError> = None;
            if unsafe { errors.Next(&mut slot) }.is_err() {
                break;
            }
            let Some(error) = slot else {
                break;
            };
            let start = unsafe { error.StartIndex() };
            let len = unsafe { error.Length() };
            let (Ok(start), Ok(len)) = (start, len) else {
                continue;
            };
            let Some((start, len)) = chars(text, start, len) else {
                continue;
            };
            let word: String = text.chars().skip(start).take(len).collect();
            let words = if out.len() < SUGGESTING {
                self.suggest(&word)
            } else {
                Vec::new()
            };
            out.push(Flag {
                start,
                len,
                word,
                words,
            });
        }
        out
    }

    fn suggest(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        let Ok(list) = (unsafe { self.checker.Suggest(&HSTRING::from(word)) }) else {
            return out;
        };
        while out.len() < SUGGESTED {
            let mut slot = [PWSTR::null()];
            let mut got = 0u32;
            let result = unsafe { list.Next(&mut slot, Some(&raw mut got)) };
            if result.is_err() || got == 0 {
                break;
            }
            out.extend(unsafe { slot[0].to_string() }.ok());
            unsafe { CoTaskMemFree(Some(slot[0].0.cast_const().cast())) };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::chars;

    #[test]
    fn utf16_offsets_become_char_offsets() {
        assert_eq!(chars("a\u{1F600} xb", 4, 2), Some((3, 2)));
        assert_eq!(chars("halo", 0, 4), Some((0, 4)));
    }
}
