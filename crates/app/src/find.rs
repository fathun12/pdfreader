use std::rc::Rc;

use engine::Hit;
use slint::{ModelRc, VecModel};

use crate::app::HitItem;

#[derive(Default)]
pub struct Find {
    query: String,
    hits: Vec<Hit>,
    current: Option<usize>,
    done: bool,
    model: Rc<VecModel<HitItem>>,
}

impl Find {
    pub fn model(&self) -> ModelRc<HitItem> {
        ModelRc::from(Rc::clone(&self.model))
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn repeats(&self, query: &str) -> bool {
        !query.is_empty() && query == self.query && !self.hits.is_empty()
    }

    pub fn begin(&mut self, query: String) {
        self.clear();
        self.query = query;
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.hits.clear();
        self.current = None;
        self.done = false;
        self.model.set_vec(Vec::new());
    }

    /// Hasil dari pencarian lama diabaikan. True bila hasil pertama baru terpilih.
    pub fn add(&mut self, query: &str, hits: Vec<Hit>) -> bool {
        if query != self.query {
            return false;
        }
        for hit in hits {
            self.model.push(HitItem {
                page: hit.page + 1,
                snippet: hit.snippet.clone().into(),
            });
            self.hits.push(hit);
        }
        let first = self.current.is_none() && !self.hits.is_empty();
        if first {
            self.current = Some(0);
        }
        first
    }

    pub fn finish(&mut self, query: &str) {
        if query == self.query {
            self.done = true;
        }
    }

    pub fn select(&mut self, row: usize) {
        if row < self.hits.len() {
            self.current = Some(row);
        }
    }

    pub fn step(&mut self, forward: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.current = Some(match (self.current, forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        });
    }

    pub fn current(&self) -> Option<&Hit> {
        self.hits.get(self.current?)
    }

    pub fn index(&self) -> i32 {
        self.current.map_or(-1, |i| i as i32)
    }

    pub fn status(&self) -> String {
        match (self.query.is_empty(), self.hits.len(), self.done) {
            (true, _, _) => String::new(),
            (false, 0, true) => "Tidak ditemukan".into(),
            (false, n, true) => format!("{n} hasil"),
            (false, n, false) => format!("Mencari… {n}"),
        }
    }
}
