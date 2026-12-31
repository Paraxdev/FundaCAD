//! A small least recently used map for decoded previews.

#[cfg(test)]
#[path = "lru_tests.rs"]
mod tests;

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;

// 100 KB per decoded 160 px BGRA image, so 32 MB at most. More than the shipped materials, whose tiles would push
// each other out otherwise.
pub const CAP: usize = 320;

pub struct Lru<K, V> {
    cap: usize,
    map: HashMap<K, V>,
    // Oldest first. A linear scan on refresh is cheaper than a linked list at this size.
    order: VecDeque<K>,
}

impl<K: Eq + Hash + Clone, V> Lru<K, V> {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), map: HashMap::new(), order: VecDeque::new() }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn cap(&self) -> usize {
        self.cap
    }

    pub fn contains(&self, key: &K) -> bool {
        self.map.contains_key(key)
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        if self.map.contains_key(key) {
            self.touch(key);
        }
        self.map.get(key)
    }

    /// Returns the entry evicted to make room, so the caller can free what it holds elsewhere.
    pub fn insert(&mut self, key: K, value: V) -> Option<(K, V)> {
        if self.map.insert(key.clone(), value).is_some() {
            self.touch(&key);
            return None;
        }
        self.order.push_back(key);
        if self.map.len() <= self.cap {
            return None;
        }
        let old = self.order.pop_front()?;
        self.map.remove(&old).map(|v| (old, v))
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.order.retain(|k| k != key);
        self.map.remove(key)
    }

    #[cfg(test)]
    fn order(&self) -> Vec<&K> {
        self.order.iter().collect()
    }

    fn touch(&mut self, key: &K) {
        if let Some(i) = self.order.iter().position(|k| k == key) {
            if let Some(k) = self.order.remove(i) {
                self.order.push_back(k);
            }
        }
    }
}
