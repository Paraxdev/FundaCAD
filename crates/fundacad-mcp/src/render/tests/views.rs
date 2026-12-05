use super::*;

#[test]
fn the_basis_is_orthonormal_for_every_named_view() {
    for (name, _) in r::NAMED_VIEWS {
        let b = r::view_basis(r::direction_for(Some(name), None, None));
        for i in 0..3 {
            for j in 0..3 {
                let dot: f64 = (0..3).map(|k| b[i][k] * b[j][k]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((dot - want).abs() < 1e-9, "{name}: {dot}");
            }
        }
    }
}

#[test]
fn looking_straight_down_does_not_collapse() {
    // The control for the up-vector fallback: in a top view world up +Z is parallel to the view direction,
    // and without the fallback the image is one pixel wide.
    for name in ["top", "bottom"] {
        let canvas = draw(&[cube("b1")], &request(120, 120, name));
        assert!(painted(&canvas) > 5000, "{name} view painted {} pixels", painted(&canvas));
    }
}

#[test]
fn world_up_lands_in_the_upper_half_of_the_image() {
    // The projection negates y; get it wrong and every render is upside down, which a box alone never shows.
    let tall = box_mesh([20.0, 20.0, 6.0], [0.0, 0.0, 30.0], "b1");
    let flat = box_mesh([20.0, 20.0, 6.0], [0.0, 0.0, -30.0], "b2");
    let canvas = draw(&[tall, flat], &request(200, 200, "front"));
    // BODY_COLORS[0] is bluish and [1] is reddish, so the second body being in
    // the LOWER half is what a correct projection produces.
    let reds_top = channel_sum(&canvas, 0..100, 0);
    let reds_bottom = channel_sum(&canvas, 100..200, 0);
    assert!(reds_bottom > reds_top, "the body at z = -30 was not drawn at the bottom");
}

#[test]
fn the_fit_puts_everything_on_screen_with_a_margin() {
    let pts: [Vec3; 3] = [[-50.0, -30.0, 10.0], [50.0, 30.0, -10.0], [0.0; 3]];
    for (name, _) in r::NAMED_VIEWS {
        let basis = r::view_basis(r::direction_for(Some(name), None, None));
        let v: Vec<Vec3> = pts.iter().map(|p| r::to_view(*p, &basis)).collect();
        let (centre, scale) = r::fit_scale(&v, 400, 300, 0.06);
        for p in &v {
            let s = r::project(*p, centre, scale, 400, 300);
            assert!(s[0] > 0.0 && s[0] < 400.0, "{name}: {s:?}");
            assert!(s[1] > 0.0 && s[1] < 300.0, "{name}: {s:?}");
        }
    }
}

#[test]
fn focus_frames_the_size_it_was_asked_for() {
    // A window `size` mm across on the shorter side, so a 1.5 mm thread on a
    // 200 mm part is actually visible.
    let big = box_mesh([200.0; 3], [0.0; 3], "b1");
    let wide = draw(&[big.clone()], &request(200, 200, "front"));
    let mut close_req = request(200, 200, "front");
    close_req.focus = json!({"at": [0, 0, 0], "size": 20});
    let close = draw(&[big], &close_req);
    assert!(painted(&wide) < 200 * 200, "the fitted view should leave a margin");
    assert_eq!(painted(&close), 200 * 200, "a 20mm window on a 200mm box must fill the frame");
}

#[test]
fn nothing_in_gives_a_clean_background() {
    let canvas = draw(&[], &request(40, 30, "iso"));
    assert_eq!(painted(&canvas), 0);
    assert_eq!((canvas.w, canvas.h), (40, 30));
    assert_eq!(canvas.color.len(), 40 * 30 * 3);
}

#[test]
fn a_box_covers_the_expected_share_of_a_front_view() {
    // A cube seen square on fills the fitted frame edge to edge in one axis.
    // The margin is 6% each side, so the painted width is 88% of the image.
    let canvas = draw(&[cube("b1")], &request(200, 200, "front"));
    let lit = (0..200).filter(|x| off_background(canvas.pixel(*x, 100))).count();
    assert!(lit >= 170, "painted {lit} of 200 px across the middle");
}

#[test]
fn the_nearer_surface_wins() {
    // Two boxes, one behind the other, with the FAR one drawn second. Without a
    // depth test the far one paints over the near one and the colours swap.
    let near = box_mesh([20.0; 3], [0.0, -40.0, 0.0], "b1");
    let far = box_mesh([20.0; 3], [0.0, 40.0, 0.0], "b2");
    let canvas = draw(&[near, far], &request(200, 200, "front"));
    let mid = canvas.pixel(100, 100);
    // BODY_COLORS[0] is the bluish one: blue channel above red.
    assert!(mid[2] > mid[0], "the far body painted over the near one: {mid:?}");
}

#[test]
fn the_control_for_the_depth_test() {
    // Swap which body is nearer and the answer must swap too, or the test above
    // is passing on the draw order rather than on the depth.
    let far = box_mesh([20.0; 3], [0.0, 40.0, 0.0], "b1");
    let near = box_mesh([20.0; 3], [0.0, -40.0, 0.0], "b2");
    let canvas = draw(&[far, near], &request(200, 200, "front"));
    let mid = canvas.pixel(100, 100);
    assert!(mid[0] > mid[2], "the near body (reddish) was not chosen: {mid:?}");
}

#[test]
fn a_highlighted_face_is_painted_and_only_that_face() {
    fn orange(c: &Canvas) -> usize {
        (0..c.h)
            .flat_map(|y| (0..c.w).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let p = c.pixel(*x, *y);
                p[0] > 120 && i32::from(p[0]) > i32::from(p[2]) + 40 && p[1] < p[0]
            })
            .count()
    }
    let plain = draw(&[cube("b1")], &request(200, 200, "front"));
    let mut lit_req = request(200, 200, "front");
    lit_req.highlight = Some(("b1".into(), vec![2]));
    let lit = draw(&[cube("b1")], &lit_req);
    let mut away = request(200, 200, "front");
    away.highlight = Some(("b1".into(), vec![5]));
    let hidden = draw(&[cube("b1")], &away);

    assert_eq!(orange(&plain), 0, "nothing should be orange without a highlight");
    assert!(orange(&lit) > 1000, "the highlighted face painted {} pixels", orange(&lit));
    assert_eq!(orange(&hidden), 0, "a face pointing away from the camera must not show through the body");
}

#[test]
fn the_inside_of_a_surface_is_drawn_darker() {
    // What makes a cutaway readable. With both sides shaded alike a bore and a
    // boss look identical, which is the one thing a section is for.
    let base: Rgb = [200, 200, 200];
    let out: u32 = r::shade(base, [0.0, 0.0, 1.0]).iter().map(|c| u32::from(*c)).sum();
    let inside: u32 = r::shade(base, [0.0, 0.0, -1.0]).iter().map(|c| u32::from(*c)).sum();
    assert!(f64::from(inside) < f64::from(out) * 0.8);
}
