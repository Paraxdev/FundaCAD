use super::*;
use crate::shell::stress::model::{new_load, Axis};

fn one_load() -> Setup {
    let mut s = Setup::new(Some("b".into()));
    let mut l = new_load(3);
    l.direction = Direction::Axis(Axis::NegZ);
    l.force = -40.;
    s.loads = vec![l];
    s
}

#[test]
fn a_snapped_drag_sets_the_direction_and_a_positive_force() {
    let mut s = one_load();
    apply_patch(&mut s, &Patch { load: 3, word: "+X", custom: None, force: 120. });
    assert_eq!((s.loads[0].direction, s.loads[0].force), (Direction::Axis(Axis::PosX), 120.));
}

#[test]
fn a_custom_drag_sets_the_vector_and_put_back_restores_the_load() {
    let mut s = one_load();
    let was = s.loads[0].clone();
    apply_patch(&mut s, &Patch { load: 3, word: "custom", custom: Some([0.6, 0., 0.8]), force: 9.1 });
    assert_eq!((s.loads[0].direction, s.loads[0].custom), (Direction::Custom, [0.6, 0., 0.8]));
    put_back(&mut s, &was);
    assert_eq!(s.loads[0], was);
}

#[test]
fn a_patch_for_a_removed_load_changes_nothing() {
    let mut s = one_load();
    let before = s.clone();
    apply_patch(&mut s, &Patch { load: 9, word: "+X", custom: None, force: 1. });
    assert_eq!(s, before);
}
