use super::{holds_keys, picked, place, At, Pick};
use gpui::{point, px, size, Bounds};

#[test]
fn the_picked_stop_is_this_gradients_and_inside_it() {
    let at = At { material: "m".into(), node: "ramp".into() };
    let pick = Pick { at: at.clone(), stop: 4, ..Pick::default() };
    assert_eq!(picked(Some(&pick), &at, 6), 4);
    assert_eq!(picked(Some(&pick), &at, 3), 2, "an undo took stops away");
    assert_eq!(picked(Some(&pick), &At { node: "other".into(), ..at.clone() }, 6), 0);
    assert_eq!(picked(None, &at, 2), 0);
}

#[test]
fn only_the_stop_delete_goes_to_is_drawn_with_the_halo() {
    let at = At { material: "m".into(), node: "ramp".into() };
    let mut pick = Pick { at: at.clone(), stop: 1, keys: true, ..Pick::default() };
    assert!(holds_keys(Some(&pick), &at));
    assert!(!holds_keys(Some(&pick), &At { node: "other".into(), ..at.clone() }));
    pick.keys = false;
    assert!(!holds_keys(Some(&pick), &at), "let go, though still picked");
    assert!(!holds_keys(None, &at));
}

#[test]
fn a_press_maps_across_the_bar() {
    let b = Bounds::new(point(px(100.), px(0.)), size(px(200.), px(10.)));
    assert_eq!(place(b, px(150.), 1.0).unwrap().0, 0.25);
    assert_eq!(place(b, px(20.), 1.0).unwrap().0, 0.0);
    assert_eq!(place(b, px(900.), 1.0).unwrap().0, 1.0);
    assert_eq!(place(Bounds::default(), px(0.), 1.0), None);
}
