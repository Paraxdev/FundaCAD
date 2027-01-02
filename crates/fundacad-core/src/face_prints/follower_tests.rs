use super::super::tests::{boxy, Boxy, LO, ORDER, SIZE};
use super::*;

const TOP: (usize, i8) = (2, 1);
const BOTTOM: (usize, i8) = (2, -1);

fn map(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

/// The box with a second one of `size` on its top at `at`, or sunk into it when `down`. The top of the one and the
/// floor of the other come last.
fn with_block(etag: &str, at: [f32; 2], size: [f32; 3], down: bool) -> Boxy {
    let mut b = boxy(etag, LO, SIZE, &ORDER);
    let top = LO[2] + SIZE[2];
    let lo = [LO[0] + at[0], LO[1] + at[1], if down { top - size[2] } else { top }];
    let sides: Vec<_> = ORDER.iter().copied().filter(|s| *s != TOP && *s != BOTTOM).collect();
    b.join(&boxy("", lo, size, &[&sides[..], &[if down { BOTTOM } else { TOP }]].concat()), down);
    b
}

fn worn(f: &Follower, doc: &Doc, built: &[Boxy]) -> Vec<(u32, String)> {
    let look = f.look(doc, built).unwrap();
    let on = look.worn();
    on.get("body1").into_iter().flatten().map(|(n, m)| (*n, m.to_string())).collect()
}

#[test]
fn the_cap_of_a_boss_cut_off_does_not_dress_the_floor_of_the_pit() {
    const CAP: u32 = 10;
    let boss = [with_block("boss", [5.0, 6.0], [8.0, 8.0, 4.0], false)];
    let cap = json!({"body1#10": "glass"});
    for (size, name) in [([10.0, 9.0, 3.0], "another size"), ([8.0, 8.0, 3.0], "the same size")] {
        let mut doc = map(json!({"faceMaterials": cap}));
        let mut f = Follower::default();
        assert_eq!(f.follow(&mut doc, &[], &boss, None, false), 0);
        assert_eq!(worn(&f, &doc, &boss), vec![(CAP, "glass".to_string())]);
        let pit = [with_block("pit", [5.0, 6.0], size, true)];
        assert_eq!(f.follow(&mut doc, &boss, &pit, None, false), 1, "{name}: the loss is told");
        assert_eq!(worn(&f, &doc, &pit), vec![], "{name}");

        let reopened = Follower::default();
        assert_eq!(worn(&reopened, &doc, &pit), vec![], "{name}: nor in the saved file");
        assert_eq!(f.follow(&mut doc, &pit, &boss, None, false), 0);
        assert_eq!(doc["faceMaterials"], cap, "{name}: the boss is back");
        assert_eq!(worn(&reopened, &doc, &boss), vec![(CAP, "glass".to_string())]);
    }
}

#[test]
fn a_cap_keeps_its_material_through_a_change_of_its_boss() {
    let boss = [with_block("boss", [5.0, 6.0], [8.0, 8.0, 4.0], false)];
    for size in [[8.0, 8.0, 9.0], [12.0, 10.0, 6.0]] {
        let mut doc = map(json!({"faceMaterials": {"body1#10": "glass"}}));
        let mut f = Follower::default();
        f.follow(&mut doc, &[], &boss, None, false);
        let next = [with_block("next", [5.0, 6.0], size, false)];
        assert_eq!(f.follow(&mut doc, &boss, &next, None, false), 0);
        assert_eq!(worn(&f, &doc, &next), vec![(10, "glass".to_string())], "{size:?}");
    }
}

#[test]
fn a_cut_through_the_whole_body_gives_its_new_top_the_look_of_the_old_top_and_not_of_the_boss() {
    let boss = [with_block("boss", [5.0, 6.0], [8.0, 8.0, 4.0], false)];
    let mut doc = map(json!({"faceMaterials": {"body1#10": "glass"}}));
    let mut f = Follower::default();
    f.follow(&mut doc, &[], &boss, None, false);
    let low = [boxy("low", LO, [SIZE[0], SIZE[1], 6.0], &ORDER)];
    assert_eq!(f.follow(&mut doc, &boss, &low, None, false), 1);
    assert_eq!(worn(&f, &doc, &low), vec![]);
}

#[test]
fn a_part_takes_the_look_of_the_body_it_came_out_of_only_when_it_is_new() {
    let parted = Parted {
        parts: [("body2", "body1"), ("body3", "body2"), ("body4", "body1")].map(|(a, b)| (a.into(), b.into())).into(),
        known: HashSet::from(["body1".into(), "body4".into()]),
    };
    let mut doc = map(json!({
        "bodyMaterial": {"body1": "oak"},
        "bodyColors": {"body1": "#ff0000", "body3": "#0000ff"},
    }));
    parted.dress(&mut doc);
    assert_eq!(doc["bodyMaterial"], json!({"body1": "oak", "body2": "oak", "body3": "oak"}));
    assert_eq!(doc["bodyColors"], json!({"body1": "#ff0000", "body2": "#ff0000", "body3": "#0000ff"}));
}

#[test]
fn the_first_build_of_a_document_takes_only_note_of_its_bodies() {
    let mut bodies = Bodies::default();
    let doc = map(json!({"bodyIds": {"f1:0": "body1", "cut:0": "body2"}}));
    let (one, two) = (["body1"], ["body1", "body2", "body3"]);
    let from = json!({"body2": "body1", "body3": "body1"});
    assert!(bodies.built(Some(&doc), one.into_iter(), None, false).is_none());
    let parted = bodies.built(Some(&doc), two.into_iter(), Some(&from), false).expect("two parts");
    assert_eq!(parted.known, HashSet::from(["body1".to_string(), "body2".to_string()]), "the file knew body2");
}
