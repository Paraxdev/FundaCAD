//! Thread local keys without Android's limit.
//!
//! Rust's std has no native thread locals on Android: each `thread_local!` takes a pthread key at its first use, a
//! process has 128 of them, and std aborts with "out of TLS keys" at the next one. The app and its crates hold far more
//! `thread_local!`s than that. Here any number of keys share one real key, whose value is the thread's table. `link.rs`
//! has the linker send the pthread calls here.
//!
//! Note: nothing here may use a `thread_local!`, or std types that might, since every one of them ends up in these calls.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
mod android;
#[cfg(test)]
mod tests;

use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicUsize, Ordering};

pub type Destructor = unsafe extern "C" fn(*mut c_void);

const KEYS: usize = 8192;
// POSIX asks for at least 4 passes over values that destructors set again, and std spends one on its own cleanup.
const PASSES: usize = 8;

extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn realloc(old: *mut c_void, size: usize) -> *mut c_void;
    fn free(old: *mut c_void);
}

struct Slot {
    /// Odd while the key exists. Each create and delete adds one, so a value of an earlier key is never read.
    age: AtomicUsize,
    destructor: AtomicUsize,
}

/// Every key of the process. Key 0 is never given out, std takes it for "none yet".
struct Keys([Slot; KEYS]);

impl Keys {
    const fn new() -> Self {
        Self([const { Slot { age: AtomicUsize::new(0), destructor: AtomicUsize::new(0) } }; KEYS])
    }

    fn create(&self, destructor: Option<Destructor>) -> Option<usize> {
        for (i, slot) in self.0.iter().enumerate().skip(1) {
            let age = slot.age.load(Ordering::Relaxed);
            if age % 2 == 0 && slot.age.compare_exchange(age, age + 1, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
                slot.destructor.store(destructor.map_or(0, |d| d as usize), Ordering::Release);
                return Some(i);
            }
        }
        None
    }

    fn delete(&self, key: usize) -> bool {
        self.age(key).is_some_and(|age| {
            self.0[key].age.compare_exchange(age, age + 1, Ordering::AcqRel, Ordering::Relaxed).is_ok()
        })
    }

    fn age(&self, key: usize) -> Option<usize> {
        let age = self.0.get(key)?.age.load(Ordering::Acquire);
        (age % 2 == 1).then_some(age)
    }

    fn destructor(&self, key: usize) -> Option<Destructor> {
        let d = self.0[key].destructor.load(Ordering::Acquire);
        // SAFETY: only `create` writes it, from a `Destructor`.
        (d != 0).then(|| unsafe { std::mem::transmute::<usize, Destructor>(d) })
    }
}

#[derive(Clone, Copy)]
struct Entry {
    age: usize,
    value: *mut c_void,
}

/// One thread's values.
struct Table {
    entries: *mut Entry,
    len: usize,
}

impl Table {
    fn alloc() -> Option<NonNull<Table>> {
        // SAFETY: all zero is an empty table.
        NonNull::new(unsafe { calloc(1, size_of::<Table>()) }.cast())
    }

    /// # Safety
    /// `table` came from `alloc` and is not used again.
    unsafe fn release(table: NonNull<Table>) {
        free((*table.as_ptr()).entries.cast());
        free(table.as_ptr().cast());
    }

    fn get(&self, keys: &Keys, key: usize) -> *mut c_void {
        if key >= self.len {
            return null_mut();
        }
        // SAFETY: `len` entries are allocated and written.
        let e = unsafe { *self.entries.add(key) };
        if keys.age(key) == Some(e.age) {
            e.value
        } else {
            null_mut()
        }
    }

    /// False without such a key or without memory.
    fn set(&mut self, keys: &Keys, key: usize, value: *mut c_void) -> bool {
        let Some(age) = keys.age(key) else { return false };
        if key >= self.len && (value.is_null() || !self.grow(key + 1)) {
            return value.is_null();
        }
        // SAFETY: `key` is below `len` here.
        unsafe { *self.entries.add(key) = Entry { age, value } };
        true
    }

    fn grow(&mut self, least: usize) -> bool {
        let len = least.next_power_of_two().max(64);
        // SAFETY: `entries` is null or came from here, and what is new is written before `len` covers it.
        unsafe {
            let entries = realloc(self.entries.cast(), len * size_of::<Entry>()).cast::<Entry>();
            if entries.is_null() {
                return false;
            }
            for i in self.len..len {
                entries.add(i).write(Entry { age: 0, value: null_mut() });
            }
            self.entries = entries;
        }
        self.len = len;
        true
    }

    /// Runs the destructors of what the thread still holds. They read and set values again, so no borrow of the table
    /// lives while one runs.
    ///
    /// # Safety
    /// `table` is this thread's, and stays until this returns.
    unsafe fn finish(table: NonNull<Table>, keys: &Keys) {
        let t = table.as_ptr();
        for _ in 0..PASSES {
            let mut ran = false;
            let mut key = 1;
            while key < (*t).len {
                let value = (*t).get(keys, key);
                let run = keys.destructor(key);
                // Read again after the destructor, which could be the one of a newer key.
                let same = !value.is_null() && (*t).get(keys, key) == value;
                if let Some(run) = run.filter(|_| same) {
                    (*(*t).entries.add(key)).value = null_mut();
                    run(value);
                    ran = true;
                }
                key += 1;
            }
            if !ran {
                return;
            }
        }
    }
}
