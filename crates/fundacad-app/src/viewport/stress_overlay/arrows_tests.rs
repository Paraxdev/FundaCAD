use glam::Vec2;

use super::{force_to_arrow_px, outline, Outline, ARROW_MAX_PX, ARROW_MIN_PX};

#[test]
fn the_length_grows_with_the_cube_root_of_the_force_between_its_ends() {
    assert_eq!(force_to_arrow_px(1000.), 200.);
    assert_eq!(force_to_arrow_px(-1000.), 200.);
    assert!((force_to_arrow_px(8.) - 40.).abs() < 1e-9);
    assert_eq!(force_to_arrow_px(0.1), ARROW_MIN_PX);
    assert_eq!(force_to_arrow_px(1e6), ARROW_MAX_PX);
    assert_eq!(force_to_arrow_px(0.), ARROW_MIN_PX);
    assert_eq!(force_to_arrow_px(f64::NAN), ARROW_MIN_PX);
}

#[test]
fn a_side_on_arrow_has_its_head_at_the_tip_and_its_pixel_widths() {
    let Outline::Side { shaft, head, shaft_edge, head_edge } = outline(Vec2::ZERO, Vec2::new(100., 0.), 100.) else {
        panic!("side on");
    };
    assert_eq!(head[1], Vec2::new(100., 0.));
    assert!((head[0].x - 87.).abs() < 1e-4 && (head[0].y.abs() - 5.).abs() < 1e-4);
    assert!((shaft[0].y.abs() - 1.6).abs() < 1e-5 && shaft[0].x == 0.);
    assert!((shaft[1].x - 87.).abs() < 1e-4);
    assert!((shaft_edge[0].y.abs() - 2.8).abs() < 1e-5);
    assert!((head_edge[1].x - 102.4).abs() < 1e-4);
    assert!((head_edge[0].x - 85.8).abs() < 1e-4 && (head_edge[0].y.abs() - 6.2).abs() < 1e-4);
}

#[test]
fn a_foreshortened_arrow_shortens_its_head_too() {
    let Outline::Side { head, shaft, .. } = outline(Vec2::ZERO, Vec2::new(0., 50.), 100.) else { panic!() };
    assert!((head[1].y - 50.).abs() < 1e-4);
    assert!((shaft[1].y - 43.5).abs() < 1e-4);
    assert!((head[0].x.abs() - 5.).abs() < 1e-4);
}

#[test]
fn an_arrow_seen_end_on_is_its_heads_disc() {
    assert_eq!(outline(Vec2::ZERO, Vec2::new(1., 1.), 100.), Outline::EndOn { at: Vec2::new(1., 1.) });
}
