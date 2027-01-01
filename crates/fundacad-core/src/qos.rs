//! What a thread's work is worth to the scheduler: macOS picks the cores and Windows the order by it. Elsewhere nothing
//! changes, Linux lets a thread lower its nice value but not raise it again.

use std::marker::PhantomData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Someone waits for it. macOS user initiated, Windows without the power throttling of processes with no window.
    Waited,
    /// Long work beside which the app stays in use. macOS utility, Windows below normal priority.
    Background,
}

/// Gives the thread its former class back when dropped, on the thread that made it.
#[must_use]
pub struct Held(Option<os::Class>, PhantomData<*const ()>);

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(was) = self.0 {
            os::set(was);
        }
    }
}

/// Puts the calling thread in `class` until the guard drops.
pub fn enter(class: Class) -> Held {
    let was = os::current();
    os::set(os::of(class));
    Held(was, PhantomData)
}

/// Puts the calling thread in `class` for good.
pub fn set(class: Class) {
    os::set(os::of(class));
}

/// Whether the calling thread is in `class`, true where the system has no such classes.
pub fn holds(class: Class) -> bool {
    os::current().is_none_or(|c| c == os::of(class))
}

#[cfg(target_vendor = "apple")]
mod os {
    pub type Class = u32;
    pub const USER_INITIATED: Class = 0x19;
    pub const UTILITY: Class = 0x11;

    unsafe extern "C" {
        fn qos_class_self() -> u32;
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }

    pub fn of(c: super::Class) -> Class {
        match c {
            super::Class::Waited => USER_INITIATED,
            super::Class::Background => UTILITY,
        }
    }

    pub fn current() -> Option<Class> {
        // 0 is unspecified, which cannot be set again.
        Some(unsafe { qos_class_self() }).filter(|c| *c != 0)
    }

    pub fn set(c: Class) {
        unsafe { pthread_set_qos_class_self_np(c, 0) };
    }
}

#[cfg(windows)]
mod os {
    /// The priority, and the throttling's control and state masks.
    pub type Class = (i32, u32, u32);
    pub const BELOW_NORMAL: i32 = -1;
    const POWER_THROTTLING: i32 = 3;
    const EXECUTION_SPEED: u32 = 1;
    const ERROR_RETURN: i32 = i32::MAX;

    #[repr(C)]
    struct Throttling {
        version: u32,
        control: u32,
        state: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadPriority(thread: isize) -> i32;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        fn GetThreadInformation(thread: isize, class: i32, info: *mut Throttling, size: u32) -> i32;
        fn SetThreadInformation(thread: isize, class: i32, info: *const Throttling, size: u32) -> i32;
    }

    pub fn of(c: super::Class) -> Class {
        match c {
            super::Class::Waited => (0, EXECUTION_SPEED, 0),
            // Not throttled by hand: on a laptop that holds the work on the slow cores however idle the fast ones are.
            super::Class::Background => (BELOW_NORMAL, 0, 0),
        }
    }

    pub fn current() -> Option<Class> {
        let mut t = Throttling { version: 1, control: 0, state: 0 };
        let size = size_of::<Throttling>() as u32;
        let priority = unsafe { GetThreadPriority(GetCurrentThread()) };
        // Windows 10 before 1709 has no thread throttling, its masks then stay at the system's choice.
        unsafe { GetThreadInformation(GetCurrentThread(), POWER_THROTTLING, &mut t, size) };
        (priority != ERROR_RETURN).then_some((priority, t.control, t.state))
    }

    pub fn set((priority, control, state): Class) {
        let t = Throttling { version: 1, control, state };
        unsafe {
            SetThreadPriority(GetCurrentThread(), priority);
            SetThreadInformation(GetCurrentThread(), POWER_THROTTLING, &t, size_of::<Throttling>() as u32);
        }
    }
}

#[cfg(not(any(target_vendor = "apple", windows)))]
mod os {
    pub type Class = ();

    pub fn of(_: super::Class) -> Class {}

    pub fn current() -> Option<Class> {
        None
    }

    pub fn set(_: Class) {}
}

#[cfg(test)]
#[path = "qos_tests.rs"]
mod tests;
