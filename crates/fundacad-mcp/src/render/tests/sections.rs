use super::*;

fn rows_painted(c: &Canvas) -> usize {
    (0..c.h).filter(|y| (0..c.w).any(|x| off_background(c.pixel(x, *y)))).count()
}

fn cols_painted(c: &Canvas) -> usize {
    (0..c.w).filter(|x| (0..c.h).any(|y| off_background(c.pixel(*x, y)))).count()
}

#[test]
fn a_section_removes_the_half_it_was_told_to() {
    let whole = draw(&[cube("b1")], &request(200, 200, "front"));
    let mut cut_req = request(200, 200, "front");
    cut_req.section = json!({"axis": "Z", "keep": "below"});
    let cut = draw(&[cube("b1")], &cut_req);
    // A front view of a box cut on Z shows half the height, and the fit then
    // scales that half back up, so the test is on the SHAPE, not the area.
    assert!(painted(&whole) > 0 && painted(&cut) > 0);
    assert!(
        rows_painted(&whole) as f64 > rows_painted(&cut) as f64 * 1.4,
        "{} vs {}",
        rows_painted(&whole),
        rows_painted(&cut)
    );
    assert!(
        cols_painted(&cut) as f64 > rows_painted(&cut) as f64 * 1.5,
        "the remaining half should be wider than it is tall"
    );
}

#[test]
fn a_section_that_misses_the_model_removes_nothing() {
    // The control. `at` far outside the model must leave the render untouched,
    // or the test above could be passing on any change at all.
    let whole = draw(&[cube("b1")], &request(200, 200, "front"));
    let mut missed_req = request(200, 200, "front");
    missed_req.section = json!({"axis": "Z", "at": 500, "keep": "below"});
    let missed = draw(&[cube("b1")], &missed_req);
    assert!(same(&whole, &missed));
}

#[test]
fn the_default_cut_is_through_the_middle_wherever_the_part_sits() {
    let box_high = box_mesh([20.0; 3], [0.0, 0.0, 137.0], "b1");
    let bounds = r::model_bounds(&[&box_high]);
    let plane =
        r::section_plane(&json!({"axis": "Z"}), bounds).expect("Z is a known axis").expect("a section was asked for");
    let (normal, offset) = plane;
    assert!((normal[0]).abs() < 1e-9 && (normal[1]).abs() < 1e-9 && (normal[2] - 1.0).abs() < 1e-9);
    assert!((offset - 137.0).abs() < 1e-9, "{offset}");
}

#[test]
fn the_two_sides_of_a_cut_are_different_pictures() {
    // The kept half must depend on the word asked for. Asserting on the PAIR is what catches a vocabulary where
    // `max` silently meant `below`; a test of one side alone passes either way.
    let shot = |word: &str| {
        let mut req = request(160, 160, "front");
        req.section = json!({"axis": "Y", "at": 0, "keep": word});
        draw(&[cube("b1")], &req)
    };
    let low: Vec<Canvas> = ["below", "min", "near", "-"].iter().map(|w| shot(w)).collect();
    let high: Vec<Canvas> = ["above", "max", "far", "+"].iter().map(|w| shot(w)).collect();
    for (group, name) in [(&low, "low"), (&high, "high")] {
        for other in &group[1..] {
            assert!(same(&group[0], other), "{name} synonyms disagree");
        }
    }
    assert!(!same(&low[0], &high[0]), "both sides drew the same half");
}

#[test]
fn a_keep_word_that_is_not_a_side_is_refused() {
    // A word this does not know has no safe reading, so it stops rather than picking one.
    let mut req = request(80, 80, "front");
    req.section = json!({"axis": "Y", "keep": "middle"});
    let out = r::render(&[cube("b1")], &req);
    let Err(message) = out else {
        panic!("keep='middle' was accepted and quietly given a meaning");
    };
    assert!(message.contains("middle") && message.contains("max"), "{message}");
}

#[test]
fn clipping_a_triangle_keeps_the_right_area() {
    let (a, b, c) = ([0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]);
    let n = [1.0, 0.0, 0.0];
    let parts = r::clip_triangle(a, b, c, n, 5.0);
    let area: f64 = parts
        .iter()
        .map(|[p0, p1, p2]| {
            let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let cr = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            0.5 * (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt()
        })
        .sum();
    // the kept region is the triangle minus the corner beyond x = 5
    assert!((area - (50.0 - 12.5)).abs() < 1e-9, "{area}");
    assert!(r::clip_triangle(a, b, c, n, -1.0).is_empty(), "nothing should survive a plane before it");
    assert_eq!(r::clip_triangle(a, b, c, n, 50.0).len(), 1, "everything should survive a plane past it");
}

#[test]
fn clipping_a_segment() {
    let (a, b) = ([0.0; 3], [10.0, 0.0, 0.0]);
    let kept = r::clip_segment(a, b, [1.0, 0.0, 0.0], 4.0).expect("half of it survives");
    assert!((kept.1[0] - 4.0).abs() < 1e-9);
    assert!(r::clip_segment(a, b, [1.0, 0.0, 0.0], -1.0).is_none());
}

#[test]
fn a_polyline_is_read_flat_nested_or_wrapped() {
    let flat = r::polyline_points(&json!([0, 0, 0, 1, 1, 1]));
    let nested = r::polyline_points(&json!([[0, 0, 0], [1, 1, 1]]));
    let wrapped = r::polyline_points(&json!({"points": [0, 0, 0, 1, 1, 1], "body": "b1"}));
    assert_eq!(flat, nested);
    assert_eq!(flat, wrapped);
    assert!(r::polyline_points(&Value::Null).is_empty());
    assert!(r::polyline_points(&json!([1, 2])).is_empty());
}

#[test]
fn only_the_named_bodies_are_drawn() {
    fn reddish(c: &Canvas) -> usize {
        (0..c.h)
            .flat_map(|y| (0..c.w).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let p = c.pixel(*x, *y);
                i32::from(p[0]) > i32::from(p[2]) + 15 && p[0] > 60
            })
            .count()
    }
    let a = box_mesh([20.0; 3], [-30.0, 0.0, 0.0], "b1");
    let b = box_mesh([20.0; 3], [30.0, 0.0, 0.0], "b2");
    let both = draw(&[a.clone(), b.clone()], &request(200, 200, "front"));
    let mut one_req = request(200, 200, "front");
    one_req.bodies = Some(vec!["b1".into()]);
    let one = draw(&[a, b], &one_req);
    // BODY_COLORS[1] is the reddish one, and b2 is the only body wearing it
    assert!(reddish(&both) > 1000, "the second body should be visible when both are drawn");
    assert_eq!(reddish(&one), 0, "the filtered-out body was drawn anyway");
    assert!(painted(&one) > 1000, "the kept body was not drawn");
    let mid = one.pixel(100, 100);
    assert!(mid[2] > mid[0], "the kept body should keep its own colour");
}
