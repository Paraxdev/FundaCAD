use super::*;

/// A cube that brings a colour for each of its corners, as a stress surface does.
struct Painted {
    mesh: Value,
    colors: Vec<Rgb>,
}

impl Drawable for Painted {
    fn body_id(&self) -> Option<&str> {
        self.mesh.body_id()
    }
    fn positions(&self) -> Vec<f64> {
        self.mesh.positions()
    }
    fn indices(&self) -> Vec<usize> {
        self.mesh.indices()
    }
    fn face_ids(&self) -> Vec<f64> {
        self.mesh.face_ids()
    }
    fn polylines(&self) -> Vec<Vec<Vec3>> {
        self.mesh.polylines()
    }
    fn vertex_colors(&self) -> Option<Vec<Rgb>> {
        Some(self.colors.clone())
    }
}

/// The cube's corners coloured by height: low on the scale below, high above.
fn painted_cube() -> Painted {
    let mesh = cube("b1");
    let colors =
        mesh.positions().chunks_exact(3).map(|p| r::stress_color(if p[2] > 0.0 { 1.0 } else { 0.0 })).collect();
    Painted { mesh, colors }
}

#[test]
fn one_colour_on_every_vertex_draws_what_the_flat_colour_draws() {
    let mesh = cube("b1");
    let flat = draw(&[mesh.clone()], &request(160, 120, "iso"));
    let n = mesh.positions().len() / 3;
    let same_colour = Painted { mesh, colors: vec![r::BODY_COLORS[0]; n] };
    let blended = r::render(&[same_colour], &request(160, 120, "iso")).expect("drawn");
    assert!(same(&flat, &blended));
}

#[test]
fn vertex_colours_blend_across_the_faces() {
    let canvas = r::render(&[painted_cube()], &request(200, 200, "front")).expect("drawn");
    // Red at the top of the front face, blue at its foot, a blend between.
    let top = canvas.pixel(100, 30);
    let foot = canvas.pixel(100, 170);
    let middle = canvas.pixel(100, 100);
    assert!(top[0] > top[2] + 60, "{top:?}");
    assert!(foot[2] > foot[0] + 60, "{foot:?}");
    assert!(middle != top && middle != foot, "{middle:?}");
}

#[test]
fn the_colour_bar_is_drawn_only_when_asked_and_the_model_makes_room() {
    let plain = r::render(&[painted_cube()], &request(200, 200, "front")).expect("drawn");
    let mut with_bar_req = request(200, 200, "front");
    with_bar_req.color_bar = true;
    let with_bar = r::render(&[painted_cube()], &with_bar_req).expect("drawn");
    let frame = |c: &Canvas| {
        (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|(x, y)| c.pixel(*x, *y) == r::BAR_FRAME).count()
    };
    assert_eq!(frame(&plain), 0, "a plain render has no bar");
    assert!(frame(&with_bar) > 200);
    // 200 px wide: an 8 px bar at x 184 to 191 over rows 40 to 159, framed.
    let (high, low) = (with_bar.pixel(188, 41), with_bar.pixel(188, 158));
    assert_eq!(high, r::stress_color(1.0));
    assert_eq!(low, r::stress_color(0.0));
    assert_eq!(with_bar.pixel(184, 100), r::BAR_FRAME);
    // The model is fitted left of the bar, with a gap before it.
    for y in 0..200 {
        for x in 176..184 {
            assert!(!off_background(with_bar.pixel(x, y)), "the model runs into the bar at ({x}, {y})");
        }
    }
    assert!(painted(&with_bar) > 10_000);
}

#[test]
fn an_assigned_colour_paints_its_body_and_a_face_paints_over_it_under_a_highlight() {
    use std::collections::BTreeMap;
    let share = |c: &Canvas, test: fn(Rgb) -> bool| {
        (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|(x, y)| test(c.pixel(*x, *y))).count()
    };
    let green = |p: Rgb| p[1] > 60 && i32::from(p[1]) > i32::from(p[0]) + 40 && i32::from(p[1]) > i32::from(p[2]) + 40;
    let blue = |p: Rgb| p[2] > 60 && i32::from(p[2]) > i32::from(p[0]) + 40 && i32::from(p[2]) > i32::from(p[1]) + 40;
    let drawn = |paint: r::BodyPaint, highlight: Option<Vec<i64>>| {
        let mut req = request(200, 200, "front");
        req.paint = BTreeMap::from([("b1".to_string(), paint)]);
        req.highlight = highlight.map(|h| ("b1".to_string(), h));
        draw(&[cube("b1")], &req)
    };
    let body = r::BodyPaint { body: Some([0, 220, 0]), faces: BTreeMap::new() };
    let face = r::BodyPaint { body: Some([0, 220, 0]), faces: BTreeMap::from([(2, [0, 0, 220])]) };
    let away = r::BodyPaint { body: Some([0, 220, 0]), faces: BTreeMap::from([(5, [0, 0, 220])]) };
    let plain = draw(&[cube("b1")], &request(200, 200, "front"));
    assert_eq!((share(&plain, green), share(&plain, blue)), (0, 0));

    let on_body = drawn(body, None);
    assert!(share(&on_body, green) > 1000, "{}", share(&on_body, green));
    assert_eq!(share(&on_body, blue), 0);

    let on_face = drawn(face.clone(), None);
    assert!(share(&on_face, blue) > 1000, "{}", share(&on_face, blue));
    assert_eq!(share(&drawn(away, None), blue), 0, "a face pointing away must not show");
    assert_eq!(share(&drawn(face, Some(vec![2])), blue), 0, "a highlight must win over a material");
}
