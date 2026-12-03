use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::{Memo, Same};

#[test]
fn the_same_key_builds_once_and_hands_back_the_same_value() {
    let memo: Memo<(u64, &str), Vec<String>> = Memo::default();
    let builds = Cell::new(0);
    let build = |k: &(u64, &str)| {
        builds.set(builds.get() + 1);
        vec![format!("{}:{}", k.0, k.1); 3]
    };
    let first = memo.get((7, "b12"), build);
    let second = memo.get((7, "b12"), build);
    assert_eq!(builds.get(), 1);
    assert!(Rc::ptr_eq(&first, &second));
    assert_eq!(*second, vec!["7:b12".to_string(), "7:b12".to_string(), "7:b12".to_string()]);
}

#[test]
fn two_keys_share_one_slot_and_each_switch_rebuilds() {
    let memo: Memo<u64, String> = Memo::default();
    let builds = Cell::new(0);
    let build = |k: &u64| {
        builds.set(builds.get() + 1);
        format!("doc {k}")
    };
    assert_eq!(*memo.get(3, build), "doc 3");
    assert_eq!(*memo.get(11, build), "doc 11");
    assert_eq!(*memo.get(3, build), "doc 3");
    assert_eq!(builds.get(), 3);
    assert_eq!(*memo.get(3, build), "doc 3");
    assert_eq!(builds.get(), 3);
}

#[test]
fn the_build_reads_the_key_it_is_given() {
    let memo: Memo<Vec<i32>, i32> = Memo::default();
    assert_eq!(*memo.get(vec![4, -9, 23], |k| k.iter().sum()), 18);
    assert_eq!(*memo.get(vec![], |k| k.iter().sum()), 0);
}

#[test]
fn a_build_may_read_the_memo_it_fills() {
    let memo: Memo<u64, u64> = Memo::default();
    memo.get(5, |k| *k * 2);
    let inner = memo.get(8, |k| *memo.get(*k + 1, |j| *j * 3) + 1);
    assert_eq!(*inner, 28);
    assert_eq!(*memo.get(8, |_| 0), 28);
}

#[test]
fn same_holds_when_the_arcs_are_the_same_ones() {
    let a = Arc::new("b7".to_string());
    let b = Arc::new("b12".to_string());
    assert_eq!(Same(vec![a.clone(), b.clone()]), Same(vec![a.clone(), b.clone()]));
    assert_eq!(Same::<String>(vec![]), Same(vec![]));
}

#[test]
fn same_fails_on_a_real_copy_a_length_or_an_order_change() {
    let a = Arc::new("b7".to_string());
    let b = Arc::new("b12".to_string());
    let copy = Arc::new((*a).clone());
    assert_eq!(*copy, *a);
    assert_ne!(Same(vec![a.clone(), b.clone()]), Same(vec![copy, b.clone()]));
    assert_ne!(Same(vec![]), Same(vec![a.clone()]));
    assert_ne!(Same(vec![a.clone()]), Same(vec![a.clone(), b.clone()]));
    assert_ne!(Same(vec![a.clone(), b.clone()]), Same(vec![b, a]));
}
