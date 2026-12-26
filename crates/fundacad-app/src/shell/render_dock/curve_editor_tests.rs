use super::{picked, place, At, Pick};
use gpui::{point, px, size, Bounds};

#[test]
fn the_picked_point_is_this_curves_and_inside_it() {
    let at = At { material: "m".into(), node: "curve".into() };
    let pick = Pick { at: at.clone(), point: 4, ..Pick::default() };
    assert_eq!(picked(Some(&pick), &at, 6), 4);
    assert_eq!(picked(Some(&pick), &at, 3), 2, "an undo took points away");
    assert_eq!(picked(Some(&pick), &At { node: "other".into(), ..at.clone() }, 6), 0);
    assert_eq!(picked(None, &at, 2), 0);
}

#[test]
fn a_press_maps_across_and_up_the_plot() {
    let b = Bounds::new(point(px(100.), px(30.)), size(px(200.), px(80.)));
    assert_eq!(place(b, point(px(150.), px(50.)), 1.0), Some(((0.25, 0.75), 0.1)));
    assert_eq!(place(b, point(px(20.), px(900.)), 1.0).unwrap().0, (0.0, 0.0));
    assert_eq!(place(b, point(px(900.), px(-9.)), 1.0).unwrap().0, (1.0, 1.0));
    assert_eq!(place(b, point(px(150.), px(50.)), 2.0).unwrap().1, 0.2);
    assert_eq!(place(Bounds::default(), point(px(0.), px(0.)), 1.0), None);
}

#[test]
fn a_grouped_list_steps_to_the_column_beside_it_as_far_down() {
    use crate::shell::render_dock::shader_editor::{beside, choice_columns};
    use crate::viewport::shader_graph::{BLEND_MODES, MATH_OPS};
    let math = choice_columns("math", "op", MATH_OPS.len());
    assert_eq!(math.iter().map(|c| c.1).sum::<usize>(), MATH_OPS.len());
    assert_eq!(beside(&math, 2, true), 11);
    assert_eq!(beside(&math, 8, true), 15, "a shorter column takes its last");
    assert_eq!(beside(&math, 11, false), 2);
    assert_eq!(beside(&math, 2, false), 2);
    assert_eq!(beside(&math, 25, true), 25);
    let blend = choice_columns("blend", "mode", BLEND_MODES.len());
    assert_eq!((blend.len(), blend[0].1, blend[1].1), (2, 7, 7));
    let one = choice_columns("remap", "kind", 3);
    assert_eq!(beside(&one, 1, true), 1);
}
