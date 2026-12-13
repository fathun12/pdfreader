use pdfedit::{Caret, Id};

pub(super) struct Typing {
    pub id: Id,
    pub content: Vec<char>,
    pub caret: usize,
    pub anchor: usize,
    pub carets: Vec<Caret>,
    /// Titik klik yang menunggu tata letak pertama.
    pub click: Option<[f32; 2]>,
    goal: Option<f32>,
}

pub(super) enum Action {
    Pass,
    Done,
    Changed,
}

impl Typing {
    pub fn new(id: Id, content: &str, click: [f32; 2]) -> Self {
        Self {
            id,
            content: content.chars().collect(),
            caret: 0,
            anchor: 0,
            carets: Vec::new(),
            click: Some(click),
            goal: None,
        }
    }

    pub fn laid(&mut self, carets: Vec<Caret>) {
        self.carets = carets;
        if let Some(point) = self.click.take() {
            self.move_to(point, false);
        }
    }

    pub fn reset(&mut self, content: &str) {
        self.content = content.chars().collect();
        self.caret = self.caret.min(self.content.len());
        self.anchor = self.caret;
    }

    pub fn swap(&mut self, start: usize, len: usize, text: &str) {
        let end = (start + len).min(self.content.len());
        self.anchor = start.min(end);
        self.caret = end;
        self.replace(text);
    }

    pub fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    fn go(&mut self, to: usize, extend: bool) {
        self.caret = to.min(self.content.len());
        if !extend {
            self.anchor = self.caret;
        }
    }

    /// Caret di baris terdekat, lalu huruf terdekat di baris itu.
    pub fn move_to(&mut self, [x, y]: [f32; 2], extend: bool) {
        let gap = |c: &Caret| (y - (c.y + c.h / 2.0)).abs();
        let Some(line) = self
            .carets
            .iter()
            .min_by(|a, b| gap(a).total_cmp(&gap(b)))
            .map(|c| c.line)
        else {
            return;
        };
        if let Some(index) = self.nearest(line, x) {
            self.goal = None;
            self.go(index, extend);
        }
    }

    fn nearest(&self, line: usize, x: f32) -> Option<usize> {
        self.carets
            .iter()
            .enumerate()
            .filter(|(_, c)| c.line == line)
            .min_by(|a, b| (a.1.x - x).abs().total_cmp(&(b.1.x - x).abs()))
            .map(|(i, _)| i)
    }

    fn vertical(&mut self, down: bool, extend: bool) {
        let Some(now) = self.carets.get(self.caret).copied() else {
            return;
        };
        let x = self.goal.unwrap_or(now.x);
        let line = if down {
            Some(now.line + 1)
        } else {
            now.line.checked_sub(1)
        };
        if let Some(index) = line.and_then(|line| self.nearest(line, x)) {
            self.go(index, extend);
            self.goal = Some(x);
        }
    }

    fn side(&mut self, right: bool, extend: bool) {
        let logical = if right {
            self.caret + 1
        } else {
            self.caret.saturating_sub(1)
        };
        let Some(now) = self.carets.get(self.caret).copied() else {
            self.go(logical, extend);
            return;
        };
        let farther = |x: f32| {
            if right {
                x > now.x + 0.01
            } else {
                x < now.x - 0.01
            }
        };
        let found = self
            .carets
            .iter()
            .enumerate()
            .filter(|(i, c)| *i != self.caret && c.line == now.line && farther(c.x))
            .min_by(|a, b| (a.1.x - now.x).abs().total_cmp(&(b.1.x - now.x).abs()))
            .map(|(i, _)| i);
        self.go(found.unwrap_or(logical), extend);
    }

    fn line_edge(&mut self, last: bool, extend: bool) {
        let Some(line) = self.carets.get(self.caret).map(|c| c.line) else {
            return;
        };
        let x = if last { f32::MAX } else { f32::MIN };
        let mut same = self
            .carets
            .iter()
            .enumerate()
            .filter(|(_, c)| c.line == line);
        let found = if x > 0.0 {
            same.next_back()
        } else {
            same.next()
        };
        if let Some(index) = found.map(|(i, _)| i) {
            self.go(index, extend);
        }
    }

    fn replace(&mut self, text: &str) {
        let (lo, hi) = self.range();
        let new: Vec<char> = text.chars().collect();
        let end = lo + new.len();
        self.content.splice(lo..hi, new);
        self.go(end, false);
    }

    fn erase(&mut self, forward: bool) -> Action {
        if self.caret == self.anchor {
            if forward {
                self.anchor = (self.caret + 1).min(self.content.len());
            } else {
                self.anchor = self.caret.saturating_sub(1);
            }
        }
        if self.caret == self.anchor {
            return Action::Done;
        }
        self.replace("");
        Action::Changed
    }

    fn copy(&self) -> bool {
        let (lo, hi) = self.range();
        if lo == hi {
            return false;
        }
        let text: String = self.content[lo..hi].iter().collect();
        arboard::Clipboard::new().is_ok_and(|mut c| c.set_text(text).is_ok())
    }

    fn command(&mut self, letter: &str) -> Action {
        match letter {
            "a" => {
                self.anchor = 0;
                self.caret = self.content.len();
                Action::Done
            }
            "c" => {
                self.copy();
                Action::Done
            }
            "x" if self.copy() => {
                self.replace("");
                Action::Changed
            }
            "v" => {
                let pasted = arboard::Clipboard::new().and_then(|mut c| c.get_text());
                let Ok(text) = pasted else {
                    return Action::Done;
                };
                let text = text.replace("\r\n", "\n").replace(['\r', '\t'], " ");
                let clean: String = text
                    .chars()
                    .filter(|c| *c == '\n' || !c.is_control())
                    .collect();
                self.replace(&clean);
                Action::Changed
            }
            _ => Action::Pass,
        }
    }

    pub fn key(&mut self, name: &str, ctrl: bool, shift: bool) -> Action {
        if ctrl {
            return self.command(&name.to_lowercase());
        }
        if !matches!(name, "<up>" | "<down>") {
            self.goal = None;
        }
        let (lo, hi) = self.range();
        let collapse = !shift && lo != hi;
        match name {
            "<left>" if collapse => self.go(lo, false),
            "<right>" if collapse => self.go(hi, false),
            "<left>" => self.side(false, shift),
            "<right>" => self.side(true, shift),
            "<up>" => self.vertical(false, shift),
            "<down>" => self.vertical(true, shift),
            "<home>" => self.line_edge(false, shift),
            "<end>" => self.line_edge(true, shift),
            "<back>" => return self.erase(false),
            "<del>" => return self.erase(true),
            "<enter>" => {
                self.replace("\n");
                return Action::Changed;
            }
            text => {
                let special = |c: char| c.is_control() || ('\u{F700}'..='\u{F8FF}').contains(&c);
                if text.is_empty() || text.chars().any(special) {
                    return Action::Pass;
                }
                self.replace(text);
                return Action::Changed;
            }
        }
        Action::Done
    }
}
