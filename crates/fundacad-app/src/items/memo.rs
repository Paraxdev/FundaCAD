//! A one slot cache: the last value and the key it was built from, rebuilt when a different key is asked for.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Equal when both hold the very same `Arc`s in the same order, so a freed and reused address never matches.
#[derive(Debug)]
pub struct Same<T>(pub Vec<Arc<T>>);

impl<T> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

pub struct Memo<K, V>(RefCell<Option<(K, Rc<V>)>>);

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self(RefCell::new(None))
    }
}

impl<K: PartialEq, V> Memo<K, V> {
    pub fn get(&self, key: K, build: impl FnOnce(&K) -> V) -> Rc<V> {
        // The slot is taken out so no borrow is held while `build` runs, it may reach this memo again.
        let held = self.0.borrow_mut().take();
        let value = match held {
            Some((k, v)) if k == key => v,
            _ => Rc::new(build(&key)),
        };
        *self.0.borrow_mut() = Some((key, value.clone()));
        value
    }
}

#[cfg(test)]
#[path = "memo_tests.rs"]
mod tests;
