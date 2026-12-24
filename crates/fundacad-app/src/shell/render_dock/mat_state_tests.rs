use super::super::mat_tiles::{TILE_GAP, TILE_H, TILE_PICTURE};
use super::{hold_open, is_open, set_open, whole_labels, Fields, Kept, SETTING, S_1};
use gpui::{ScrollHandle, TestAppContext};
use std::collections::{BTreeMap, HashSet};

#[gpui::test]
fn a_section_follows_its_amount_until_it_is_folded_by_hand(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(Kept::default());
        cx.set_global(Fields { scroll: ScrollHandle::new(), of: None, held: HashSet::new() });
        assert!(!is_open("glass", false, cx) && is_open("glass", true, cx));
        hold_open("glass", cx);
        assert!(is_open("glass", false, cx), "a drag down to 0 does not fold what it is on");
        set_open("glass", false, cx);
        assert!(!is_open("glass", true, cx), "folded by hand stays folded");
        set_open("coat", true, cx);
        let kept: Kept = crate::settings::get(cx, SETTING).unwrap();
        assert_eq!(kept.open, BTreeMap::from([("coat".into(), true), ("glass".into(), false)]));
    });
}

#[test]
fn the_librarys_edge_falls_in_a_picture_never_in_a_label() {
    for above in [80., 92., 160., 233.] {
        for want in 150..800 {
            let h = whole_labels(want as f32, above);
            let into = (h - above).rem_euclid(TILE_H + TILE_GAP);
            assert!(h <= above || (S_1..=S_1 + TILE_PICTURE).contains(&into), "{want} over {above} cuts at {into}");
            assert!((h - want as f32).abs() <= TILE_H, "{want} moved to {h}");
        }
    }
}
