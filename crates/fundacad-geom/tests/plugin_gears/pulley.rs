//! Belt pulleys, held to their belts' published groove numbers worked out here on their own.

use super::*;

/// A pulley with the acceptance numbers' own bore and no flange, changed by `with`.
fn pulley(with: Value) -> Value {
    let mut f = json!({"id": "p1", "type": "beltPulley", "bore": 5, "boreClearance": 0, "flange": "none"});
    for (k, v) in with.as_object().expect("an object") {
        f[k] = v.clone();
    }
    f
}

fn made(with: Value) -> Shape {
    let r = build(vec![pulley(with)]);
    sound(&r, 1);
    assert_eq!(r.bodies[0].name, "Pulley");
    r.bodies.into_iter().next().expect("the pulley").shape
}

const TOOTHED: f64 = 98.1307;

#[isolated_test]
fn a_gt2_pulley_has_its_section_and_volume() {
    if !built() {
        return;
    }
    close(kernel::volume(&made(json!({"bore": 0}))), TOOTHED * 7.0);
    close(kernel::volume(&made(json!({}))), 549.47);
    close(kernel::volume(&made(json!({"bore": 0, "clearance": 0}))), 102.6657 * 7.0);
    let wide = kernel::volume(&made(json!({"bore": 6, "boreClearance": 0.3, "beltWidth": 9.5})));
    close(wide, (TOOTHED - PI * 3.15 * 3.15) * 10.5);
}

#[isolated_test]
fn the_outside_diameter_is_the_belts() {
    if !built() {
        return;
    }
    for (belt, across) in [("GT2", 12.2244), ("HTD3M", 18.3366), ("HTD5M", 30.6880)] {
        // Half way between two grooves on X, a quarter turn from it on Y.
        let s = made(json!({"belt": belt, "angle": 9, "offsetX": 7, "offsetY": -4, "lift": 2.5}));
        let b = kernel::bbox(&s).expect("a box");
        assert!((b[3] - b[0] - across).abs() < 1e-3 && (b[4] - b[1] - across).abs() < 1e-3, "{belt}: {b:?}");
        assert!((b[0] + b[3] - 14.0).abs() < 1e-3 && (b[1] + b[4] + 8.0).abs() < 1e-3, "{belt}: {b:?}");
        assert!((b[2] - 2.5).abs() < 1e-3 && (b[5] - 9.5).abs() < 1e-3, "{belt}: {b:?}");
    }
}

/// An HTD groove's half width at each height, sampled from the floor's circle, the straight flank and the lip,
/// found by sliding along them instead of solving for where they touch.
fn sampled_htd(pitch: f64, line: f64, groove: [f64; 4], teeth: f64, clearance: f64) -> f64 {
    let [depth, floor, mouth, lip] = groove;
    let r = teeth * pitch / (2.0 * PI) - line;
    let cy = r - depth + floor;
    let edge = (mouth / 2.0, (r * r - mouth * mouth / 4.0).sqrt());
    // The flank leans by `lean`: halve until its line through the mouth's edge is `floor` from the floor's center.
    let off = |lean: f64| edge.0 * lean.cos() + (edge.1 - cy) * lean.sin();
    let (mut low, mut high) = (-1.2, 0.0);
    for _ in 0..80 {
        let mid = (low + high) / 2.0;
        if off(mid) < floor {
            low = mid;
        } else {
            high = mid;
        }
    }
    let (sin, cos) = low.sin_cos();
    let away = |p: (f64, f64)| p.0 * cos + (p.1 - cy) * sin - floor - clearance;
    // The lip's circle touches the outer one from inside, slide it round until it touches the flank.
    let center = |a: f64| ((r - lip) * a.sin(), (r - lip) * a.cos());
    let (mut low, mut high) = (0.0, 2.0 * PI / teeth);
    for _ in 0..80 {
        let mid = (low + high) / 2.0;
        if away(center(mid)) < lip {
            low = mid;
        } else {
            high = mid;
        }
    }
    let (at, l) = (low, center(low));
    let in_groove = |x: f64, y: f64| {
        let big = floor + clearance;
        if x * x + (y - cy).powi(2) <= big * big {
            return true;
        }
        let touches = (big * cos, cy + big * sin);
        let along = |p: (f64, f64)| (p.0 - touches.0) * -sin + (p.1 - touches.1) * cos;
        let inside = away((x, y)) <= 0.0 && along((x, y)) >= 0.0;
        let past_lip = along((x, y)) > along(l);
        let around_lip = x.atan2(y) < at && (x - l.0).hypot(y - l.1) > lip;
        (inside && !past_lip) || (past_lip && around_lip)
    };
    // Rows of the middle of thin cells from the floor to the outer circle.
    let (rows, columns) = (3000, 3000);
    let (bottom, wide) = (cy - floor - clearance, r * (PI / teeth).tan());
    let mut half = 0.0;
    for i in 0..rows {
        let y = bottom + (r - bottom) * (f64::from(i) + 0.5) / f64::from(rows);
        let (mut a, mut b) = (0, columns);
        // Widest x still in the groove and the outer circle, the groove being one piece in every row.
        while b - a > 1 {
            let mid = (a + b) / 2;
            let x = wide * f64::from(mid) / f64::from(columns);
            if x.hypot(y) < r && in_groove(x, y) {
                a = mid;
            } else {
                b = mid;
            }
        }
        let (mut a, mut b) = (wide * f64::from(a) / f64::from(columns), wide * f64::from(b) / f64::from(columns));
        for _ in 0..40 {
            let x = (a + b) / 2.0;
            if x.hypot(y) < r && in_groove(x, y) {
                a = x;
            } else {
                b = x;
            }
        }
        half += a * (r - bottom) / f64::from(rows);
    }
    PI * r * r - 2.0 * teeth * half
}

#[isolated_test]
fn htd_sections_match_a_sampled_outline() {
    if !built() {
        return;
    }
    for (belt, pitch, line, groove) in
        [("HTD3M", 3.0, 0.381, [1.28, 0.91, 1.9, 0.3]), ("HTD5M", 5.0, 0.5715, [2.16, 1.56, 3.25, 0.48])]
    {
        for (teeth, clearance) in [(20.0, 0.1), (20.0, 0.0), (37.0, 0.17), (10.0, 0.05)] {
            let v = kernel::volume(&made(json!({"belt": belt, "teeth": teeth, "clearance": clearance, "bore": 0})));
            close(v / 7.0, sampled_htd(pitch, line, groove, teeth, clearance));
        }
    }
}

#[isolated_test]
fn flanges_and_a_hub_add_their_own_volume() {
    if !built() {
        return;
    }
    let r = 20.0 / PI - 0.254;
    let bare = (TOOTHED - HOLE) * 7.0;
    for h in [1.0, 2.3] {
        let wide = r + h;
        let disc = (PI * wide * wide - HOLE) * 1.0;
        let cone = PI * h * (r * r + r * wide + wide * wide) / 3.0 - HOLE * h;
        for (flange, more, tall) in
            [("bottom", disc, 8.0), ("top", disc + cone, 8.0 + h), ("both", 2.0 * disc + cone, 9.0 + h)]
        {
            let s = made(json!({"flange": flange, "flangeHeight": h}));
            close(kernel::volume(&s), bare + more);
            let b = kernel::bbox(&s).expect("a box");
            assert!((b[5] - tall).abs() < 1e-3 && b[2].abs() < 1e-3 && (b[3] - wide).abs() < 1e-3, "{flange}: {b:?}");
            let s = made(json!({"flange": flange, "flangeHeight": h, "hubHeight": 5.5, "hubDiameter": 9}));
            close(kernel::volume(&s), bare + more + (PI * 4.5 * 4.5 - HOLE) * 5.5);
            assert!((kernel::bbox(&s).expect("a box")[5] - tall - 5.5).abs() < 1e-3, "{flange}");
        }
    }
    // Without flanges the hub stands on the teeth, a wider one than them too.
    for d in [9.0f64, 20.0] {
        let s = made(json!({"hubHeight": 5.5, "hubDiameter": d}));
        close(kernel::volume(&s), bare + (PI * d * d / 4.0 - HOLE) * 5.5);
    }
    // The form's own values, for every belt.
    for belt in ["GT2", "HTD3M", "HTD5M"] {
        sound(&build(vec![json!({"id": "p1", "type": "beltPulley", "belt": belt, "hubHeight": 4})]), 1);
    }
}

/// Whether the point is in solid material.
fn solid_at(s: &Shape, p: [f64; 3]) -> bool {
    let speck = kernel::translated(&kernel::make_box(0.02, 0.02, 0.02).expect("a speck"), p).expect("moves");
    shared(s, &speck) > 4e-6
}

#[isolated_test]
fn the_first_groove_is_on_x_and_the_upper_flange_slopes() {
    if !built() {
        return;
    }
    let s = made(json!({"flange": "both", "flangeHeight": 2}));
    let r = 20.0 / PI - 0.254;
    assert!(!solid_at(&s, [r - 0.4, 0.0, 4.0]) && solid_at(&s, [0.0, r - 0.95, 4.0]));
    let a = PI / 20.0;
    assert!(solid_at(&s, [(r - 0.1) * a.cos(), (r - 0.1) * a.sin(), 4.0]));
    // The teeth end at 8, the cone reaches the rim at 10.
    for out in [0.5, 1.0, 1.5] {
        assert!(solid_at(&s, [r + out, 0.0, 8.0 + out + 0.05]), "over the slope at {out}");
        assert!(!solid_at(&s, [r + out, 0.0, 8.0 + out - 0.05]), "under the slope at {out}");
    }
}

#[isolated_test]
fn a_pulley_stands_on_a_flat_face_and_around_a_shaft() {
    if !built() {
        return;
    }
    let middle = |r: &Rebuild| kernel::center_of_mass(&r.bodies[1].shape).expect("a center");
    let near = |a: [f64; 3], b: [f64; 3]| {
        let off = a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
        assert!(off < 1e-3, "{a:?} is not {b:?}");
    };
    let (mut doc, at) = slanted(json!({"id": "b", "type": "box", "length": 30, "width": 20, "height": 12}));
    doc.push(pulley(json!({"face": face_at(at([3.0, 2.0, 6.0])), "lift": 1.5, "angle": 13})));
    let r = build(doc);
    sound(&r, 2);
    near(middle(&r), at([0.0, 0.0, 6.0 + 1.5 + 3.5]));

    let (mut doc, at) = slanted(json!({"id": "c", "type": "cylinder", "radius": 2.5, "height": 60}));
    doc.push(pulley(json!({"face": face_at(at([2.5, 0.0, 4.0])), "lift": 8})));
    let r = build(doc);
    sound(&r, 2);
    near(middle(&r), at([0.0, 0.0, -30.0 + 8.0 + 3.5]));
    assert!(shared(&r.bodies[0].shape, &r.bodies[1].shape) < 1e-6, "the shaft runs into the pulley");
}

#[isolated_test]
fn a_pulley_follows_its_parameters_and_keeps_its_body_id() {
    if !built() {
        return;
    }
    let after = json!({"id": "bx", "type": "box", "length": 5, "width": 6, "height": 7});
    let mut ids = json!({});
    let mut step = |with: Value, params: Value| {
        let doc = json!({"parameters": params, "bodyIds": ids.clone(), "features": [pulley(with), after.clone()]});
        let r = build_doc(doc);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        ids = serde_json::to_value(&r.body_ids).expect("a map");
        let names = r.bodies.iter().map(|b| (b.name.clone(), b.id.clone())).collect::<Vec<_>>();
        (names, kernel::volume(&r.bodies[0].shape))
    };
    let bound = json!({"teeth": "n", "clearance": "c", "beltWidth": "w", "bore": 0});
    let (first, v) = step(bound.clone(), json!({"n": 20, "c": 0.1, "w": 6}));
    assert_eq!(first.len(), 2);
    close(v, TOOTHED * 7.0);
    let (now, v) = step(bound, json!({"n": 20, "c": 0, "w": 9}));
    assert_eq!(now, first);
    close(v, 102.6657 * 10.0);
    for with in [
        json!({"teeth": 24}),
        json!({"belt": "HTD5M", "flange": "both"}),
        json!({"hubHeight": 6, "flatDepth": 0.5}),
        json!({}),
    ] {
        assert_eq!(step(with, json!({})).0, first);
    }
}

#[isolated_test]
fn a_pulley_that_cannot_be_made_is_refused_in_plain_words() {
    if !built() {
        return;
    }
    let cases = [
        (json!({"teeth": 20.5}), "the pulley must be a whole number of teeth"),
        (json!({"teeth": 9}), "the pulley must have 10 to 200 teeth"),
        (json!({"teeth": 201}), "the pulley must have 10 to 200 teeth"),
        (json!({"beltWidth": 0}), "the belt width must be more than 0"),
        (json!({"clearance": -0.1}), "the clearance must be 0 or more"),
        (json!({"flange": "both", "flangeHeight": 0}), "the flange height must be more than 0"),
        (json!({"hubHeight": -1}), "the hub height must be 0 or more"),
        (json!({"hubHeight": 5, "hubDiameter": 0}), "the hub diameter must be more than 0"),
        (json!({"bore": -1}), "the bore must be 0 or more"),
        (json!({"boreClearance": -1}), "the bore clearance must be 0 or more"),
        (json!({"flatDepth": 2.5}), "the flat depth must be less than half the bore"),
        (json!({"bore": 8.9}), "the bore leaves the pulley less than 0.8 mm under the teeth, make it 8.89 mm or less"),
        (
            json!({"bore": 5, "boreClearance": 0.2, "hubHeight": 5, "hubDiameter": 6.7}),
            "the bore leaves the hub less than 0.8 mm, make the hub 6.8 mm wide or more",
        ),
        (
            json!({"belt": "HTD3M", "teeth": 10}),
            "the grooves meet, set the clearance to 0.05 or less, or use 13 teeth or more",
        ),
        (json!({"clearance": 0.4}), "the grooves meet, set the clearance to 0.19 or less"),
        (json!({"clearance": 50}), "the grooves meet, set the clearance to 0.19 or less"),
        (json!({"belt": "T5"}), "belt must be one of GT2, HTD3M, HTD5M"),
    ];
    for (with, said) in cases {
        refuses(&build(vec![pulley(with)]), said);
    }
    // The other side of each, a number that a missing part does not read too.
    for with in [
        json!({"teeth": 10, "bore": 2.52}),
        json!({"bore": 8.89}),
        json!({"boreClearance": 0.2, "hubHeight": 5, "hubDiameter": 6.8}),
        json!({"belt": "HTD3M", "teeth": 10, "clearance": 0.05, "bore": 0}),
        json!({"belt": "HTD3M", "teeth": 13}),
        json!({"clearance": 0.19}),
        json!({"flangeHeight": 0, "hubDiameter": 0}),
    ] {
        made(with);
    }
}

#[isolated_test]
fn the_largest_pulley_builds_well_inside_its_time() {
    if !built() {
        return;
    }
    for belt in ["GT2", "HTD5M"] {
        let from = Instant::now();
        made(json!({"belt": belt, "teeth": 200, "beltWidth": 25, "flange": "both", "hubHeight": 8}));
        let took = from.elapsed();
        eprintln!("{belt}: {took:?}");
        assert!(took < Duration::from_secs(30), "{belt}: {took:?}");
    }
}
