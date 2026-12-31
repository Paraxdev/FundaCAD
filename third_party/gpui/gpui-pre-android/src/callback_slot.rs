// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! A callback that may be re-registered, or withdrawn, while it runs.

use std::cell::{Cell, RefCell};

/// Holds a callback GPUI registers on a window. `with` takes it out for the duration of the call,
/// so the callback can call back into the platform (which may replace it) without a double
/// borrow, and a replacement made during the call wins over the callback that was running.
pub(crate) struct CallbackSlot<T> {
    value: RefCell<Option<T>>,
    generation: Cell<u64>,
}

impl<T> Default for CallbackSlot<T> {
    fn default() -> Self {
        Self { value: RefCell::new(None), generation: Cell::new(0) }
    }
}

impl<T> CallbackSlot<T> {
    pub(crate) fn set(&self, value: T) {
        self.generation.set(self.generation.get().wrapping_add(1));
        drop(self.value.replace(Some(value)));
    }

    pub(crate) fn take(&self) -> Option<T> {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.value.borrow_mut().take()
    }

    pub(crate) fn with<R>(&self, callback: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut value = self.value.borrow_mut().take()?;
        let generation = self.generation.get();
        let result = callback(&mut value);
        // Do not resurrect a handler that application code replaced or removed.
        if self.generation.get() == generation {
            drop(self.value.replace(Some(value)));
        }
        Some(result)
    }
}
