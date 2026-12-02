//! LRU of generated columns so an edit stays in memory across unload.

use std::collections::{HashMap, VecDeque};

use crate::chunk::Chunk;

pub struct ChunkCache {
    cap: usize,
    order: VecDeque<(i32, i32)>,
    map: HashMap<(i32, i32), Chunk>,
}

impl ChunkCache {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), order: VecDeque::new(), map: HashMap::new() }
    }

    pub fn insert(&mut self, chunk: Chunk) {
        let key = (chunk.cq, chunk.cr);
        if self.map.contains_key(&key) {
            self.order.retain(|k| *k != key);
        }
        self.order.push_back(key);
        self.map.insert(key, chunk);
        while self.map.len() > self.cap {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }

    pub fn get(&mut self, cq: i32, cr: i32) -> Option<&Chunk> {
        let key = (cq, cr);
        if !self.map.contains_key(&key) {
            return None;
        }
        self.order.retain(|k| *k != key);
        self.order.push_back(key);
        self.map.get(&key)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn contains(&self, cq: i32, cr: i32) -> bool {
        self.map.contains_key(&(cq, cr))
    }

    pub fn clone_of(&mut self, cq: i32, cr: i32) -> Option<Chunk> {
        self.get(cq, cr).cloned()
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_survives_unload_until_the_cache_evicts_it() {
        let mut cache = ChunkCache::new(2);
        let mut a = Chunk::blank(0, 0);
        a.set(1, 40, 2, 9);
        cache.insert(a);
        cache.insert(Chunk::blank(1, 0));
        assert_eq!(cache.get(0, 0).unwrap().get(1, 40, 2), 9);
        cache.insert(Chunk::blank(2, 0));
        assert!(!cache.contains(1, 0), "oldest column leaves");
        assert!(cache.contains(0, 0), "a fresh get keeps the edited column");
    }

    #[test]
    fn switching_worlds_never_returns_the_previous_columns() {
        let mut cache = ChunkCache::new(8);
        let mut sky = Chunk::blank(4, 4);
        sky.set(2, 20, 2, 7);
        cache.insert(sky);
        cache.clear();
        assert!(cache.clone_of(4, 4).is_none());
        assert_eq!(cache.len(), 0);
    }
}
