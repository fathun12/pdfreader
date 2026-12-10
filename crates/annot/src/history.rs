use crate::model::Annotation;

struct Change {
    id: u64,
    before: Option<Annotation>,
    after: Option<Annotation>,
}

/// Satu kelompok perubahan = satu aksi pengguna.
#[derive(Default)]
pub(crate) struct History {
    done: Vec<Vec<Change>>,
    undone: Vec<Vec<Change>>,
    open: bool,
}

/// Keadaan yang harus dipasang: id dan isinya (None = tidak ada).
pub(crate) type States = Vec<(u64, Option<Annotation>)>;

impl History {
    pub fn begin(&mut self) {
        self.open = false;
    }

    pub fn record(&mut self, id: u64, before: Option<Annotation>, after: Option<Annotation>) {
        self.undone.clear();
        if !self.open {
            self.done.push(Vec::new());
            self.open = true;
        }
        let Some(group) = self.done.last_mut() else {
            return;
        };
        match group.iter().position(|c| c.id == id) {
            Some(i) => {
                group[i].after = after;
                if group[i].before == group[i].after {
                    group.remove(i);
                }
            }
            None => group.push(Change { id, before, after }),
        }
        if group.is_empty() {
            self.done.pop();
            self.open = false;
        }
    }

    pub fn undo(&mut self) -> States {
        self.open = false;
        let Some(group) = self.done.pop() else {
            return Vec::new();
        };
        let states = group
            .iter()
            .rev()
            .map(|c| (c.id, c.before.clone()))
            .collect();
        self.undone.push(group);
        states
    }

    pub fn redo(&mut self) -> States {
        self.open = false;
        let Some(group) = self.undone.pop() else {
            return Vec::new();
        };
        let states = group.iter().map(|c| (c.id, c.after.clone())).collect();
        self.done.push(group);
        states
    }
}
