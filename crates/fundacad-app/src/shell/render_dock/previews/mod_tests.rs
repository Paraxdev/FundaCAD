use std::sync::Arc;

use super::{of_material, of_place, Cache, Shown, Subject, Want};
use crate::viewport::material::Finish;
use crate::viewport::stage::Place;
use crate::viewport::trace::rooms::Room;

const DOC_A: (u64, u64) = (7, 3);

fn entry(key: &str, color: u32) -> Want {
    (key.to_string(), Subject::Material(Arc::new(Finish { roughness: 0.37, ..Finish::plain(color) })))
}

fn keys(list: &Option<Vec<Want>>) -> Option<Vec<&str>> {
    list.as_ref().map(|l| l.iter().map(|(k, _)| k.as_str()).collect())
}

#[test]
fn a_cached_key_shows_its_image() {
    let mut c = Cache::new(4);
    c.landed("k-gold".into(), "gold.jpg", false);
    assert_eq!(c.shown(DOC_A, "m-gold", "k-gold"), Shown::Image("gold.jpg"));
    assert_eq!(c.shown(DOC_A, "m-copy", "k-gold"), Shown::Image("gold.jpg"));
}

#[test]
fn a_material_holds_its_last_image_until_the_new_look_lands() {
    let mut c = Cache::new(4);
    assert_eq!(c.shown(DOC_A, "m-glass", "k-ior-147"), Shown::Dot);
    c.landed("k-ior-147".into(), "ior147", false);
    assert_eq!(c.shown(DOC_A, "m-glass", "k-ior-147"), Shown::Image("ior147"));
    assert_eq!(c.shown(DOC_A, "m-glass", "k-ior-153"), Shown::Held("ior147"));
    assert_eq!(c.shown(DOC_A, "m-glass", "k-ior-161"), Shown::Held("ior147"));
    c.landed("k-ior-161".into(), "ior161", false);
    assert_eq!(c.shown(DOC_A, "m-glass", "k-ior-161"), Shown::Image("ior161"));
    assert_eq!(c.shown(DOC_A, "m-glass", "k-ior-153"), Shown::Held("ior161"));
}

#[test]
fn another_materials_image_is_never_held() {
    let mut c = Cache::new(4);
    c.landed("k-jade".into(), "jade", false);
    assert_eq!(c.shown(DOC_A, "m-jade", "k-jade"), Shown::Image("jade"));
    assert_eq!(c.shown(DOC_A, "m-chrome", "k-chrome"), Shown::Dot);
}

#[test]
fn a_held_image_evicted_from_memory_falls_back_to_the_dot() {
    let mut c = Cache::new(1);
    c.landed("k-a".into(), "a", false);
    assert_eq!(c.shown(DOC_A, "m-a", "k-a"), Shown::Image("a"));
    c.landed("k-b".into(), "b", false);
    assert_eq!(c.shown(DOC_A, "m-a", "k-a2"), Shown::Dot);
}

#[test]
fn a_second_document_does_not_hold_the_first_documents_images() {
    let mut c = Cache::new(4);
    c.landed("k-red".into(), "red", false);
    assert_eq!(c.shown(DOC_A, "m-1", "k-red"), Shown::Image("red"));
    let doc_b = (DOC_A.0, DOC_A.1 + 1);
    assert_eq!(c.shown(doc_b, "m-1", "k-blue"), Shown::Dot);
    let other_window = (DOC_A.0 + 5, 1);
    c.landed("k-teal".into(), "teal", false);
    assert_eq!(c.shown(other_window, "m-1", "k-teal"), Shown::Image("teal"));
    assert_eq!(c.shown(doc_b, "m-1", "k-green"), Shown::Dot);
    assert_eq!(c.shown(other_window, "m-1", "k-plum"), Shown::Held("teal"));
}

#[test]
fn the_wanted_list_keeps_order_drops_repeats_and_cached_keys() {
    let mut c = Cache::new(4);
    c.landed("k-cached".into(), "cached", false);
    let list = vec![
        entry("k-picked", 0x3a7f2c),
        entry("k-a", 0xd4af37),
        entry("k-cached", 0x5a5e64),
        entry("k-picked", 0x3a7f2c),
        entry("k-b", 0x9c2a4f),
    ];
    let sent = c.want(&list.clone());
    assert_eq!(keys(&sent), Some(vec!["k-picked", "k-a", "k-b"]));
    assert_eq!(sent.unwrap()[0].1, list[0].1);
    assert_eq!(keys(&c.want(&list.clone())), None);
    c.landed("k-a".into(), "a", false);
    assert_eq!(keys(&c.want(&list)), Some(vec!["k-picked", "k-b"]));
}

#[test]
fn a_library_longer_than_the_cache_wants_only_what_fits_and_settles() {
    let mut c = Cache::new(2);
    let list =
        vec![entry("k-picked", 0x3a7f2c), entry("k-picked", 0x3a7f2c), entry("k-a", 0xd4af37), entry("k-b", 0x9c2a4f)];
    assert_eq!(keys(&c.want(&list.clone())), Some(vec!["k-picked", "k-a"]));
    c.landed("k-picked".into(), "picked", false);
    c.landed("k-a".into(), "a", false);
    assert_eq!(keys(&c.want(&list.clone())), Some(vec![]));
    assert_eq!(keys(&c.want(&list.clone())), None);
    assert_eq!(c.shown(DOC_A, "b", "k-b"), Shown::Dot);
    assert_eq!(c.shown(DOC_A, "picked", "k-picked"), Shown::Image("picked"));
}

#[test]
fn an_empty_list_is_sent_once() {
    let mut c: Cache<&str> = Cache::new(4);
    assert_eq!(keys(&c.want(&vec![])), Some(vec![]));
    assert_eq!(keys(&c.want(&vec![])), None);
    assert_eq!(keys(&c.want(&vec![entry("k-one", 0x2c5d8a)])), Some(vec!["k-one"]));
    assert_eq!(keys(&c.want(&vec![])), Some(vec![]));
}

#[test]
fn a_second_documents_library_replaces_the_wanted_list() {
    let mut c: Cache<&str> = Cache::new(4);
    let first = vec![entry("k-gold", 0xd4af37), entry("k-glass", 0xe8f0f4)];
    assert_eq!(keys(&c.want(&first)), Some(vec!["k-gold", "k-glass"]));
    let second = vec![entry("k-jade", 0x5f9b6e), entry("k-rubber", 0x1d1f22), entry("k-steel", 0x8a9198)];
    assert_eq!(keys(&c.want(&second)), Some(vec!["k-jade", "k-rubber", "k-steel"]));
}

#[test]
fn a_draft_shows_at_once_and_stays_wanted_until_the_final_image_lands() {
    let mut c = Cache::new(4);
    let list = vec![entry("k-gold", 0xd4af37)];
    assert_eq!(keys(&c.want(&list)), Some(vec!["k-gold"]));
    assert!(c.landed("k-gold".into(), "draft", true).is_empty());
    assert_eq!(c.shown(DOC_A, "m-gold", "k-gold"), Shown::Image("draft"));
    assert_eq!(keys(&c.want(&list)), None);
    assert_eq!(c.landed("k-gold".into(), "traced", false), ["draft"]);
    assert_eq!(c.shown(DOC_A, "m-gold", "k-gold"), Shown::Image("traced"));
    assert_eq!(keys(&c.want(&list)), Some(vec![]));
    assert_eq!(c.landed("k-gold".into(), "late draft", true), ["late draft"]);
    assert_eq!(c.shown(DOC_A, "m-gold", "k-gold"), Shown::Image("traced"));
}

#[test]
fn a_drag_shows_each_draft_that_lands_and_lets_go_of_the_ones_before() {
    let mut c = Cache::new(8);
    c.want(&[entry("k-1", 1)]);
    c.shown(DOC_A, "m", "k-1");
    c.landed("k-1".into(), "d1", true);
    assert_eq!(c.shown(DOC_A, "m", "k-1"), Shown::Image("d1"));
    // The slider is at the third look when the draft of the second lands.
    c.want(&[entry("k-2", 2)]);
    c.shown(DOC_A, "m", "k-2");
    c.want(&[entry("k-3", 3)]);
    assert_eq!(c.shown(DOC_A, "m", "k-3"), Shown::Held("d1"));
    assert_eq!(c.landed("k-2".into(), "d2", true), ["d1"]);
    assert_eq!(c.shown(DOC_A, "m", "k-3"), Shown::Held("d2"));
}

#[test]
fn a_material_and_an_environment_never_share_a_picture() {
    let list = [
        of_material(Finish::plain(0x3a7f2c)),
        of_place(Place::Room(Room::Studio)),
        of_place(Place::Room(Room::Softbox)),
        of_place(Place::Pano { hash: "ab12".into(), file: Some("one.hdr".into()) }),
        of_place(Place::Pano { hash: "cd34".into(), file: Some("one.hdr".into()) }),
    ];
    let keys: std::collections::HashSet<_> = list.iter().map(|(k, _)| k).collect();
    assert_eq!(keys.len(), list.len());
}
