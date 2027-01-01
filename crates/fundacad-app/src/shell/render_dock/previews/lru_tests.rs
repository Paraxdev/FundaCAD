use super::{Lru, CAP};

fn filled(cap: usize, keys: &[&'static str]) -> Lru<&'static str, u32> {
    let mut lru = Lru::new(cap);
    for (i, k) in keys.iter().enumerate() {
        lru.insert(*k, 10 + i as u32 * 7);
    }
    lru
}

#[test]
fn the_cap_holds_the_whole_starter_library_with_room() {
    assert_eq!(CAP, 320);
}

#[test]
fn an_empty_cache_finds_nothing() {
    let mut lru: Lru<&str, u32> = Lru::new(3);
    assert_eq!(lru.get(&"glass"), None);
    assert_eq!(lru.len(), 0);
    assert!(lru.is_empty());
    assert_eq!(lru.order(), Vec::<&&str>::new());
}

#[test]
fn one_entry_is_found_and_counted() {
    let mut lru = filled(3, &["glass"]);
    assert_eq!(lru.get(&"glass"), Some(&10));
    assert_eq!(lru.get(&"chrome"), None);
    assert!(!lru.is_empty());
    assert_eq!(lru.order(), vec![&"glass"]);
}

#[test]
fn inserting_past_the_cap_evicts_the_least_recent() {
    let mut lru = filled(3, &["glass", "chrome", "jade"]);
    assert_eq!(lru.insert("gold", 99), Some(("glass", 10)));
    assert_eq!(lru.order(), vec![&"chrome", &"jade", &"gold"]);
    assert_eq!(lru.get(&"glass"), None);
}

#[test]
fn filling_exactly_to_the_cap_evicts_nothing() {
    let mut lru = filled(3, &["glass", "chrome"]);
    assert_eq!(lru.insert("jade", 5), None);
    assert_eq!(lru.len(), 3);
}

#[test]
fn get_refreshes_the_order_so_a_shown_tile_survives() {
    let mut lru = filled(3, &["glass", "chrome", "jade"]);
    assert_eq!(lru.get(&"glass"), Some(&10));
    assert_eq!(lru.insert("gold", 99), Some(("chrome", 17)));
    assert_eq!(lru.order(), vec![&"jade", &"glass", &"gold"]);
}

#[test]
fn a_miss_does_not_change_the_order() {
    let mut lru = filled(3, &["glass", "chrome"]);
    assert_eq!(lru.get(&"gold"), None);
    assert_eq!(lru.order(), vec![&"glass", &"chrome"]);
}

#[test]
fn replacing_a_key_keeps_the_size_and_makes_it_newest() {
    let mut lru = filled(3, &["glass", "chrome", "jade"]);
    assert_eq!(lru.insert("glass", 42), None);
    assert_eq!(lru.len(), 3);
    assert_eq!(lru.order(), vec![&"chrome", &"jade", &"glass"]);
    assert_eq!(lru.get(&"glass"), Some(&42));
}

#[test]
fn cap_one_keeps_only_the_latest() {
    let mut lru = filled(1, &["glass"]);
    assert_eq!(lru.insert("chrome", 3), Some(("glass", 10)));
    assert_eq!(lru.insert("chrome", 4), None);
    assert_eq!(lru.order(), vec![&"chrome"]);
    assert_eq!(lru.get(&"chrome"), Some(&4));
}

#[test]
fn cap_zero_acts_as_cap_one() {
    let mut lru = filled(0, &["glass"]);
    assert_eq!(lru.get(&"glass"), Some(&10));
    assert_eq!(lru.insert("chrome", 3), Some(("glass", 10)));
    assert_eq!(lru.len(), 1);
}

#[test]
fn many_inserts_keep_the_newest_cap_entries_in_order() {
    let mut lru: Lru<u32, u32> = Lru::new(CAP);
    let mut evicted = Vec::new();
    let (cap, all) = (CAP as u32, CAP as u32 + 154);
    for k in 0..all {
        evicted.extend(lru.insert(k, k * 3 + 1));
    }
    assert_eq!(evicted, (0..154).map(|k| (k, k * 3 + 1)).collect::<Vec<_>>());
    let kept: Vec<u32> = (154..all).collect();
    assert_eq!(kept.len() as u32, cap);
    assert_eq!(lru.order(), kept.iter().collect::<Vec<_>>());
    assert_eq!(lru.get(&153), None);
    assert_eq!(lru.get(&154), Some(&463));
}

#[test]
fn a_removed_entry_leaves_its_place_free() {
    let mut lru = filled(3, &["glass", "chrome", "jade"]);
    assert_eq!((lru.remove(&"chrome"), lru.remove(&"chrome")), (Some(17), None));
    assert_eq!(lru.insert("gold", 99), None);
    assert_eq!(lru.order(), vec![&"glass", &"jade", &"gold"]);
}
