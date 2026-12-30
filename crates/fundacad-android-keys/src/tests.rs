use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};

use super::{Keys, Table, KEYS};

fn keys() -> &'static Keys {
    Box::leak(Box::new(Keys::new()))
}

fn p(n: usize) -> *mut c_void {
    n as *mut c_void
}

fn table() -> &'static mut Table {
    unsafe { &mut *Table::alloc().unwrap().as_ptr() }
}

#[test]
fn far_more_keys_than_android_has_hold_their_own_values() {
    let (k, t) = (keys(), table());
    let all: Vec<usize> = (0..1000).map(|_| k.create(None).unwrap()).collect();
    assert_eq!((all[0], all[999]), (1, 1000));
    for &i in &all {
        assert!(t.set(k, i, p(i * 8)));
    }
    assert!(all.iter().all(|&i| t.get(k, i) == p(i * 8)));
}

#[test]
fn an_unset_or_unknown_key_reads_null() {
    let (k, t) = (keys(), table());
    let a = k.create(None).unwrap();
    assert_eq!((t.get(k, a), t.get(k, 0), t.get(k, KEYS), t.get(k, usize::MAX)), (p(0), p(0), p(0), p(0)));
    assert!(!t.set(k, a + 1, p(8)));
    assert!(t.set(k, a, null_mut()));
    assert_eq!(t.len, 0);
}

#[test]
fn a_key_that_comes_back_does_not_show_the_earlier_ones_value() {
    let (k, t) = (keys(), table());
    let a = k.create(None).unwrap();
    t.set(k, a, p(8));
    assert!(k.delete(a));
    assert!(!k.delete(a));
    assert_eq!(t.get(k, a), p(0));
    assert_eq!(k.create(None), Some(a));
    assert_eq!(t.get(k, a), p(0));
}

#[test]
fn running_out_is_an_answer() {
    let k = keys();
    assert_eq!(std::iter::from_fn(|| k.create(None)).count(), KEYS - 1);
    k.delete(7);
    assert_eq!(k.create(None), Some(7));
}

#[test]
fn two_threads_never_get_the_same_key() {
    let k = keys();
    let mut got: Vec<usize> = std::thread::scope(|s| {
        let t: Vec<_> =
            (0..4).map(|_| s.spawn(|| (0..500).map(|_| k.create(None).unwrap()).collect::<Vec<_>>())).collect();
        t.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    got.sort();
    got.dedup();
    assert_eq!(got.len(), 2000);
}

type State = (NonNull<Table>, &'static Keys, usize, usize, Vec<usize>);

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
}

unsafe extern "C" fn first(v: *mut c_void) {
    let mut s = STATE.take().unwrap();
    s.4.push(v as usize);
    // Sets a value far past the table's end, which moves it, and one of a key that already had its turn.
    if v as usize == 8 {
        assert!((*s.0.as_ptr()).set(s.1, s.3, p(24)));
        assert!((*s.0.as_ptr()).set(s.1, s.2, p(16)));
    }
    STATE.set(Some(s));
}

#[test]
fn destructors_run_again_for_values_set_while_they_run() {
    let k = keys();
    let a = k.create(Some(first)).unwrap();
    let plain = k.create(None).unwrap();
    let far = (0..500).map(|_| k.create(Some(first)).unwrap()).last().unwrap();
    let t = Table::alloc().unwrap();
    unsafe {
        (*t.as_ptr()).set(k, a, p(8));
        (*t.as_ptr()).set(k, plain, p(40));
        STATE.set(Some((t, k, a, far, vec![])));
        Table::finish(t, k);
        assert_eq!(STATE.take().unwrap().4, [8, 24, 16]);
        assert_eq!(((*t.as_ptr()).get(k, plain), (*t.as_ptr()).get(k, a)), (p(40), p(0)));
        Table::release(t);
    }
}

unsafe extern "C" fn again(v: *mut c_void) {
    let mut s = STATE.take().unwrap();
    s.4.push(v as usize);
    (*s.0.as_ptr()).set(s.1, s.2, v);
    STATE.set(Some(s));
}

#[test]
fn a_destructor_that_always_sets_its_value_again_ends() {
    let k = keys();
    let a = k.create(Some(again)).unwrap();
    let t = Table::alloc().unwrap();
    unsafe {
        (*t.as_ptr()).set(k, a, p(8));
        STATE.set(Some((t, k, a, 0, vec![])));
        Table::finish(t, k);
        assert_eq!(STATE.take().unwrap().4.len(), super::PASSES);
        Table::release(t);
    }
}
