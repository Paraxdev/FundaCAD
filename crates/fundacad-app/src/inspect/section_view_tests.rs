use glam::Vec3;

use super::*;

const MID: Vec3 = Vec3::new(3.0, -2.0, 5.0);

#[test]
fn an_axis_cut_goes_through_the_centre_and_keeps_the_high_side_as_fundacad_1() {
    let s = Section::along(1, MID);
    assert_eq!(
        s,
        Section { ghost: 2, caps_only: false, outlines: false, at: MID, normal: Vec3::Y, slide: 0.0, flip: true }
    );
    assert_eq!(s.plane(), [-0.0, -1.0, -0.0, 2.0]);
    assert_eq!((s.centre(), s.kept()), (MID, Vec3::Y));
    assert!(s.keeps(Vec3::new(9.0, -1.5, 1.0)));
    assert!(s.keeps(Vec3::new(9.0, -2.0, 1.0)));
    assert!(!s.keeps(Vec3::new(9.0, -2.1, 1.0)));
}

#[test]
fn a_flipped_cut_keeps_the_low_side() {
    let s = Section::along(2, MID).flipped();
    assert_eq!((s.plane(), s.kept()), ([0.0, 0.0, 1.0, 5.0], Vec3::NEG_Z));
    assert!(s.keeps(Vec3::new(0.0, 0.0, 4.5)));
    assert!(!s.keeps(Vec3::new(0.0, 0.0, 5.5)));
    assert_eq!(s.flipped(), Section::along(2, MID));
}

#[test]
fn a_slide_moves_the_plane_along_its_normal() {
    let s = Section { slide: -3.5, ..Section::along(0, Vec3::new(7.0, -2.0, 5.0)) };
    assert_eq!((s.offset(), s.centre()), (3.5, Vec3::new(3.5, -2.0, 5.0)));
}

#[test]
fn a_plane_cut_is_armed_at_its_point_nearest_the_model_and_a_flat_normal_is_refused() {
    let n = Vec3::new(0.6, 0.0, 0.8);
    let s = Section::on_plane(Vec3::new(40.0, 90.0, 5.0), n * 4.0, MID).unwrap();
    assert!((s.normal - n).length() < 1e-6 && s.flip);
    assert!((s.at - (MID + n * 22.2)).length() < 1e-4, "{:?}", s.at);
    assert!((s.offset() - 28.0).abs() < 1e-4);
    assert_eq!(Section::on_plane(Vec3::ONE, Vec3::ZERO, MID), None);
}

#[test]
fn the_ghost_goes_round_its_four_levels() {
    let mut s = Section::along(2, MID);
    let mut seen = Vec::new();
    for _ in 0..5 {
        seen.push((s.ghost_alpha(), s.ghost_label()));
        s = s.next_ghost();
    }
    let of = |a, l: &str| (a, l.to_string());
    assert_eq!(seen, [of(0.14, "soft"), of(0.3, "strong"), of(0.0, "hidden"), of(0.06, "faint"), of(0.14, "soft")]);
}

fn doc_with(cut: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    let mut doc = serde_json::Map::new();
    doc.insert("features".into(), serde_json::json!([]));
    doc.insert(KEY.into(), cut);
    doc
}

#[test]
fn a_saved_fundacad_1_cut_reads_with_its_slide_and_side() {
    let doc = doc_with(
        serde_json::json!({ "origin": [3.0, -2.0, 5.0], "normal": [0.0, 0.0, 2.0], "offset": 1.5, "side": 1, "ghost": "faint" }),
    );
    assert_eq!(read(&doc), Some(Section { at: MID, normal: Vec3::Z, slide: 1.5, ghost: 1, ..Section::along(2, MID) }));
    let low = doc_with(serde_json::json!({ "origin": [3.0, -2.0, 5.0], "normal": [1.0, 0.0, 0.0], "side": -1 }));
    assert_eq!(read(&low), Some(Section::along(0, MID).flipped()));
}

#[test]
fn a_bad_or_missing_cut_reads_as_none() {
    assert_eq!(read(&serde_json::Map::new()), None);
    assert_eq!(read(&doc_with(serde_json::json!({ "origin": [3.0, -2.0, 5.0], "normal": [0.0, 0.0, 0.0] }))), None);
    assert_eq!(read(&doc_with(serde_json::json!({ "origin": [3.0, -2.0], "normal": [0.0, 0.0, 1.0] }))), None);
    assert_eq!(read(&doc_with(serde_json::json!({ "normal": [0.0, 0.0, 1.0] }))), None);
    assert_eq!(read(&doc_with(serde_json::json!("cut"))), None);
}

#[test]
fn writing_a_cut_keeps_unknown_fields_and_reads_back_the_same() {
    let mut doc = doc_with(
        serde_json::json!({ "origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 1.0], "ghost": "strong", "dial": 7 }),
    );
    let s = Section {
        at: Vec3::new(1.5, 4.0, -7.0),
        normal: Vec3::Y,
        slide: -6.0,
        flip: false,
        ghost: 3,
        ..Section::along(1, MID)
    };
    write(&mut doc, Some(&s));
    assert_eq!(
        doc[KEY],
        serde_json::json!({ "origin": [1.5, 4.0, -7.0], "normal": [0.0, 1.0, 0.0], "offset": -6.0, "side": -1, "ghost": "strong", "dial": 7 })
    );
    assert_eq!(read(&doc), Some(s));
    let looks = Section { caps_only: true, outlines: true, ..s };
    write(&mut doc, Some(&looks));
    assert_eq!(read(&doc), Some(looks));
    write(&mut doc, Some(&s));
    assert!(!doc[KEY].as_object().unwrap().keys().any(|k| k == CAPS_ONLY || k == OUTLINES));
    let mut fresh = serde_json::Map::new();
    write(&mut fresh, Some(&Section { flip: true, ..s }));
    assert_eq!(fresh[KEY]["ghost"], "strong");
    assert_eq!(fresh[KEY]["side"], 1);
    write(&mut fresh, None);
    assert!(fresh.is_empty());
}

#[test]
fn for_save_borrows_an_unchanged_cut_and_writes_a_changed_one() {
    let doc = doc_with(serde_json::json!({ "origin": [3.0, -2.0, 5.0], "normal": [1.0, 0.0, 0.0], "side": -1 }));
    let same = Section::along(0, MID).flipped();
    assert!(matches!(for_save(&doc, Some(&same)), std::borrow::Cow::Borrowed(d) if *d == doc));
    let moved = Section { slide: 1.25, ..same };
    let saved = for_save(&doc, Some(&moved));
    assert!(matches!(saved, std::borrow::Cow::Owned(_)));
    assert_eq!(read(&saved), Some(moved));
    assert_ne!(*saved, doc);
    let off = for_save(&doc, None);
    assert_eq!(off.keys().collect::<Vec<_>>(), ["features"]);
    let none = serde_json::Map::new();
    assert!(matches!(for_save(&none, None), std::borrow::Cow::Borrowed(_)));
}

#[test]
fn a_slanted_cut_reads_back_the_same_after_every_level() {
    let normal = Vec3::new(0.36, -0.48, 0.8);
    let mut s = Section::on_plane(Vec3::new(11.3, -4.7, 2.9), normal, MID).unwrap();
    s.slide = -12.345;
    for _ in 0..4 {
        s = s.next_ghost();
        let mut doc = serde_json::Map::new();
        write(&mut doc, Some(&s));
        let text = serde_json::to_string(&doc).unwrap();
        assert_eq!(read(&serde_json::from_str(&text).unwrap()), Some(s));
    }
}

#[test]
fn an_unknown_ghost_reads_as_soft() {
    let doc = doc_with(serde_json::json!({ "origin": [3.0, -2.0, 5.0], "normal": [0.0, 0.0, 1.0], "ghost": "neon" }));
    assert_eq!(read(&doc), Some(Section::along(2, MID)));
}
