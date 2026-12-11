use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use crate::render::{PageBitmap, Task};

pub(crate) type Key = Task;

pub(crate) struct PageCache {
    budget: usize,
    used: usize,
    map: HashMap<Key, Arc<PageBitmap>>,
    order: VecDeque<Key>,
}

impl PageCache {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            budget,
            used: 0,
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub(crate) fn get(&mut self, key: Key) -> Option<Arc<PageBitmap>> {
        let hit = Arc::clone(self.map.get(&key)?);
        self.order.retain(|k| *k != key);
        self.order.push_back(key);
        Some(hit)
    }

    pub(crate) fn insert(&mut self, key: Key, bitmap: Arc<PageBitmap>) {
        self.remove(key);
        self.used += bitmap.rgba.len();
        self.map.insert(key, bitmap);
        self.order.push_back(key);
        while self.used > self.budget && self.order.len() > 1 {
            if let Some(oldest) = self.order.front().copied() {
                self.remove(oldest);
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.used = 0;
    }

    fn remove(&mut self, key: Key) {
        if let Some(old) = self.map.remove(&key) {
            self.used -= old.rgba.len();
            self.order.retain(|k| *k != key);
        }
    }
}
