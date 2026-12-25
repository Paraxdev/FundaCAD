//! Rib and web: exact volumes against walls worked out by hand, off the origin and turned in space, and every refusal.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn build(params: Value, features: Vec<Value>) -> Rebuild {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    let t0 = std::time::Instant::now();
    let doc = json!({ "parameters": params, "features": features });
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    let r = builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled");
    eprintln!("TM build {:.1}", t0.elapsed().as_secs_f64() * 1e3);
    r
}

fn ok(r: &Rebuild) {
    let errors: Vec<&String> = r.errors.iter().map(|e| &e.message).collect();
    assert!(errors.is_empty(), "errors: {errors:?}");
}

fn vol(r: &Rebuild, i: usize) -> f64 {
    kernel::volume_precise(&r.bodies[i].shape)
}

/// The volume a feature list's last step adds, with the body checked to be one sound solid under its old id.
#[track_caller]
fn added(params: Value, features: Vec<Value>) -> f64 {
    let before = build(params.clone(), features[..features.len() - 1].to_vec());
    ok(&before);
    let after = build(params, features);
    ok(&after);
    assert_eq!(after.bodies.len(), before.bodies.len());
    let ids = |r: &Rebuild| r.bodies.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&after), ids(&before));
    for (a, b) in after.bodies.iter().zip(&before.bodies) {
        assert_eq!(kernel::count(&a.shape, kernel::Kind::Solid), kernel::count(&b.shape, kernel::Kind::Solid));
        assert_eq!(kernel::open_edge_count(&a.shape), 0);
    }
    (0..after.bodies.len()).map(|i| vol(&after, i) - vol(&before, i)).sum()
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-3, "{a} != {b}");
}

#[track_caller]
fn refused(features: Vec<Value>, part: &str) {
    let r = build(json!({}), features);
    assert!(
        r.errors.iter().any(|e| e.message.contains(part)),
        "wanted {part:?}, got {:?}",
        r.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
}

fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"id": id, "type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
}

fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({"id": id, "type": "rectangle", "x": x, "y": y, "width": w, "height": h})
}

fn sketch(id: &str, plane: &Value, ents: Vec<Value>) -> Value {
    json!({"id": id, "type": "sketch", "plane": plane, "entities": ents})
}

fn plane(o: [f64; 3], n: [f64; 3], x: [f64; 3]) -> Value {
    json!({"origin": o, "normal": n, "xdir": x})
}

/// A plane standing on edge off the origin, and one turned out of every world plane.
fn upright() -> Value {
    plane([40.0, -15.0, 7.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0])
}
fn turned() -> Value {
    plane([-21.0, 33.0, 12.0], [2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0], [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0])
}

/// An L bracket with 5 mm flanges and its inner corner at the sketch's origin, 40 wide across the sketch.
fn bracket(p: &Value) -> Vec<Value> {
    let pts = [[-5., -5.], [50., -5.], [50., 0.], [0., 0.], [0., 45.], [-5., 45.]];
    let ents = (0..6).map(|i| line(&format!("e{i}"), pts[i], pts[(i + 1) % 6])).collect();
    vec![
        sketch("s1", p, ents),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 20, "symmetric": true, "operation": "new"}),
    ]
}

fn rib(extra: Value) -> Value {
    let mut f = json!({"id": "r1", "type": "rib", "sketch": "s2", "kind": "rib", "thickness": 4});
    for (k, v) in extra.as_object().unwrap() {
        f[k] = v.clone();
    }
    f
}

fn web(extra: Value) -> Value {
    let mut f = rib(extra);
    f["kind"] = json!("web");
    f
}

fn plus(mut base: Vec<Value>, more: Vec<Value>) -> Vec<Value> {
    base.extend(more);
    base
}

fn gusset(p: &Value, ends: [[f64; 2]; 2], extra: Value) -> Vec<Value> {
    plus(bracket(p), vec![sketch("s2", p, vec![line("g", ends[0], ends[1])]), rib(extra)])
}

#[test]
fn a_gusset_is_the_triangle_times_its_thickness_wherever_the_bracket_stands() {
    for p in [upright(), turned()] {
        near(added(json!({}), gusset(&p, [[0., 30.], [24., 0.]], json!({}))), 30.0 * 24.0 / 2.0 * 4.0);
        near(added(json!({}), gusset(&p, [[24., 0.], [0., 30.]], json!({}))), 30.0 * 24.0 / 2.0 * 4.0);
    }
}

/// The band `d` deep along a gusset's 38.4 mm edge, toward the corner or out of it, `t` thick.
fn band(d: f64, t: f64, toward: bool) -> f64 {
    let high = 720.0 / 1476f64.sqrt();
    360.0 * t * if toward { 1.0 - (1.0 - d / high).powi(2) } else { (1.0 + d / high).powi(2) - 1.0 }
}

#[test]
fn a_depth_fills_toward_the_corner_whichever_way_the_line_is_drawn() {
    for p in [upright(), turned()] {
        for ends in [[[0., 30.], [24., 0.]], [[24., 0.], [0., 30.]]] {
            for d in [3.0, 10.0] {
                near(added(json!({}), gusset(&p, ends, json!({"depth": d}))), band(d, 4.0, true));
            }
            near(added(json!({}), gusset(&p, ends, json!({"depth": 100}))), 1440.0);
            for d in [3.0, 8.0] {
                near(added(json!({}), gusset(&p, ends, json!({"depth": d, "flip": true}))), band(d, 4.0, false));
            }
            // 10 mm out of the corner the band runs over the top of the 45 mm flange.
            refused(gusset(&p, ends, json!({"depth": 10, "flip": true})), "open on the far side. Turn Flip off");
        }
    }
}

#[test]
fn a_depth_does_not_close_a_room_that_is_open_both_ways() {
    // Two posts with nothing between them, a line from one to the other.
    let p = turned();
    let f = |extra: Value| {
        vec![
            sketch(
                "s1",
                &p,
                vec![rect("a", -20., 0., 10., 40.), rect("b", 20., 0., 10., 40.), rect("c", 0., -100., 50., 5.)],
            ),
            json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 20, "symmetric": true, "operation": "new"}),
            sketch("s2", &p, vec![line("m", [-15., 5.], [15., 6.])]),
            rib(extra),
        ]
    };
    for flip in [false, true] {
        refused(f(json!({"flip": flip, "depth": 3})), "open on the far side. Move the line");
        refused(f(json!({"flip": flip})), "open on the far side. Move the line");
    }
}

#[test]
fn ends_a_millimetre_short_or_inside_the_part_give_the_same_gusset() {
    let (u, v) = (24.0 / 1476f64.sqrt(), -30.0 / 1476f64.sqrt());
    let short = [[u, 30.0 + v], [24.0 - u, -v]];
    let inside = [[-u, 30.0 - v], [24.0 + u, v]];
    for ends in [short, inside] {
        near(added(json!({}), gusset(&turned(), ends, json!({}))), 1440.0);
    }
}

#[test]
fn a_line_that_runs_on_past_the_part_gives_the_gusset_between_its_walls() {
    let at = |s: f64| [24.0 * s, 30.0 - 30.0 * s];
    for p in [upright(), turned()] {
        for (a, b) in [(-0.2, 1.0), (-0.22, 1.0), (0.0, 1.5), (-0.5, 1.4), (1.4, -0.5), (0.05, 1.5)] {
            near(added(json!({}), gusset(&p, [at(a), at(b)], json!({}))), 1440.0);
        }
        near(added(json!({}), gusset(&p, [at(-0.5), at(1.4)], json!({"side": "inside", "depth": 40}))), 1440.0);
        // A quarter round and straight runs on past both flanges.
        let k = 30.0 - 30.0 / 2f64.sqrt();
        let arc = json!({"id": "g", "type": "arc", "x1": 0, "y1": 30, "mx": k, "my": k, "x2": 30, "y2": 0});
        let past = vec![line("a", [-9., 30.], [0., 30.]), arc, line("b", [30., 0.], [30., -9.])];
        let f = plus(bracket(&p), vec![sketch("s2", &p, past), rib(json!({}))]);
        near(added(json!({}), f), 900.0 * (1.0 - std::f64::consts::FRAC_PI_4) * 4.0);
    }
}

#[test]
fn each_side_of_a_rib_lies_on_its_side_of_the_sketch() {
    for (side, lo, hi) in [("center", -2.0, 2.0), ("inside", 0.0, 4.0), ("outside", -4.0, 0.0)] {
        let p = upright();
        let f = gusset(&p, [[0., 30.], [24., 0.]], json!({"side": side}));
        near(added(json!({}), f.clone()), 1440.0);
        let r = build(json!({}), f);
        // The middle of the triangle, across the sketch along its normal, which points to -y.
        for w in [-3.0, -1.0, 1.0, 3.0] {
            let got = kernel::point_inside(&r.bodies[0].shape, [40.0 + 8.0, -15.0 - w, 7.0 + 10.0], 1e-6);
            assert_eq!(got, lo < w && w < hi, "{side} at {w}");
        }
    }
}

#[test]
fn a_rib_flush_with_the_side_of_the_part_builds() {
    let p = plane([40.0, 5.0, 7.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
    let f = plus(
        bracket(&upright()),
        vec![sketch("s2", &p, vec![line("g", [0., 30.], [24., 0.])]), rib(json!({"side": "inside"}))],
    );
    near(added(json!({}), f), 1440.0);
}

#[test]
fn a_bolt_hole_under_a_gusset_stays_empty() {
    for d in [3.0, 9.0] {
        let hole = plus(
            bracket(&upright()),
            vec![
                sketch(
                    "s3",
                    &plane([0., 0., 7.0], [0., 0., 1.], [1., 0., 0.]),
                    vec![json!({"id": "c", "type": "circle", "x": 51, "y": -15, "radius": d / 2.0})],
                ),
                json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": 6, "symmetric": true, "operation": "cut"}),
                sketch("s2", &upright(), vec![line("g", [0., 30.], [24., 0.])]),
                rib(json!({})),
            ],
        );
        near(added(json!({}), hole), 1440.0);
    }
}

#[test]
fn a_rib_meets_a_round_wall_without_a_gap() {
    // A post of radius 10 on a plate, its axis at the sketch's x = 0. The room is under the line from (10, 20) to
    // (30, 0), less what the round wall gives back at each z across the 4 mm thickness.
    let p = plane([12.0, -9.0, 3.0], [0., 0., 1.], [1., 0., 0.]);
    let up = plane([12.0, -9.0, 3.0], [0., -1., 0.], [1., 0., 0.]);
    let f = vec![
        sketch("s1", &p, vec![rect("a", 0., 0., 80., 60.)]),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": -5, "operation": "new"}),
        sketch("s4", &p, vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": 10})]),
        json!({"id": "x4", "type": "extrude", "sketch": "s4", "distance": 40, "operation": "join"}),
        sketch("s2", &up, vec![line("g", [11., 19.], [29., 1.])]),
        rib(json!({})),
    ];
    let steps = 20000;
    let want: f64 = (0..steps)
        .map(|i| {
            let y = -2.0 + 4.0 * (f64::from(i) + 0.5) / f64::from(steps);
            let run = 30.0 - (100.0 - y * y).sqrt();
            run * run / 2.0
        })
        .sum::<f64>()
        * 4.0
        / f64::from(steps);
    near(added(json!({}), f.clone()), want);
    // A hole through the post, its mouth behind the wall.
    let side = plane([12.0, -9.0, 9.0], [1., 0., 0.], [0., 1., 0.]);
    for r in [1.0, 3.0] {
        let mut drilled = f[..4].to_vec();
        drilled.push(sketch("s5", &side, vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": r})]));
        drilled.push(json!({"id": "x5", "type": "extrude", "sketch": "s5", "distance": 20, "symmetric": true, "operation": "cut"}));
        drilled.extend(f[4..].to_vec());
        near(added(json!({}), drilled), want);
    }
}

#[test]
fn a_rib_along_an_arc_fills_under_the_arc() {
    // A quarter round from (0, 30) to (30, 0) bulging to the corner, its centre at (30, 30).
    let k = 30.0 - 30.0 / 2f64.sqrt();
    let arc = json!({"id": "g", "type": "arc", "x1": 0, "y1": 30, "mx": k, "my": k, "x2": 30, "y2": 0});
    let f = plus(bracket(&turned()), vec![sketch("s2", &turned(), vec![arc]), rib(json!({}))]);
    near(added(json!({}), f), 900.0 * (1.0 - std::f64::consts::FRAC_PI_4) * 4.0);
}

#[test]
fn a_part_that_falls_away_under_the_line_leaves_no_gap() {
    // A dovetail groove, 20 wide at the mouth, 40 at its floor 10 down, and a line across just below the mouth.
    let p = turned();
    let pts = [[-40., -20.], [40., -20.], [40., 0.], [10., 0.], [20., -10.], [-20., -10.], [-10., 0.], [-40., 0.]];
    let ents = (0..8).map(|i| line(&format!("e{i}"), pts[i], pts[(i + 1) % 8])).collect();
    let f = vec![
        sketch("s1", &p, ents),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 20, "symmetric": true, "operation": "new"}),
        sketch("s2", &p, vec![line("m", [-10., -1.], [10., -1.])]),
        rib(json!({})),
    ];
    near(added(json!({}), f), (22.0 + 40.0) / 2.0 * 9.0 * 4.0);
}

/// A box 80 by 60 outside, walls 5, floor 4 and rim at height 30, open at the top, placed by `p` at its middle.
fn open_box(p: &Value) -> Vec<Value> {
    vec![
        sketch("s1", p, vec![rect("a", 0., 0., 80., 60.)]),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": -30, "operation": "new"}),
        sketch("s4", p, vec![rect("b", 0., 0., 70., 50.)]),
        json!({"id": "x4", "type": "extrude", "sketch": "s4", "distance": -26, "operation": "cut"}),
    ]
}

fn cross(reach: f64) -> Vec<Value> {
    vec![line("h", [-reach, 3.], [reach, 3.]), line("v", [6., 10.0 - reach], [6., reach - 10.0])]
}

#[test]
fn a_web_cross_runs_down_to_the_floor_of_an_open_box() {
    // Walls 70 and 50 long and 4 thick, sharing one 4 by 4 square, 26 deep.
    let want = (70.0 * 4.0 + 50.0 * 4.0 - 16.0) * 26.0;
    for p in [plane([5., 60., 31.], [0., 0., 1.], [0.6, 0.8, 0.]), turned()] {
        for reach in [35.0, 34.0, 37.0] {
            near(added(json!({}), plus(open_box(&p), vec![sketch("s2", &p, cross(reach)), web(json!({}))])), want);
        }
    }
}

#[test]
fn a_slanted_web_meets_flat_and_round_walls_over_its_whole_width() {
    let p = turned();
    let f = plus(open_box(&p), vec![sketch("s2", &p, vec![line("h", [-33., -10.], [34., 10.])]), web(json!({}))]);
    near(added(json!({}), f), 70.0 * 4.0 * (1.0 + (20f64 / 67.0).powi(2)).sqrt() * 26.0);

    let bore = vec![
        sketch("s1", &p, vec![rect("a", 0., 0., 80., 60.)]),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": -30, "operation": "new"}),
        sketch("s4", &p, vec![json!({"id": "b", "type": "circle", "x": 3, "y": 2, "radius": 20})]),
        json!({"id": "x4", "type": "extrude", "sketch": "s4", "distance": -26, "operation": "cut"}),
        sketch("s2", &p, vec![line("h", [-16., 2.], [22., 2.])]),
        web(json!({})),
    ];
    let half = 2.0 * 396f64.sqrt() + 400.0 * (0.1f64).asin();
    near(added(json!({}), bore), 2.0 * half * 26.0);
}

#[test]
fn a_web_drawn_the_other_way_up_still_finds_the_floor_and_a_depth_stops_it() {
    let p = plane([5., 60., 31.], [0., 0., 1.], [0.6, 0.8, 0.]);
    let mirrored = plane([5., 60., 31.], [0., 0., -1.], [0.6, 0.8, 0.]);
    let l = vec![line("h", [-34., 3.], [34., 3.])];
    near(
        added(json!({}), plus(open_box(&p), vec![sketch("s2", &mirrored, l.clone()), web(json!({}))])),
        70.0 * 4.0 * 26.0,
    );
    near(added(json!({}), plus(open_box(&p), vec![sketch("s2", &p, l), web(json!({"depth": 10}))])), 70.0 * 4.0 * 10.0);
    for p in [p, turned()] {
        let f = plus(open_box(&p), vec![sketch("s2", &p, cross(34.0)), web(json!({"depth": 10}))]);
        near(added(json!({}), f), (70.0 * 4.0 + 50.0 * 4.0 - 16.0) * 10.0);
    }
}

#[test]
fn a_web_over_a_hole_or_a_pocket_stops_at_the_floor() {
    let p = turned();
    let want = (70.0 * 4.0 + 50.0 * 4.0 - 16.0) * 26.0;
    // One under the crossing, one under the end of nothing, wider and narrower than the wall, through and blind.
    for (x, y, r, d) in [(6.0, 3.0, 5.0, -40), (-20.0, 4.0, 1.0, -40), (-20.0, 4.0, 6.0, -28), (6.0, 3.0, 1.2, -28)] {
        let f = plus(
            open_box(&p),
            vec![
                sketch("s3", &p, vec![json!({"id": "c", "type": "circle", "x": x, "y": y, "radius": r})]),
                json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": d, "operation": "cut"}),
                sketch("s2", &p, cross(34.0)),
                web(json!({})),
            ],
        );
        near(added(json!({}), f), want);
    }
}

/// The open box with its four floor edges rounded, or the ones along the sketch's y at one or both ends.
fn round_floor(p: &Value, r: f64, at: &[[f64; 2]]) -> Vec<Value> {
    let v = |k: &str| [0, 1, 2].map(|i| p[k][i].as_f64().unwrap());
    let (o, n, x) = (v("origin"), v("normal"), v("xdir"));
    let y = [n[1] * x[2] - n[2] * x[1], n[2] * x[0] - n[0] * x[2], n[0] * x[1] - n[1] * x[0]];
    let edges: Vec<Value> = at
        .iter()
        .map(|q| {
            let p = [0, 1, 2].map(|i| o[i] + x[i] * q[0] + y[i] * q[1] - n[i] * 26.0);
            json!({"kind": "edge", "by": "nearest", "point": p, "body": "body1"})
        })
        .collect();
    plus(open_box(p), vec![json!({"id": "fl", "type": "fillet", "radius": r, "edges": edges})])
}

#[test]
fn a_web_over_a_filleted_floor_edge_fills_down_to_the_round() {
    let corner = |r: f64| (1.0 - std::f64::consts::FRAC_PI_4) * r * r;
    let (right, left) = ([35.0, 0.0], [-35.0, 0.0]);
    let all = [right, left, [0.0, 25.0], [0.0, -25.0]];
    for p in [plane([5., 60., 31.], [0., 0., 1.], [0.6, 0.8, 0.]), turned()] {
        // The last round reaches past the sketch plane.
        for (at, r, t) in [
            (vec![right], 6.0, 4.0),
            (vec![right], 3.0, 4.0),
            (vec![left], 6.0, 3.0),
            (vec![left, right], 2.0, 5.0),
            (vec![left, right], 14.0, 4.0),
            (all.to_vec(), 5.0, 4.0),
        ] {
            let f = plus(
                round_floor(&p, r, &at),
                vec![sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]), web(json!({"thickness": t}))],
            );
            near(added(json!({}), f), (70.0 * 26.0 - corner(r) * at.len().min(2) as f64) * t);
        }
        let f = plus(round_floor(&p, 5.0, &all), vec![sketch("s2", &p, cross(34.0)), web(json!({}))]);
        near(added(json!({}), f), (70.0 * 4.0 + 50.0 * 4.0 - 16.0) * 26.0 - corner(5.0) * 4.0 * 4.0);
    }
}

#[test]
fn a_hole_through_a_round_floor_edge_stays_empty_under_a_web() {
    // Straight down through the middle of the round, wider and narrower than the wall.
    let p = turned();
    let want = (70.0 * 26.0 - (1.0 - std::f64::consts::FRAC_PI_4) * 100.0) * 4.0;
    for r in [1.0, 3.0] {
        let f = plus(
            round_floor(&p, 10.0, &[[35.0, 0.0]]),
            vec![
                sketch("s3", &p, vec![json!({"id": "c", "type": "circle", "x": 30, "y": 3, "radius": r})]),
                json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -40, "operation": "cut"}),
                sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
                web(json!({})),
            ],
        );
        near(added(json!({}), f), want);
    }
}

/// A hole of radius `r` along `axis` from `at` outward, 80 long.
fn drilled(at: [f64; 3], axis: [f64; 3], xdir: [f64; 3], r: f64) -> Vec<Value> {
    vec![
        sketch("s3", &plane(at, axis, xdir), vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": r})]),
        json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": 80, "operation": "cut"}),
    ]
}

/// The space a wall over `x` by `y` closes off under z 40, over a surface at height `z`.
fn under(x: [f64; 2], y: [f64; 2], z: impl Fn(f64, f64) -> f64) -> f64 {
    const N: usize = 1000;
    const M: usize = 200;
    let (dx, dy) = ((x[1] - x[0]) / N as f64, (y[1] - y[0]) / M as f64);
    let at = |i: usize, j: usize| 40.0 - z(x[0] + (i as f64 + 0.5) * dx, y[0] + (j as f64 + 0.5) * dy);
    (0..N * M).map(|k| at(k / M, k % M)).sum::<f64>() * dx * dy
}

#[test]
fn a_web_over_a_hole_in_a_round_face_stops_at_that_face() {
    let top = plane([0., 0., 40.], [0., 0., 1.], [1., 0., 0.]);
    let prim = |mut f: Value, kind: &str| {
        f["id"] = json!("p");
        f["type"] = json!(kind);
        f
    };
    let sphere = prim(json!({"radius": 20}), "sphere");
    let cone = prim(json!({"bottomRadius": 30, "topRadius": 8, "height": 30}), "cone");
    let torus = prim(json!({"majorRadius": 30, "minorRadius": 10}), "torus");
    let on_sphere = |x: f64, y: f64| (400.0 - x * x - y * y).sqrt();
    let on_cone = |x: f64, y: f64| 15.0 - (x.hypot(y) - 8.0) * 30.0 / 22.0;
    let on_torus = |x: f64, y: f64| (100.0 - (x.hypot(y) - 30.0).powi(2)).sqrt();
    let cases: [(&Value, [f64; 2], f64, f64, f64); 4] = [
        (&sphere, [-10., 10.], 0.0, 8.0, under([-10., 10.], [-1.5, 2.5], on_sphere)),
        (&sphere, [-10., 10.], 4.0, 8.0, under([-10., 10.], [-1.5, 2.5], on_sphere)),
        (&cone, [10., 26.], 18.0, -8.0, under([10., 26.], [-1.5, 2.5], on_cone)),
        (&torus, [23., 37.], 30.0, 2.0, under([23., 37.], [-1.5, 2.5], on_torus)),
    ];
    for (part, x, hole, floor, want) in cases {
        // Wider and narrower than the wall, blind and right through.
        for (r, from) in [(3.0, floor), (1.0, floor), (3.0, -40.0), (1.0, -40.0)] {
            let f = plus(
                plus(vec![part.clone()], drilled([hole, 0., from], [0., 0., 1.], [1., 0., 0.], r)),
                vec![sketch("s2", &top, vec![line("h", [x[0], 0.5], [x[1], 0.5])]), web(json!({}))],
            );
            let got = added(json!({}), f.clone());
            assert!((got - want).abs() < 0.02, "{} r{r} from {from}: {got} != {want}", part["type"]);
            let b = build(json!({}), f);
            assert!(!kernel::point_inside(&b.bodies[0].shape, [hole + 0.2, 0.3, floor + 1.0], 1e-6));
        }
    }
}

#[test]
fn a_web_over_a_hole_in_a_spline_face_stops_at_that_face() {
    let up = plane([3., 30., -10.], [0., -1., 0.], [1., 0., 0.]);
    let curve = json!({"id": "g", "type": "spline",
        "points": [{"x": -30, "y": 0}, {"x": -12, "y": 14}, {"x": 9, "y": 8}, {"x": 30, "y": 16}]});
    let edges = vec![
        curve,
        line("a", [30., 16.], [30., -20.]),
        line("b", [30., -20.], [-30., -20.]),
        line("c", [-30., -20.], [-30., 0.]),
    ];
    let hill = vec![
        sketch("s1", &up, edges),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 60, "operation": "new"}),
    ];
    let top = plane([0., 0., 40.], [0., 0., 1.], [1., 0., 0.]);
    // Three rounds of different size stand in for a lofted skin, its one side face closes on itself.
    let round = |id: &str, z: f64, r: f64| {
        sketch(
            id,
            &plane([0., 0., z], [0., 0., 1.], [1., 0., 0.]),
            vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": r})],
        )
    };
    let vase = vec![
        round("l1", -30.0, 20.0),
        round("l2", 0.0, 12.0),
        round("l3", 30.0, 18.0),
        json!({"id": "lo", "type": "loft", "sketches": ["l1", "l2", "l3"], "operation": "new"}),
    ];
    let side = |s: f64| plane([40.0 * s, 0., 0.], [s, 0., 0.], [0., 1., 0.]);
    for (part, sketch_plane, l, axis, floor) in [
        (&hill, top, line("h", [-10., 0.5], [18., 1.5]), [0., 0., 1.], -20.0),
        (&vase, side(1.0), line("h", [0.5, -8.], [1.0, 9.]), [1., 0., 0.], 4.0),
        (&vase, side(-1.0), line("h", [0.5, -8.], [1.0, 9.]), [-1., 0., 0.], 4.0),
    ] {
        let wall = vec![sketch("s2", &sketch_plane, vec![l]), web(json!({}))];
        let want = added(json!({}), plus(part.clone(), wall.clone()));
        assert!(want > 1000.0);
        for (r, from) in [(3.0, floor), (1.0, floor), (3.0, -45.0), (1.0, -45.0)] {
            let at = axis.map(|a: f64| a * from);
            let f = plus(plus(part.clone(), drilled(at, axis, [0., 1., 0.], r)), wall.clone());
            let got = added(json!({}), f.clone());
            assert!((got - want).abs() < 0.02, "r{r} from {from}: {got} != {want}");
            let b = build(json!({}), f);
            assert!(!kernel::point_inside(&b.bodies[0].shape, axis.map(|a| a * (floor + 1.0)), 1e-6));
        }
    }
}

#[test]
fn a_web_over_a_hole_across_the_edge_of_two_faces_keeps_it_open() {
    let top = plane([0., 0., 40.], [0., 0., 1.], [1., 0., 0.]);
    let cone = json!({"id": "p", "type": "cone", "bottomRadius": 30, "topRadius": 8, "height": 30});
    let wall = |x: [f64; 2]| vec![sketch("s2", &top, vec![line("h", [x[0], 0.5], [x[1], 0.5])]), web(json!({}))];
    let hole = |r: f64| drilled([8., 0., -8.], [0., 0., 1.], [1., 0., 0.], r);
    let on_cone = |x: f64, y: f64| (15.0 - (x.hypot(y) - 8.0) * 30.0 / 22.0).min(15.0);
    for r in [1.0, 3.0] {
        let got = added(json!({}), plus(plus(vec![cone.clone()], hole(r)), wall([-6., 20.])));
        assert!((got - under([-6., 20.], [-1.5, 2.5], on_cone)).abs() < 0.02, "r{r}: {got}");
    }
    // Beside the hole the same wall builds.
    let beside = plus(plus(vec![cone], hole(3.0)), wall([12., 24.]));
    assert!((added(json!({}), beside) - under([12., 24.], [-1.5, 2.5], on_cone)).abs() < 0.02);
    let p = turned();
    let f = plus(
        round_floor(&p, 10.0, &[[35.0, 0.0]]),
        vec![
            sketch("s3", &p, vec![json!({"id": "c", "type": "circle", "x": 25, "y": 3, "radius": 3})]),
            json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -29, "operation": "cut"}),
            sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
            web(json!({})),
        ],
    );
    near(added(json!({}), f), OVER_ROUND);
}

#[test]
fn a_web_steps_down_with_the_floor() {
    let p = plane([5., 60., 31.], [0., 0., 1.], [0.6, 0.8, 0.]);
    // A 20 wide step 6 high against the wall at x = -35.
    let f = plus(
        open_box(&p),
        vec![
            sketch("s3", &p, vec![rect("c", -25., 0., 20., 50.)]),
            json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -10, "startType": "offset", "startOffset": -20, "operation": "join"}),
            sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
            web(json!({})),
        ],
    );
    near(added(json!({}), f), (20.0 * 20.0 + 50.0 * 26.0) * 4.0);
}

#[test]
fn a_free_standing_web_keeps_its_ends_and_each_side_moves_it() {
    let p = plane([5., 60., 31.], [0., 0., 1.], [1., 0., 0.]);
    let q = plane([5., 60., 43.], [0., 0., 1.], [1., 0., 0.]);
    for (side, y0) in [("center", -2.0), ("inside", 0.0), ("outside", -4.0)] {
        let f = vec![
            sketch("s1", &p, vec![rect("a", 0., 0., 80., 60.)]),
            json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": -5, "operation": "new"}),
            sketch("s2", &q, vec![line("h", [-10., 3.], [20., 3.])]),
            web(json!({"side": side})),
        ];
        near(added(json!({}), f.clone()), 30.0 * 4.0 * 12.0);
        let r = build(json!({}), f);
        for w in [-3.0, -1.0, 1.0, 3.0] {
            let got = kernel::point_inside(&r.bodies[0].shape, [5.0, 63.0 + w, 37.0], 1e-6);
            assert_eq!(got, y0 < w && w < y0 + 4.0, "{side} at {w}");
        }
    }
}

#[test]
fn flip_fills_the_other_way() {
    // A tube 40 by 40 outside with 5 walls, a line across its middle has a closed room on both sides.
    let p = turned();
    let tube = vec![
        sketch("s1", &p, vec![rect("a", 0., 0., 40., 40.)]),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 20, "symmetric": true, "operation": "new"}),
        sketch("s4", &p, vec![rect("b", 0., 0., 30., 30.)]),
        json!({"id": "x4", "type": "extrude", "sketch": "s4", "distance": 30, "symmetric": true, "operation": "cut"}),
    ];
    let l = sketch("s2", &p, vec![line("m", [-15., 5.], [15., 5.])]);
    let a = added(json!({}), plus(tube.clone(), vec![l.clone(), rib(json!({}))]));
    let b = added(json!({}), plus(tube.clone(), vec![l, rib(json!({"flip": true}))]));
    near(a, 30.0 * 10.0 * 4.0);
    near(b, 30.0 * 20.0 * 4.0);
    let back = sketch("s2", &p, vec![line("m", [15., 5.], [-15., 5.])]);
    near(added(json!({}), plus(tube.clone(), vec![back.clone(), rib(json!({}))])), a);
    near(added(json!({}), plus(tube.clone(), vec![back.clone(), rib(json!({"flip": true}))])), b);
    // 12 deep reaches the wall on the near side only.
    near(added(json!({}), plus(tube.clone(), vec![back.clone(), rib(json!({"depth": 12}))])), a);
    near(added(json!({}), plus(tube, vec![back, rib(json!({"depth": 12, "flip": true}))])), 30.0 * 12.0 * 4.0);
}

#[test]
fn the_named_body_gets_the_rib_and_a_parameter_drives_it() {
    let far = json!({"id": "bx", "type": "box", "length": 5, "width": 5, "height": 5});
    let f = plus(vec![far], gusset(&upright(), [[0., 30.], [24., 0.]], json!({"thickness": "t"})));
    for t in [2.5, 6.0] {
        near(added(json!({"t": t}), f.clone()), 360.0 * t);
    }
}

#[test]
fn a_fillet_on_the_ribs_edge_survives_a_new_thickness() {
    let mut f = gusset(&upright(), [[0., 30.], [24., 0.]], json!({"thickness": "t"}));
    // The long edge of the sloped face on the +y side.
    let probe = build(json!({"t": 4}), f.clone());
    ok(&probe);
    f.push(json!({"id": "fl", "type": "fillet", "radius": 0.5,
        "edges": [{"kind": "edge", "by": "nearest", "point": [52.0, -13.0, 22.0], "body": probe.bodies[0].id}]}));
    let mut cut = Vec::new();
    for t in [4.0, 5.0] {
        let mut plain = f.clone();
        plain.pop();
        let (a, b) = (build(json!({"t": t}), plain), build(json!({"t": t}), f.clone()));
        ok(&b);
        cut.push(vol(&a, 0) - vol(&b, 0));
    }
    // (1 - pi / 4) r^2 along a 38.4 mm edge, the ends run into the flanges.
    for c in &cut {
        assert!((c - 0.0536505 * 38.42).abs() < 0.1, "{cut:?}");
    }
}

#[test]
fn a_rib_can_be_patterned() {
    let mut f = gusset(&upright(), [[0., 30.], [24., 0.]], json!({}));
    f.push(json!({"id": "p1", "type": "patternLinear", "features": ["r1"], "axis": "Y", "count": 2, "spacing": 10}));
    near(added(json!({}), f), 1440.0);
}

#[test]
fn a_rib_that_cannot_be_built_says_why() {
    let p = upright();
    let ends = [[0., 30.], [24., 0.]];
    refused(gusset(&p, [[30., 30.], [40., 30.]], json!({})), "never meets the part");
    // Through one flange only, from free air or from inside it.
    refused(gusset(&p, [[-9., 30.], [9., 60.]], json!({})), "never meets the part");
    refused(gusset(&p, [[-9., 30.], [9., 30.]], json!({})), "never meets the part");
    refused(gusset(&p, [[-2., 30.], [9., 30.]], json!({})), "never meets the part");
    refused(gusset(&p, ends, json!({"flip": true})), "open on the far side. Turn Flip off, or move the line");
    let spline = json!({"id": "g", "type": "spline",
        "points": [{"x": 0, "y": 30}, {"x": 10, "y": 10}, {"x": 24, "y": 0}]});
    refused(
        plus(bracket(&p), vec![sketch("s2", &p, vec![spline]), rib(json!({}))]),
        "curve g is a spline, a rib follows lines and arcs",
    );
    refused(gusset(&p, ends, json!({"thickness": 0})), "a rib needs a thickness greater than 0, it has 0");
    refused(gusset(&p, ends, json!({"thickness": -2})), "a rib needs a thickness greater than 0, it has -2");
    refused(gusset(&p, ends, json!({"thickness": 44})), "open on the far side. Move the line");
    refused(gusset(&p, ends, json!({"depth": 0})), "a rib needs a depth greater than 0");
    refused(gusset(&p, ends, json!({"side": "twoSides"})), "is not one of center, inside or outside");
    refused(gusset(&p, ends, json!({"kind": "fin"})), "is not rib or web");
    refused(gusset(&p, ends, json!({"body": "body9"})), "no body called body9");
    refused(
        plus(bracket(&p), vec![sketch("s2", &p, vec![rect("q", 20., 20., 5., 5.)]), rib(json!({}))]),
        "only closed areas",
    );
}

#[test]
fn a_web_that_cannot_be_built_says_why() {
    let p = turned();
    let at = |ents: Vec<Value>, extra: Value| plus(open_box(&p), vec![sketch("s2", &p, ents), web(extra)]);
    refused(at(vec![line("h", [60., 0.], [70., 10.])], json!({})), "never meets the part");
    refused(at(vec![line("h", [-34., 0.], [34., 0.])], json!({"flip": true})), "never meets the part");
    refused(
        at(vec![line("h", [-34., 0.], [34., 0.])], json!({"thickness": 0})),
        "a web needs a thickness greater than 0, it has 0",
    );
    refused(
        at(vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": 9})], json!({})),
        "only closed areas",
    );
    // Past the edge of the box the wall would fall for ever.
    refused(at(vec![line("h", [38., 0.], [60., 0.])], json!({})), "no closed room");
}

#[test]
fn a_web_line_that_ends_over_a_bore_never_fills_it() {
    let top = plane([5., 60., 40.], [0., 0., 1.], [0.6, 0.8, 0.]);
    let base = plane([5., 60., 0.], [0., 0., 1.], [0.6, 0.8, 0.]);
    let post = |r: f64| {
        let circle = |r: f64| vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": r})];
        vec![
            sketch("s1", &base, circle(25.)),
            json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 25, "operation": "new"}),
            sketch("s3", &base, circle(r)),
            json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": 80, "startType": "offset", "startOffset": 5, "operation": "cut"}),
        ]
    };
    let wall = |x: [f64; 2]| vec![sketch("s2", &top, vec![line("h", [x[0], 0.5], [x[1], 0.5])]), web(json!({}))];
    near(added(json!({}), plus(post(6.0), wall([-15., 2.]))), 17.0 * 4.0 * 15.0);
    near(added(json!({}), plus(post(6.0), wall([-15., 15.]))), 30.0 * 4.0 * 15.0);
    // A line wholly inside a wide bore goes down to its floor.
    near(added(json!({}), plus(post(15.0), wall([-10., 10.]))), 20.0 * 4.0 * 35.0);
}

#[test]
fn a_web_closes_a_hole_in_a_fillet_round_a_post() {
    let base = plane([0., 0., 0.], [0., 0., 1.], [1., 0., 0.]);
    let top = plane([0., 0., 40.], [0., 0., 1.], [1., 0., 0.]);
    let post = vec![
        sketch("s1", &base, vec![json!({"id": "c", "type": "circle", "x": 0, "y": 0, "radius": 25})]),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 25, "operation": "new"}),
        json!({"id": "fl", "type": "fillet", "radius": 8, "edges": [{"kind": "edge", "by": "nearest", "point": [25, 0, 25], "body": "body1"}]}),
    ];
    let wall = vec![sketch("s2", &top, vec![line("h", [-10., 0.5], [23.5, 0.5])]), web(json!({}))];
    let round = |x: f64, y: f64| 17.0 + (64.0 - (x.hypot(y) - 17.0).max(0.0).powi(2)).sqrt();
    let want = under([-10., 23.5], [-1.5, 2.5], round);
    // The last one lies half in the flat top.
    for (x, from) in [(21.5, 5.0), (21.5, -40.0), (17.0, 5.0)] {
        let hole = drilled([x, 0., from], [0., 0., 1.], [1., 0., 0.], 2.0);
        let got = added(json!({}), plus(plus(post.clone(), hole), wall.clone()));
        assert!((got - want).abs() < 0.03, "from {from}: {got} != {want}");
    }
}

#[test]
fn a_gusset_over_a_rounded_corner_ends_on_the_round() {
    for p in [upright(), turned()] {
        let corner = p["origin"].clone();
        for r in [3.0, 8.0] {
            let edge = json!({"kind": "edge", "by": "nearest", "point": corner, "body": "body1"});
            let f = plus(
                plus(bracket(&p), vec![json!({"id": "fl", "type": "fillet", "radius": r, "edges": [edge]})]),
                vec![sketch("s2", &p, vec![line("g", [0., 30.], [24., 0.])]), rib(json!({}))],
            );
            near(added(json!({}), f), 1440.0 - (1.0 - std::f64::consts::FRAC_PI_4) * r * r * 4.0);
        }
    }
}

#[test]
fn a_bent_line_fills_the_room_under_both_of_its_parts() {
    let p = turned();
    let bent = vec![line("g", [0., 30.], [10., 10.]), line("h", [10., 10.], [24., 0.])];
    let f = plus(bracket(&p), vec![sketch("s2", &p, bent), rib(json!({}))]);
    // 10 by 20 on average up to x = 10, then the triangle 14 by 10.
    near(added(json!({}), f), (200.0 + 70.0) * 4.0);
}

#[test]
fn a_web_goes_round_a_boss_on_the_floor() {
    let p = plane([5., 60., 31.], [0., 0., 1.], [0.6, 0.8, 0.]);
    // The wall is x -35..35, y 1..5, the boss 10 high at (-20, 3), wider and narrower than the wall.
    let ring = |r: f64| {
        if r > 2.0 {
            2.0 * (2.0 * (r * r - 4.0).sqrt() + r * r * (2.0 / r).asin())
        } else {
            std::f64::consts::PI * r * r
        }
    };
    for r in [5.0, 1.0] {
        let f = plus(
            open_box(&p),
            vec![
                sketch("s3", &p, vec![json!({"id": "c", "type": "circle", "x": -20, "y": 3, "radius": r})]),
                json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": 10, "startType": "offset", "startOffset": -26, "operation": "join"}),
                sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
                web(json!({})),
            ],
        );
        near(added(json!({}), f), 7280.0 - ring(r) * 10.0);
    }
}

/// A plate, post or cut of `ents` drawn at height `z`, `d` up.
fn raised(id: &str, z: f64, ents: Vec<Value>, d: f64, operation: &str) -> Vec<Value> {
    let at = plane([0., 0., z], [0., 0., 1.], [1., 0., 0.]);
    let drawn = format!("k{id}");
    vec![
        sketch(&drawn, &at, ents),
        json!({"id": id, "type": "extrude", "sketch": drawn, "distance": d, "operation": operation}),
    ]
}

fn ring(x: f64, y: f64, r: f64) -> Vec<Value> {
    vec![json!({"id": "c", "type": "circle", "x": x, "y": y, "radius": r})]
}

/// A round cup, 30 outside, 25 inside, floor at 5 and rim at 25.
fn cup() -> Vec<Value> {
    plus(raised("x1", 0., ring(0., 0., 30.), 25., "new"), raised("x2", 5., ring(0., 0., 25.), 40., "cut"))
}

fn web_at(z: f64, lines: Vec<Value>) -> Vec<Value> {
    vec![sketch("s2", &plane([0., 0., z], [0., 0., 1.], [1., 0., 0.]), lines), web(json!({}))]
}

#[test]
fn a_gusset_between_a_boss_and_the_wall_of_a_cup_builds() {
    let hub = plus(cup(), raised("x4", 5., ring(0., 0., 6.), 20., "join"));
    let up = plane([0., 0., 0.], [0., -1., 0.], [1., 0., 0.]);
    let f = plus(hub, vec![sketch("s2", &up, vec![line("h", [5., 22.], [26., 8.])]), rib(json!({}))]);
    // Under the line from the boss to the wall, down to the floor.
    let to = |x: f64| 17.0 * x - (x - 5.0).powi(2) / 3.0;
    let slice = |w: f64| to((625.0 - w * w).sqrt()) - to((36.0 - w * w).sqrt());
    let want = (0..4000).map(|k| slice(-2.0 + (k as f64 + 0.5) / 1000.0)).sum::<f64>() / 1000.0;
    near(added(json!({}), f), want);
}

/// The outlines of a hole about `x`, `y`, half `w` wide: square, slot, cross and two arcs.
fn outlines(x: f64, y: f64, w: f64) -> [Vec<Value>; 4] {
    let arc = |id: &str, a: [f64; 2], m: [f64; 2], b: [f64; 2]| {
        json!({"id": id, "type": "arc", "x1": a[0] + x, "y1": a[1] + y, "mx": m[0] + x, "my": m[1] + y,
            "x2": b[0] + x, "y2": b[1] + y})
    };
    let at = |id: &str, a: [f64; 2], b: [f64; 2]| line(id, [a[0] + x, a[1] + y], [b[0] + x, b[1] + y]);
    let n = w / 2.0;
    let corners =
        [[n, w], [n, n], [w, n], [w, -n], [n, -n], [n, -w], [-n, -w], [-n, -n], [-w, -n], [-w, n], [-n, n], [-n, w]];
    [
        vec![rect("q", x, y, 2.0 * w, 2.0 * w)],
        vec![
            at("a", [-w, -w], [w, -w]),
            arc("b", [w, -w], [2.0 * w, 0.], [w, w]),
            at("c", [w, w], [-w, w]),
            arc("d", [-w, w], [-2.0 * w, 0.], [-w, -w]),
        ],
        (0..12).map(|i| at(&format!("e{i}"), corners[i], corners[(i + 1) % 12])).collect(),
        vec![arc("a", [-w, 0.], [0., w], [w, 0.]), arc("b", [w, 0.], [0., -w], [-w, 0.])],
    ]
}

#[test]
fn a_web_from_the_middle_of_a_round_cup_to_its_wall_builds() {
    let radial = |x: f64| vec![line("h", [x, 0.5], [27., 0.5])];
    // Down to the floor inside the wall, on top of the rim beyond it.
    let inner = |w: f64| (625.0 - w * w).sqrt();
    let wide = |f: &dyn Fn(f64) -> f64| (0..4000).map(|k| f(-1.5 + (k as f64 + 0.5) / 1000.0)).sum::<f64>() / 1000.0;
    let want = |x: f64| wide(&|w| (inner(w) - x) * 35.0 + (27.0 - inner(w)) * 15.0);
    near(want(0.0), 3617.463);
    for x in [0.0, 10.0] {
        near(added(json!({}), plus(cup(), web_at(40., radial(x)))), want(x));
    }
    let hub = plus(cup(), raised("x4", 5., ring(0., 0., 6.), 15., "join"));
    let on_hub = |w: f64| (36.0 - w * w).sqrt() - 3.0;
    near(added(json!({}), plus(hub.clone(), web_at(40., radial(3.0)))), want(3.0) - wide(&on_hub) * 15.0);
    let spokes = [0.0f64, 120.0, 240.0].map(|a| {
        let (s, c) = a.to_radians().sin_cos();
        line(&format!("l{a}"), [3.0 * c, 3.0 * s], [27.0 * c, 27.0 * s])
    });
    let one = added(json!({}), plus(hub.clone(), web_at(40., vec![spokes[0].clone()])));
    near(added(json!({}), plus(hub, web_at(40., spokes.to_vec()))), 3.0 * one);
}

#[test]
fn a_web_across_two_pockets_with_a_rib_between_them_fills_both() {
    let two = [ring(-13., 0., 11.), ring(13., 0., 11.)].map(|mut r| r.remove(0));
    let mut two = two.to_vec();
    two[1]["id"] = json!("d");
    let part = plus(raised("x1", 0., vec![rect("r", 0., 0., 60., 40.)], 25., "new"), raised("x2", 5., two, 40., "cut"));
    let half = 11f64.powi(2);
    let chord = |w: f64| (half - w * w).sqrt();
    let got = added(json!({}), plus(part, web_at(40., vec![line("h", [-13., 0.], [13., 0.])])));
    let mean = (0..4000).map(|k| chord(-2.0 + (k as f64 + 0.5) / 1000.0)).sum::<f64>() / 1000.0;
    near(got, 26.0 * 4.0 * 15.0 + 2.0 * mean * 20.0);
}

/// What a wall 4 thick along the whole open box adds over a floor edge rounded by 10.
const OVER_ROUND: f64 = (70.0 * 26.0 - (1.0 - std::f64::consts::FRAC_PI_4) * 100.0) * 4.0;

#[test]
fn a_web_over_a_hole_of_any_outline_across_two_faces_keeps_it_open() {
    let cone = json!({"id": "p", "type": "cone", "bottomRadius": 30, "topRadius": 8, "height": 30});
    let on_cone = |x: f64, y: f64| (15.0 - (x.hypot(y) - 8.0) * 30.0 / 22.0).min(15.0);
    let want = under([-6., 20.], [-1.5, 2.5], on_cone);
    let p = turned();
    for w in [1.0, 3.0] {
        for (from, d) in [(-8.0, -29), (-40.0, -40)] {
            for ents in outlines(8.0, 0.0, w) {
                let part = plus(vec![cone.clone()], raised("x3", from, ents, 80., "cut"));
                let got = added(json!({}), plus(part, web_at(40., vec![line("h", [-6., 0.5], [20., 0.5])])));
                assert!((got - want).abs() < 0.02, "{w} from {from}: {got} != {want}");
            }
            for ents in outlines(25.0, 3.0, w) {
                let f = plus(
                    round_floor(&p, 10.0, &[[35.0, 0.0]]),
                    vec![
                        sketch("s3", &p, ents),
                        json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": d, "operation": "cut"}),
                        sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
                        web(json!({})),
                    ],
                );
                near(added(json!({}), f), OVER_ROUND);
            }
        }
    }
}

#[test]
fn a_web_over_a_hole_of_any_outline_in_one_face_stops_at_that_face() {
    let p = turned();
    for ents in outlines(-10.0, 3.0, 3.0) {
        let f = plus(
            open_box(&p),
            vec![
                sketch("s3", &p, ents),
                json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -28, "operation": "cut"}),
                sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
                web(json!({})),
            ],
        );
        near(added(json!({}), f), 70.0 * 4.0 * 26.0);
    }
}

#[test]
fn a_web_over_a_rounded_rim_across_two_faces_keeps_it_open() {
    let p = plane([0., 0., 30.], [0., 0., 1.], [1., 0., 0.]);
    let part = plus(
        round_floor(&p, 10.0, &[[35.0, 0.0]]),
        vec![
            sketch("s3", &p, vec![json!({"id": "c", "type": "circle", "x": 25, "y": 3, "radius": 3})]),
            json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -29, "operation": "cut"}),
            json!({"id": "f3", "type": "fillet", "radius": 0.8,
                "edges": [{"kind": "edge", "by": "nearest", "point": [22, 3, 4], "body": "body1"}]}),
        ],
    );
    let wall = vec![sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]), web(json!({}))];
    ok(&build(json!({}), part.clone()));
    near(added(json!({}), plus(part, wall)), OVER_ROUND);
}

#[test]
fn a_web_along_a_stepped_floor_follows_every_step() {
    // The low end is only 14 of the 70 the line runs over, walled in on three sides by the box.
    let p = turned();
    let f = plus(
        open_box(&p),
        vec![
            sketch("s3", &p, vec![rect("c", 7., 0., 56., 50.)]),
            json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -10, "startType": "offset", "startOffset": -20, "operation": "join"}),
            sketch("s2", &p, vec![line("h", [-34., 3.], [34., 3.])]),
            web(json!({})),
        ],
    );
    near(added(json!({}), f), (56.0 * 20.0 + 14.0 * 26.0) * 4.0);
}

/// Lines along x that start and end before, in and past the opening `x`, out past the part, which spans `part`.
fn runs(x: [f64; 2], part: [f64; 2]) -> Vec<[f64; 2]> {
    let mid = (x[0] + x[1]) / 2.0;
    let from = [part[0] - 7.0, (part[0] + x[0]) / 2.0, x[0] - 1.5, mid - 0.7];
    let to = [part[1] + 7.0, (part[1] + x[1]) / 2.0, x[1] + 1.5, mid + 0.7];
    // All but the one inside the opening and three that repeat what the rest have.
    let pairs = (0..15).filter(|k| ![1, 4, 11].contains(k));
    pairs.map(|k| [from[k / 4], to[k % 4]]).collect()
}

type Span = fn(f64) -> [f64; 2];

/// The span over a round part of radius `r`.
fn round_span(r: f64, y: f64) -> [f64; 2] {
    let end = (r * r - (y.abs() + 2.0).powi(2)).sqrt();
    [-end, end]
}

struct Case {
    name: String,
    part: Vec<Value>,
    height: fn(f64, f64) -> f64,
    opening: [f64; 2],
    /// From where to where the whole width of a wall about `y` has the part under it.
    span: Span,
    /// A point in a hole that stays empty.
    empty: Option<[f64; 3]>,
}

fn notes(r: &Rebuild) -> Vec<&str> {
    r.diagnostics.iter().filter_map(|d| d["code"].as_str()).collect()
}

/// Every line over the opening, at the offsets `ys` in turn, gives the exact wall, with no word of a filled hole.
#[track_caller]
fn check(c: &Case, ys: &[f64], lines: &[[f64; 2]]) {
    let before = build(json!({}), c.part.clone());
    ok(&before);
    let had = vol(&before, 0);
    let mut bad = Vec::new();
    for (x, y) in lines.iter().zip(ys.iter().copied().cycle()) {
        let r = build(json!({}), plus(c.part.clone(), web_at(40., vec![line("h", [x[0], y], [x[1], y])])));
        if let Some(e) = r.errors.first() {
            bad.push(format!("{x:?} at {y}: {}", e.message));
            continue;
        }
        let got = vol(&r, 0) - had;
        let want = under([x[0].max((c.span)(y)[0]), x[1].min((c.span)(y)[1])], [y - 2.0, y + 2.0], c.height);
        let filled = c.empty.is_some_and(|p| kernel::point_inside(&r.bodies[0].shape, p, 1e-6));
        if (got - want).abs() > 1e-3 * want || notes(&r).contains(&"wallFillsHole") || filled || r.bodies.len() != 1 {
            bad.push(format!("{x:?} at {y}: {got} != {want}, {:?}, filled {filled}", notes(&r)));
        }
    }
    assert!(bad.is_empty(), "{}:\n{}", c.name, bad.join("\n"));
}

#[track_caller]
fn check_grid(c: &Case, ys: &[f64]) {
    let lines = runs(c.opening, (c.span)(0.0));
    assert!(lines.len() >= 12, "{}: {lines:?}", c.name);
    check(c, ys, &lines);
}

fn cone() -> Vec<Value> {
    vec![json!({"id": "p", "type": "cone", "bottomRadius": 30, "topRadius": 8, "height": 30})]
}

type Height = fn(f64, f64) -> f64;

const ON_CONE: Height = |x, y| (15.0 - (x.hypot(y) - 8.0) * 30.0 / 22.0).min(15.0);

fn shapes(x: f64) -> [(&'static str, Vec<Value>); 5] {
    let [square, slot, cross, arcs] = outlines(x, 0., 3.0);
    [("circle", ring(x, 0., 3.0)), ("square", square), ("slot", slot), ("cross", cross), ("arcs", arcs)]
}

/// A round and a square hole about `at`, 0 in `part`, the one down to `floor` and the other right through.
#[track_caller]
fn check_holes(name: &str, part: &[Value], height: Height, at: f64, floor: [f64; 2], span: Span) {
    for ((shape, ents), from) in shapes(at).into_iter().zip(floor) {
        let c = Case {
            name: format!("{name} {shape} from {from}"),
            part: plus(part.to_vec(), raised("x3", from, ents, 80., "cut")),
            height,
            opening: [at - 3.0, at + 3.0],
            span,
            empty: Some([at, 0.3, floor[0].max(floor[1]) + 1.0]),
        };
        check_grid(&c, &[0.4, -1.3, 2.2]);
    }
}

#[test]
fn a_hole_in_a_cone_is_kept_open_whatever_the_length_of_the_line_over_it() {
    check_holes("cone", &cone(), ON_CONE, 8.0, [-8.0, -40.0], |y| round_span(30.0, y));
}

#[test]
fn a_hole_in_a_ball_is_kept_open_whatever_the_length_of_the_line_over_it() {
    let ball = [json!({"id": "p", "type": "sphere", "radius": 20})];
    check_holes("ball", &ball, |x, y| (400.0 - x * x - y * y).sqrt(), 4.0, [-40.0, 2.0], |y| round_span(20.0, y));
}

#[test]
fn a_hole_in_a_plate_is_kept_open_whatever_the_length_of_the_line_over_it() {
    let plate = raised("x1", 0., vec![rect("r", 0., 0., 60., 60.)], 25., "new");
    check_holes("plate", &plate, |_, _| 25.0, 16.0, [5.0, -40.0], |_| [-30., 30.]);
}

#[test]
fn a_hole_across_two_faces_is_kept_open_whatever_the_length_of_the_line_over_it() {
    let pts = [[-30., 0.], [30., 0.], [30., 10.], [4., 25.], [-30., 15.]];
    let ents = (0..5).map(|i| line(&format!("e{i}"), pts[i], pts[(i + 1) % 5])).collect();
    let ridge = [
        sketch("s1", &plane([0., 30., 0.], [0., -1., 0.], [1., 0., 0.]), ents),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 60, "operation": "new"}),
    ];
    let height: Height = |x, _| if x > 4.0 { 25.0 - (x - 4.0) * 15.0 / 26.0 } else { 25.0 + (x - 4.0) * 10.0 / 34.0 };
    check_holes("ridge", &ridge, height, 4.0, [-40.0, 5.0], |_| [-30., 30.]);
}

/// A plate 5 high with an end wall and a screw boss up to 25, the hole in the boss `r` wide from `floor` up.
fn screw_boss(r: f64, floor: f64) -> Vec<Value> {
    let part = plus(
        raised("x1", 0., vec![rect("r", 0., 0., 80., 40.)], 5., "new"),
        raised("x2", 5., vec![rect("w", -37., 0., 6., 40.)], 20., "join"),
    );
    plus(
        plus(part, raised("x3", 5., ring(15., 0., 6.), 20., "join")),
        raised("x4", floor, ring(15., 0., r), 80., "cut"),
    )
}

const ON_BOSS: Height = |x, y| if x < -34.0 || (x - 15.0).hypot(y) < 6.0 { 25.0 } else { 5.0 };

/// What a wall 4 thick about `y`, drawn at `z` over `x`, adds above `height`.
fn level(z: f64, x: [f64; 2], y: f64, height: Height) -> f64 {
    under(x, [y - 2.0, y + 2.0], |x, y| height(x, y).min(z)) - (x[1] - x[0]) * 4.0 * (40.0 - z)
}

#[test]
fn a_hole_level_with_the_sketch_is_kept_open_whatever_the_length_of_the_line() {
    let ends = [11., 15., 18., 20., 22., 24., 28., 30., 34., 38., 40., 47.];
    let mut bad = Vec::new();
    // All ends for the first hole, a third of them for each of the others.
    let holes = [(2.0, 10.0, 25.0), (3.0, 10.0, 25.0), (2.0, -10.0, 25.0), (2.0, 10.0, 24.0)];
    for (i, (r, floor, z)) in holes.into_iter().enumerate() {
        let part = screw_boss(r, floor);
        let had = vol(&build(json!({}), part.clone()), 0);
        for (k, end) in ends.into_iter().enumerate().filter(|(k, _)| i == 0 || k % 3 == i - 1) {
            let y = [0.3, -0.9, 1.7][(k / 3 + k) % 3];
            let r1 = build(json!({}), plus(part.clone(), web_at(z, vec![line("h", [-36., y], [end, y])])));
            let errors: Vec<_> = r1.errors.iter().map(|e| &e.message).collect();
            let got = vol(&r1, 0) - had;
            let want = level(z, [-36.0, end.min(40.0)], y, ON_BOSS);
            let filled = kernel::point_inside(&r1.bodies[0].shape, [15.0, 0.3, 20.0], 1e-6);
            if !errors.is_empty() || (got - want).abs() > 1e-3 * want || !notes(&r1).is_empty() || filled {
                bad.push(format!(
                    "r{r} from {floor} at {z} to {end}, {y}: {got} != {want}, {:?} {errors:?}",
                    notes(&r1)
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_line_with_only_a_hole_to_fill_fills_it_with_a_note() {
    let open = |half: f64| {
        let n = 4000;
        (0..n).map(|k| 2.0 * (4.0 - (half * (2.0 * (k as f64 + 0.5) / n as f64 - 1.0)).powi(2)).sqrt()).sum::<f64>()
            / n as f64
            * 2.0
            * half
    };
    for z in [25.0, 24.0] {
        for x in [[14.2, 16.1], [12., 18.], [10., 20.5], [15.4, 19.]] {
            let f = plus(screw_boss(2.0, 10.0), web_at(z, vec![line("h", [x[0], 0.], [x[1], 0.])]));
            assert_eq!(notes(&build(json!({}), f.clone())), ["wallFillsHole"], "{z} {x:?}");
            near(added(json!({}), f), open(2.0) * (z - 10.0));
        }
    }
    // One line over the hole and one in it, with a bolt hole in the plate the first one passes too.
    let part = plus(screw_boss(2.0, 10.0), raised("x5", -5., ring(-10., 0., 1.5), 20., "cut"));
    let lines = vec![line("h", [-36., 0.], [10., 0.]), line("i", [15., -1.], [15., 1.])];
    let f = plus(part, web_at(25., lines));
    let r = build(json!({}), f.clone());
    assert_eq!(notes(&r), ["wallFillsHole"]);
    assert!(!kernel::point_inside(&r.bodies[0].shape, [-10., 0.3, 3.0], 1e-6));
    let (got, want) = (added(json!({}), f), level(25.0, [-36., 10.], 0.0, ON_BOSS) + open(2.0) * 15.0);
    assert!((got - want).abs() < 1e-3 * want, "{got} != {want}");
}

/// A plate 25 high, off the middle, with holes through or down to 5 of radius 3 at -20, a bore of 5 at 20.
fn holed_plate(through: bool) -> Vec<Value> {
    let from = if through { -5.0 } else { 5.0 };
    plus(
        raised("x1", 0., vec![rect("r", 6., -4., 100., 50.)], 25., "new"),
        plus(raised("x2", from, ring(-20., 3., 3.), 80., "cut"), raised("x3", from, ring(20., 3., 5.), 80., "cut")),
    )
}

#[test]
fn a_web_line_wholly_over_a_hole_goes_down_to_its_floor_with_a_note() {
    let stub = || line("i", [-21., 3.2], [-19., 3.2]);
    let post = 2.0 * 4.0 * 35.0;
    let web_of = |lines: Vec<Value>| plus(holed_plate(false), web_at(40., lines));
    for (lines, want) in [
        (vec![stub()], post),
        // Beside a line over the solid, one over the other hole, which stays open, and one across the stub.
        (vec![stub(), line("h", [-10., -9.], [30., -9.])], post + 40.0 * 4.0 * 15.0),
        (vec![line("h", [5., 3.], [35., 3.]), stub()], post + 30.0 * 4.0 * 15.0),
    ] {
        let f = web_of(lines);
        let r = build(json!({}), f.clone());
        ok(&r);
        assert_eq!(notes(&r), ["wallFillsHole"]);
        assert!(!kernel::point_inside(&r.bodies[0].shape, [20., 3., 15.], 1e-6));
        near(added(json!({}), f), want);
    }
    // A wall across the stub holds it up, so nothing is filled.
    let f = web_of(vec![stub(), line("v", [-20., -10.], [-20., 15.])]);
    assert!(notes(&build(json!({}), f.clone())).is_empty());
    near(added(json!({}), f), 25.0 * 4.0 * 15.0);
}

#[test]
fn a_web_line_with_no_floor_under_it_never_takes_a_good_one_with_it() {
    let stub = || line("i", [-21., 3.2], [-19., 3.2]);
    let good = || line("h", [5., 3.], [35., 3.]);
    let part = holed_plate(true);
    refused(plus(part.clone(), web_at(40., vec![stub()])), "never meets the part");
    for (z, lines) in [(40.0, vec![stub(), good()]), (40.0, vec![good(), stub()])] {
        let f = plus(part.clone(), web_at(z, lines));
        let r = build(json!({}), f.clone());
        ok(&r);
        assert_eq!(notes(&r), ["wallLeavesLineOut"]);
        assert!(r.diagnostics.iter().any(|d| d["reason"].as_str().is_some_and(|s| s.ends_with("wall: i."))));
        assert!(!kernel::point_inside(&r.bodies[0].shape, [20., 3., 15.], 1e-6));
        near(added(json!({}), f), 30.0 * 4.0 * 15.0);
    }
    // Two walls over one hole through, only one of them reaching its rim.
    let lines = vec![line("h", [5., 7.], [35., 7.]), line("i", [19.5, 1.], [20.5, 1.])];
    let thin = |lines| {
        let mut f = plus(part.clone(), web_at(40., lines));
        f.last_mut().unwrap()["thickness"] = json!(2);
        f
    };
    let f = thin(lines);
    assert_eq!(notes(&build(json!({}), f.clone())), ["wallLeavesLineOut"]);
    near(added(json!({}), f), 30.0 * 2.0 * 15.0);
}

#[test]
fn a_left_out_web_line_says_why_it_is_left_out() {
    // A step 10 above the plate, a post higher than the sketch and a hole through.
    let part = plus(
        raised("x1", 0., vec![rect("r", 6., -4., 100., 50.)], 25., "new"),
        plus(
            raised("x2", -5., ring(20., -18., 5.), 80., "cut"),
            plus(
                raised("x3", 0., vec![rect("s", 40., -4., 10., 50.)], 35., "join"),
                raised("x4", 0., vec![rect("p", -30., 10., 10., 8.)], 60., "join"),
            ),
        ),
    );
    let lines = vec![
        line("hi", [36., -4.], [44., -4.]),
        line("lo", [-12., -4.], [10., -4.]),
        line("in", [-32., 10.], [-28., 10.]),
        line("off", [19., -18.], [21., -18.]),
    ];
    let cut = |depth: f64| {
        let mut f = plus(part.clone(), web_at(40., lines.clone()));
        f.last_mut().unwrap()["depth"] = json!(depth);
        f
    };
    let said = |r: &Rebuild| -> Vec<(String, String)> {
        let text = |d: &Value, k: &str| d[k].as_str().unwrap_or_default().to_owned();
        r.diagnostics
            .iter()
            .map(|d| (text(d, "code"), text(d, "reason").rsplit(": ").next().unwrap().to_owned()))
            .collect()
    };
    let two = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let (off, inside) = (two("wallLeavesLineOut", "off."), two("wallLineInside", "in."));
    // 8 deep reaches 32, under the step's top and short of the plate's.
    let r = build(json!({}), cut(8.));
    ok(&r);
    assert_eq!(said(&r), [off.clone(), inside.clone(), two("wallStopsShort", "lo.")]);
    near(added(json!({}), cut(8.)), 8.0 * 4.0 * 5.0);
    let r = build(json!({}), cut(20.));
    ok(&r);
    assert_eq!(said(&r), [off, inside]);
    near(added(json!({}), cut(20.)), 8.0 * 4.0 * 5.0 + 22.0 * 4.0 * 15.0);
}

#[test]
fn a_slot_or_ring_groove_wider_across_the_wall_than_a_hole_is_filled_with_a_note() {
    let plate = || raised("x1", 0., vec![rect("r", 6., -4., 100., 50.)], 25., "new");
    let circle = |id: &str, r: f64| json!({"id": id, "type": "circle", "x": 10, "y": -3, "radius": r});
    let slot = |wide: f64| plus(plate(), raised("x2", 5., vec![rect("q", 10., -3., wide, 20.)], 40., "cut"));
    // The groove is the ring between the circles.
    let groove = |r: [f64; 2]| {
        plus(
            plus(plate(), raised("x2", 5., ring(10., -3., r[1]), 40., "cut")),
            raised("x3", 5., vec![circle("c", r[0])], 20., "join"),
        )
    };
    let wall = |z: f64| web_at(z, vec![line("h", [-30., -2.6], [42., -2.6])]);
    let ringed = |r: [f64; 2]| -> Height {
        match r {
            [13.0, 15.0] => |x, y| if (13.0..15.0).contains(&(x - 10.0).hypot(y + 3.0)) { 5.0 } else { 25.0 },
            _ => |x, y| if (1.0..14.5).contains(&(x - 10.0).hypot(y + 3.0)) { 5.0 } else { 25.0 },
        }
    };
    let over = |z: f64| if z > 25.0 { 72.0 * 4.0 * 15.0 } else { 0.0 };
    // A thickness of 4 calls up to 12 a hole.
    for z in [40.0, 25.0] {
        for (wide, noted) in [(3.0, true), (11.5, true), (12.6, false)] {
            let f = plus(slot(wide), wall(z));
            assert_eq!(notes(&build(json!({}), f.clone())).contains(&"wallFillsHole"), noted, "slot {wide} at {z}");
            near(added(json!({}), f), over(z) + wide * 4.0 * 20.0);
        }
        for (r, noted) in [([13.0, 15.0], true), ([1.0, 14.5], false)] {
            let f = plus(groove(r), wall(z));
            assert_eq!(notes(&build(json!({}), f.clone())).contains(&"wallFillsHole"), noted, "groove {r:?} at {z}");
            let want = over(z) + under([-30., 42.], [-4.6, -0.6], ringed(r)) - 72.0 * 4.0 * 15.0;
            let got = added(json!({}), f);
            assert!((got - want).abs() < 2e-3 * want, "groove {r:?} at {z}: {got} != {want}");
        }
        // Along the slot it is a hole and stays open, beside it nothing is filled.
        for at in [10.2, 30.0] {
            let f = plus(slot(3.0), web_at(40., vec![line("h", [at, -20.], [at, 15.])]));
            assert!(notes(&build(json!({}), f.clone())).is_empty());
            near(added(json!({}), f), 35.0 * 4.0 * 15.0);
        }
    }
}

#[test]
fn a_slot_with_tilted_walls_is_filled_with_a_note_as_a_square_one_is() {
    let wall = |z: f64| web_at(z, vec![line("h", [-30., -2.6], [42., -2.6])]);
    // Walls tipped out of plumb by `deg`, its flat floor tipped with them through the point at height 8.
    let slot = |deg: f64, wide: f64| {
        let (s, c) = deg.to_radians().sin_cos();
        let at = plane([10., -3., 8.], [s, 0., c], [c, 0., -s]);
        plus(
            raised("x1", 0., vec![rect("r", 6., -4., 100., 50.)], 25., "new"),
            vec![
                sketch("s9", &at, vec![rect("q", 0., 0., wide, 20.)]),
                json!({"id": "x9", "type": "extrude", "sketch": "s9", "distance": 40, "operation": "cut"}),
            ],
        )
    };
    for (deg, wide, noted) in [
        (5.0, 3.0, true),
        (5.0, 8.0, true),
        (20.0, 3.0, true),
        (20.0, 8.0, true),
        (35.0, 3.0, true),
        (35.0, 8.0, true),
        (5.0, 12.6, false),
    ] {
        for z in [40.0, 25.0] {
            let f = plus(slot(deg, wide), wall(z));
            let said = notes(&build(json!({}), f.clone())).contains(&"wallFillsHole");
            assert_eq!(said, noted, "tilt {deg} slot {wide} at {z}");
            let over = if z > 25.0 { 72.0 * 4.0 * 15.0 } else { 0.0 };
            near(added(json!({}), f), over + wide * 17.0 / deg.to_radians().cos() * 4.0);
        }
    }
}

#[test]
fn a_web_in_a_narrow_box_leaves_the_bolt_hole_in_its_floor_open() {
    let part = plus(
        raised("x1", 0., vec![rect("r", 3., 7., 60., 18.)], 25., "new"),
        plus(
            raised("x2", 5., vec![rect("q", 3., 7., 50., 10.)], 40., "cut"),
            raised("x3", -5., ring(11., 7., 1.5), 20., "cut"),
        ),
    );
    for (z, x) in [(25.0, [-23., 29.]), (15.0, [-24.5, 31.]), (15.0, [2., 9.]), (20.0, [-40., 50.])] {
        let f = plus(part.clone(), web_at(z, vec![line("h", [x[0], 7.4], [x[1], 7.4])]));
        let r = build(json!({}), f.clone());
        assert_eq!(notes(&r), ["wallFillsHole"], "{z} {x:?}");
        assert!(!kernel::point_inside(&r.bodies[0].shape, [11., 7., 3.0], 1e-6), "{z} {x:?}");
        near(added(json!({}), f), 50.0 * 4.0 * (z - 5.0));
    }
}

#[test]
fn a_short_cavity_under_a_long_line_level_with_it_is_filled() {
    // Nine samples along the longest line are 30 apart, two of them on either side of the cavity.
    let part = plus(
        raised("x1", 0., vec![rect("r", 0., 0., 280., 60.)], 25., "new"),
        raised("x2", 5., vec![rect("q", 15., 0., 13., 40.)], 40., "cut"),
    );
    for x in [[-135., 135.], [-60., 100.], [2., 30.]] {
        let f = plus(part.clone(), web_at(25., vec![line("h", [x[0], 0.3], [x[1], 0.3])]));
        assert!(notes(&build(json!({}), f.clone())).is_empty());
        near(added(json!({}), f), 13.0 * 4.0 * 20.0);
    }
}

#[test]
fn a_hole_in_a_cone_is_kept_open_under_a_short_line() {
    let lines = [[2., 14.], [3., 13.], [4., 12.], [-6., 20.], [0., 16.], [2., 20.], [-6., 12.]];
    for (shape, ents) in shapes(8.0) {
        let round_or_square = matches!(shape, "circle" | "square");
        for (from, lines) in [(-8.0, &lines[..]), (-40.0, &lines[..if round_or_square { 4 } else { 0 }])] {
            let part = plus(cone(), raised("x3", from, ents.clone(), 80., "cut"));
            // The slot reaches from 2 to 14, a wall from 4 to 12 has only its floor to stand on.
            let lines: Vec<_> = lines.iter().copied().filter(|l| shape != "slot" || *l != [4., 12.]).collect();
            if shape == "slot" {
                let f = plus(part.clone(), web_at(40., vec![line("h", [4., 0.5], [12., 0.5])]));
                if from == -8.0 {
                    assert_eq!(notes(&build(json!({}), f.clone())), ["wallFillsHole"]);
                    near(added(json!({}), f), 8.0 * 4.0 * 48.0);
                } else {
                    refused(f, "the line never meets the part");
                }
            }
            let case = Case {
                name: format!("cone {shape} from {from}"),
                part,
                height: ON_CONE,
                opening: [5., 11.],
                span: |_| [-29., 29.],
                empty: Some([8.0, 0.3, 8.0]),
            };
            check(&case, &[0.5], &lines);
        }
    }
}

#[test]
fn a_cavity_is_filled_down_to_its_floor_whatever_the_length_of_the_line_over_it() {
    let boxed = |x: f64, y: f64| if x.abs() < 25.0 && y.abs() < 25.0 { 5.0 } else { 25.0 };
    let round = |x: f64, y: f64| if x.hypot(y) < 25.0 { 5.0 } else { 25.0 };
    let square = vec![rect("r", 0., 0., 50., 50.)];
    let block = raised("x1", 0., vec![rect("r", 0., 0., 120., 120.)], 25., "new");
    let flange = raised("x1", 0., ring(0., 0., 60.), 25., "new");
    let case = |name: &str, part, height: Height, span: Span| Case {
        name: name.to_owned(),
        part,
        height,
        opening: [-25., 25.],
        span,
        empty: None,
    };
    for c in [
        case("box", plus(block, raised("x2", 5., square, 40., "cut")), boxed, |_| [-60., 60.]),
        case("flanged cup", plus(flange, raised("x2", 5., ring(0., 0., 25.), 40., "cut")), round, |y| {
            round_span(60.0, y)
        }),
        case("cup", cup(), round, |y| round_span(30.0, y)),
    ] {
        check_grid(&c, &[0.4, -11.0, 17.0]);
    }
}

/// Flanges 25 high about a cavity 25 across from its middle, floor at 5, with the wall drawn over and level with them.
#[test]
fn a_stub_over_the_rim_of_a_cavity_builds_like_a_long_line() {
    let square: Height = |x, y| if x.abs() < 25.0 && y.abs() < 25.0 { 5.0 } else { 25.0 };
    let round: Height = |x, y| if x.hypot(y) < 25.0 { 5.0 } else { 25.0 };
    let boxed = plus(
        raised("x1", 0., vec![rect("r", 0., 0., 120., 120.)], 25., "new"),
        raised("x2", 5., vec![rect("r", 0., 0., 50., 50.)], 40., "cut"),
    );
    let flanged =
        plus(raised("x1", 0., ring(0., 0., 60.), 25., "new"), raised("x2", 5., ring(0., 0., 25.), 40., "cut"));
    let stubs = [[22., 29.], [23., 27.], [20., 29.]];
    let all = [[0., 55.], [0., 45.], [10., 55.], [22., 29.], [20., 29.], [-55., 55.]];
    for (name, part, height, lines) in
        [("box", boxed, square, &all[..]), ("flanged cup", flanged, round, &all[..]), ("cup", cup(), round, &stubs[..])]
    {
        for x in lines {
            for z in [25.0, 40.0] {
                // Level with the rim the line is lengthened to the other wall and all of the cavity is filled.
                let over = if z > 25.0 { *x } else { [-29.0, 29.0] };
                let want = under(over, [-1.5, 2.5], height) - (over[1] - over[0]) * 4.0 * (40.0 - z);
                let f = plus(part.clone(), web_at(z, vec![line("h", [x[0], 0.5], [x[1], 0.5])]));
                assert!(notes(&build(json!({}), f.clone())).is_empty());
                let got = added(json!({}), f);
                assert!((got - want).abs() < 1e-3 * want, "{name} at {z}, {x:?}: {got} != {want}");
            }
        }
    }
}

#[test]
fn a_web_over_sixty_bosses_stops_at_each_top() {
    let bosses = (0..60).map(|k| {
        let (x, y) = (-45 + k / 6 * 10, -25 + k % 6 * 10);
        json!({"id": format!("c{k}"), "type": "circle", "x": x, "y": y, "radius": 2})
    });
    let part = plus(
        raised("x1", 0., vec![rect("r", 0., 0., 110., 70.)], 5., "new"),
        raised("x2", 5., bosses.collect(), 6., "join"),
    );
    let walls =
        [("o", 0., 33.5, 110., 3.), ("i", 0., -33.5, 110., 3.), ("p", 53.5, 0., 3., 64.), ("q", -53.5, 0., 3., 64.)];
    let walled =
        plus(part.clone(), raised("x3", 5., walls.map(|(id, x, y, w, h)| rect(id, x, y, w, h)).to_vec(), 10., "join"));
    let height = |x: f64, y: f64| {
        let near = |v: f64| v - ((v - 5.0) / 10.0).round() * 10.0 - 5.0;
        if near(x).hypot(near(y)) < 2.0 {
            11.0
        } else {
            5.0
        }
    };
    let want = under([-48., 48.], [3.5, 7.5], height);
    for f in [part, walled] {
        let got = added(json!({}), plus(f, web_at(40., vec![line("h", [-48., 5.5], [48., 5.5])])));
        assert!((got - want).abs() < 1e-3 * want, "{got} != {want}");
    }
}

#[test]
fn a_rib_keeps_a_hole_open_and_fills_a_cavity_whatever_the_length_of_its_line() {
    let up = upright();
    // Across the rib the opening is 10 wide, a hole for one 4 thick and a cavity for one 2 thick.
    let part = plus(
        bracket(&up),
        vec![
            sketch("s3", &plane([0., 0., 7.0], [0., 0., 1.], [1., 0., 0.]), vec![rect("q", 50., -15., 8., 10.)]),
            json!({"id": "x3", "type": "extrude", "sketch": "s3", "distance": -3, "operation": "cut"}),
        ],
    );
    let ways = |thickness: f64, more: f64| {
        for (height, foot) in [(30.0f64, 24.0f64), (40.0, 48.0), (10.0, 15.0), (30.0, 10.0)] {
            // The opening is 6 to 14 out. A line that ends in it runs on down to its floor.
            let end = (foot + more * foot / height).min(14.0);
            let filled = (end.min(foot) - 6.0) * more + (end - foot).max(0.0) * more / 2.0;
            let filled = if more > 0.0 { filled } else { 0.0 };
            let f = plus(
                part.clone(),
                vec![
                    sketch("s2", &up, vec![line("g", [0., height], [foot, 0.])]),
                    rib(json!({"thickness": thickness})),
                ],
            );
            let r = build(json!({}), f.clone());
            assert!(notes(&r).is_empty(), "{thickness} {height} {foot}: {:?}", notes(&r));
            near(added(json!({}), f), (height * foot / 2.0 + filled) * thickness);
        }
    };
    ways(4.0, 0.0);
    ways(2.0, 3.0);
}

#[test]
fn a_hole_no_wall_can_be_kept_out_of_is_filled_with_a_note() {
    let up = plane([3., 30., -10.], [0., -1., 0.], [1., 0., 0.]);
    let curve = json!({"id": "g", "type": "spline",
        "points": [{"x": -30, "y": 0}, {"x": -12, "y": 14}, {"x": 9, "y": 8}, {"x": 30, "y": 16}]});
    let hill = vec![
        sketch(
            "s1",
            &up,
            vec![
                curve,
                line("a", [30., 16.], [30., -20.]),
                line("b", [30., -20.], [-30., -20.]),
                line("c", [-30., -20.], [-30., 0.]),
            ],
        ),
        json!({"id": "x1", "type": "extrude", "sketch": "s1", "distance": 60, "operation": "new"}),
    ];
    // Half of the hole runs down through a post on the hill, so its mouth is on two levels.
    let part = plus(hill, raised("x4", -20., vec![rect("p", 8., 0., 12., 20.)], 40., "join"));
    let top = plane([0., 0., 40.], [0., 0., 1.], [1., 0., 0.]);
    for x in [[-12., 20.], [-6., 6.], [-20., 32.]] {
        let wall = vec![sketch("s2", &top, vec![line("h", [x[0], 0.5], [x[1], 0.5])]), web(json!({}))];
        let whole = added(json!({}), plus(part.clone(), wall.clone()));
        for from in [-15.0, -45.0] {
            let hole = drilled([2., 0., from], [0., 0., 1.], [1., 0., 0.], 2.0);
            let f = plus(plus(part.clone(), hole), wall.clone());
            assert_eq!(notes(&build(json!({}), f.clone())), ["wallFillsHole"], "from {from} {x:?}");
            let filled = added(json!({}), f) - whole;
            assert!(filled > 100.0 && filled < 4.0 * std::f64::consts::PI * 65.0, "from {from} {x:?}: {filled}");
        }
    }
}
