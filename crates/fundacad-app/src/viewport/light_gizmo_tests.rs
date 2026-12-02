use glam::{Vec2, Vec3};

use super::*;

#[test]
fn a_click_picks_the_nearest_glyph_in_reach() {
    let glyphs = vec![("a".to_string(), Vec2::new(10.0, 10.0)), ("b".to_string(), Vec2::new(18.0, 10.0))];
    assert_eq!(pick(&glyphs, Vec2::new(16.0, 10.0)).as_deref(), Some("b"));
    assert_eq!(pick(&glyphs, Vec2::new(11.0, 10.0)).as_deref(), Some("a"));
    assert_eq!(pick(&glyphs, Vec2::new(60.0, 60.0)), None);
}

#[test]
fn a_moved_spot_light_turns_to_the_model_and_a_point_light_does_not() {
    let spot = Light::new(Kind::Spot, "s", "s");
    let m = moved(&spot, Vec3::new(100.0, 0.0, 0.0), Vec3::ZERO);
    assert_eq!(m.position, [100.0, 0.0, 0.0]);
    assert!((m.direction[0] + 1.0).abs() < 1e-9);
    let point = Light::new(Kind::Point, "p", "p");
    assert_eq!(moved(&point, Vec3::new(100.0, 0.0, 0.0), Vec3::ZERO).direction, point.direction);
}

#[test]
fn a_glyph_shows_where_a_light_aims_except_a_point_light() {
    let c = Vec2::new(50.0, 50.0);
    let reach = |kind| glyph(kind, c, Vec2::X, 1.0).iter().flatten().map(|p| p.x - c.x).fold(0.0, f32::max);
    assert!(reach(Kind::Spot) > 30.0);
    assert!(reach(Kind::Area) > 30.0);
    assert!(reach(Kind::Sun) > 30.0);
    assert!(reach(Kind::Point) < 15.0);
}

#[gpui::test]
fn two_drags_of_one_light_undo_one_at_a_time(app: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;
    let doc = |v: i64| serde_json::json!({ "v": v }).as_object().unwrap().clone();
    let v = app.update(|cx| cx.new(|_| Viewport::new()));
    v.update(app, |v, _| {
        for n in 0..2 {
            v.light_drag = Some(LightDrag { id: "a".into(), grab: Vec2::ZERO, plane: (Vec3::ZERO, Vec3::Z) });
            v.undo.record(doc(n), Some("light:a:move".into()), None);
            v.undo.record(doc(n + 10), Some("light:a:move".into()), None);
            assert!(v.light_release());
        }
        assert_eq!(v.undo.undo(doc(99)), Some(doc(1)));
        assert_eq!(v.undo.undo(doc(1)), Some(doc(0)));
        assert!(!v.light_release(), "no drag, nothing to end");
    });
}
