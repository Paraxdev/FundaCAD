use std::ffi::{c_int, c_void};
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Destructor, Keys, Table};

const EAGAIN: c_int = 11;
const EINVAL: c_int = 22;

extern "C" {
    fn __real_pthread_key_create(key: *mut c_int, destructor: Option<Destructor>) -> c_int;
    fn __real_pthread_key_delete(key: c_int) -> c_int;
    fn __real_pthread_getspecific(key: c_int) -> *mut c_void;
    fn __real_pthread_setspecific(key: c_int, value: *const c_void) -> c_int;
    // Not std's, which may use thread locals of its own.
    fn abort() -> !;
}

static ALL: Keys = Keys::new();
/// The one real key plus one, 0 before the first use.
static REAL: AtomicUsize = AtomicUsize::new(0);

fn real() -> Option<c_int> {
    let have = REAL.load(Ordering::Acquire);
    if have != 0 {
        return Some((have - 1) as u32 as c_int);
    }
    let mut key = 0;
    // SAFETY: plain calls of the C library, a key that lost the race was never used.
    unsafe {
        if __real_pthread_key_create(&mut key, Some(thread_end)) != 0 {
            return None;
        }
        match REAL.compare_exchange(0, key as u32 as usize + 1, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => Some(key),
            Err(won) => {
                __real_pthread_key_delete(key);
                Some((won - 1) as u32 as c_int)
            }
        }
    }
}

unsafe extern "C" fn thread_end(table: *mut c_void) {
    let (Some(real), Some(table)) = (real(), NonNull::new(table.cast::<Table>())) else { return };
    // The C library cleared it before this call, and the destructors still look their values up.
    __real_pthread_setspecific(real, table.as_ptr().cast());
    Table::finish(table, &ALL);
    __real_pthread_setspecific(real, null_mut());
    Table::release(table);
}

#[no_mangle]
unsafe extern "C" fn __wrap_pthread_key_create(key: *mut c_int, destructor: Option<Destructor>) -> c_int {
    match real().and_then(|_| ALL.create(destructor)) {
        Some(k) => {
            *key = k as c_int;
            0
        }
        None => EAGAIN,
    }
}

#[no_mangle]
unsafe extern "C" fn __wrap_pthread_key_delete(key: c_int) -> c_int {
    if ALL.delete(key as usize) {
        0
    } else {
        EINVAL
    }
}

#[no_mangle]
unsafe extern "C" fn __wrap_pthread_getspecific(key: c_int) -> *mut c_void {
    let Some(real) = real() else { return null_mut() };
    match NonNull::new(__real_pthread_getspecific(real).cast::<Table>()) {
        Some(t) => (*t.as_ptr()).get(&ALL, key as usize),
        None => null_mut(),
    }
}

// Note: a value that cannot be kept ends the program. std ignores the error, and its thread locals would start anew at
// every access.
#[no_mangle]
unsafe extern "C" fn __wrap_pthread_setspecific(key: c_int, value: *const c_void) -> c_int {
    let key = key as usize;
    if ALL.age(key).is_none() {
        return EINVAL;
    }
    let Some(real) = real() else { return EINVAL };
    let table = match NonNull::new(__real_pthread_getspecific(real).cast::<Table>()) {
        Some(t) => t,
        None if value.is_null() => return 0,
        None => {
            let Some(t) = Table::alloc() else { abort() };
            if __real_pthread_setspecific(real, t.as_ptr().cast()) != 0 {
                abort();
            }
            t
        }
    };
    if !(*table.as_ptr()).set(&ALL, key, value.cast_mut()) {
        abort();
    }
    0
}
