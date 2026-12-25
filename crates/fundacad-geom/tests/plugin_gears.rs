//! The FundaCAD.Gears component through the plugin host, held to the closed form of an involute outline.
//! Needs `python scripts/build-plugin-wasm.py FundaCAD.Gears` first.
#![cfg(feature = "plugins")]

use std::f64::consts::PI;
use std::path::Path;
use std::time::{Duration, Instant};

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, BoolKind, Kind};
use fundacad_geom::select::edge_fingerprint;
use fundacad_isolated_test::isolated_test;
use opencascade_sys::plugin_ops::po_is_valid;
use serde_json::{json, Value};

#[path = "plugin_gears/bearing.rs"]
mod bearing;
#[allow(dead_code)]
#[path = "../../../plugins/FundaCAD.Gears/shared/bearing.rs"]
mod bearing_maths;
#[path = "support/isolated.rs"]
mod isolated;
#[allow(dead_code)]
#[path = "../../../plugins/FundaCAD.Gears/shared/gear.rs"]
mod maths;
#[path = "plugin_gears/pulley.rs"]
mod pulley;

type Shape = opencascade::primitives::Shape;

fn built() -> bool {
    fundacad_geom::plugins::load();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Gears");
    let Ok(made) = dir.join("geometry.wasm").metadata().and_then(|m| m.modified()) else {
        eprintln!("skipped: build FundaCAD.Gears with scripts/build-plugin-wasm.py");
        return false;
    };
    for from in ["geometry-rs/src", "shared"] {
        for f in std::fs::read_dir(dir.join(from)).expect("the sources") {
            let f = f.expect("a source");
            let edited = f.metadata().and_then(|m| m.modified()).expect("a time");
            assert!(
                edited <= made,
                "{:?} is newer than geometry.wasm, run scripts/build-plugin-wasm.py",
                f.file_name()
            );
        }
    }
    true
}

fn build_doc(doc: Value) -> Rebuild {
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("parses");
    builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled")
}

fn build(features: Vec<Value>) -> Rebuild {
    build_doc(json!({"parameters": {}, "features": features}))
}

/// A gear with the acceptance numbers' own bore and no play, changed by `with`.
fn gear(with: Value) -> Value {
    let mut f = json!({"id": "g1", "type": "gear", "bore": 5, "boreClearance": 0, "width": 10, "backlash": 0});
    for (k, v) in with.as_object().expect("an object") {
        f[k] = v.clone();
    }
    f
}

fn sound(r: &Rebuild, bodies: usize) {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), bodies);
    for b in &r.bodies {
        assert_eq!(kernel::count(&b.shape, Kind::Solid), 1, "{}", b.name);
        assert!(po_is_valid(b.shape.raw()), "{} is not valid", b.name);
    }
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-4 * want.abs(), "{got} is not {want}");
}

/// A straight gear's volume. The kernel's precise integral overstates extruded spline faces by 3e-4, which the
/// area of the flat ends shows, so straight parts take the quick one and lofted ones the precise.
fn straight_volume(s: &Shape) -> f64 {
    kernel::volume(s)
}

fn volume(with: Value) -> f64 {
    let f = gear(with);
    let r = build(vec![f.clone()]);
    sound(&r, 1);
    let s = &r.bodies[0].shape;
    if f["tooth"].is_string() {
        return kernel::volume_precise(s);
    }
    let v = straight_volume(s);
    let width = f["width"].as_f64().expect("a width");
    let flat: Vec<f64> = kernel::subshapes(s, Kind::Face)
        .iter()
        .filter(|f| {
            let b = kernel::bbox(f).expect("a box");
            b[5] - b[2] < 1e-3
        })
        .map(kernel::area)
        .collect();
    assert_eq!(flat.len(), 2, "two flat ends");
    for a in flat {
        close(a * width, v);
    }
    v
}

/// The outline's area by the closed form, `root` and `tip` as multiples of the module off the pitch circle.
fn area(m: f64, z: f64, x: f64, helix: f64, play: f64, root: f64, tip: f64) -> f64 {
    let (a, b) = (20f64.to_radians(), helix.to_radians());
    let mt = m / b.cos();
    let at = (a.tan() / b.cos()).atan();
    let r = mt * z / 2.0;
    let rb = r * at.cos();
    let (ra, rf) = (r + m * tip, r - m * root);
    let inv = |v: f64| v.tan() - v;
    let half = (PI * mt / 2.0 + 2.0 * x * m * at.tan() - play / 2.0) / (2.0 * r) + inv(at);
    let t = |v: f64| ((v / rb).powi(2) - 1.0).max(0.0).sqrt();
    let (ta, tf) = (t(ra), t(rf));
    let (pa, pf) = (half - (ta - ta.atan()), half - (tf - tf.atan()));
    z * (ra * ra * pa + rb * rb * (ta.powi(3) - tf.powi(3)) / 3.0 + rf * rf * (PI / z - pf))
}

fn outer_area(m: f64, z: f64, x: f64, helix: f64, play: f64) -> f64 {
    area(m, z, x, helix, play, 1.25 - x, 1.0 + x)
}

const HOLE: f64 = PI * 2.5 * 2.5;

#[isolated_test]
fn gears_have_the_volume_of_their_involute_outline() {
    if !built() {
        return;
    }
    close((outer_area(2.0, 20.0, 0.0, 0.0, 0.0) - HOLE) * 10.0, 12064.707);
    close(volume(json!({"module": 2, "teeth": 20})), 12064.707);
    close(volume(json!({"teeth": 20, "tooth": "helical", "helixAngle": 30})), 16293.496);
    close(volume(json!({"teeth": 20, "tooth": "herringbone", "helixAngle": 30, "hand": "left"})), 16293.496);
    close(volume(json!({"gear": "ring", "teeth": 40, "rim": 4, "backlash": 0.2})), 17291.727);
    close(volume(json!({"teeth": 10, "bore": 0})), 3495.844);
}

#[isolated_test]
fn any_gear_follows_the_closed_form() {
    if !built() {
        return;
    }
    for (m, z, x, play) in
        [(1.5, 17.0, 0.25, 0.1), (0.8, 63.0, -0.3, 0.05), (3.0, 41.0, 0.0, 0.3), (1.0, 200.0, 0.4, 0.0)]
    {
        let v = volume(json!({"module": m, "teeth": z, "shift": x, "backlash": play, "width": 7, "bore": 4}));
        close(v, (outer_area(m, z, x, 0.0, play) - PI * 4.0) * 7.0);
    }
    for tooth in ["helical", "herringbone"] {
        let v = volume(json!({"module": 1.5, "teeth": 23, "tooth": tooth, "helixAngle": 45, "width": 19}));
        close(v, (outer_area(1.5, 23.0, 0.0, 45.0, 0.0) - HOLE) * 19.0);
        let v = volume(json!({"gear": "ring", "module": 1.5, "teeth": 60, "tooth": tooth, "helixAngle": 25, "rim": 3}));
        let disc = 1.5 / 25f64.to_radians().cos() * 30.0 + 1.5 * 1.25 + 3.0;
        close(v, (PI * disc * disc - area(1.5, 60.0, 0.0, 25.0, 0.0, 1.0, 1.25)) * 10.0);
    }
}

#[isolated_test]
fn a_bore_takes_its_clearance_and_a_flat() {
    if !built() {
        return;
    }
    let solid = outer_area(2.0, 20.0, 0.0, 0.0, 0.0) * 10.0;
    close(volume(json!({"bore": 0, "boreClearance": 3, "flatDepth": 9})), solid);
    close(volume(json!({"bore": 8, "boreClearance": 0.4})), solid - PI * 4.2 * 4.2 * 10.0);
    let (r, flat) = (4.1f64, 3.1f64);
    let cap = r * r * (flat / r).acos() - flat * (r * r - flat * flat).sqrt();
    let v = volume(json!({"bore": 8, "boreClearance": 0.2, "flatDepth": 1}));
    close(v, solid - (PI * r * r - cap) * 10.0);
}

#[isolated_test]
fn the_mate_stands_at_the_working_distance() {
    if !built() {
        return;
    }
    // Worked out here from inv(aw) = inv(at) + 2 (x1 + x2) tan(a) / (z1 + z2), by halving.
    let a = 20f64.to_radians();
    let x = 1.0 - 10.0 * a.sin().powi(2) / 2.0;
    assert!((x - 0.41511).abs() < 1e-5, "{x}");
    let want = a.tan() - a + 2.0 * x * a.tan() / 40.0;
    let (mut low, mut high) = (a, 1.0);
    for _ in 0..60 {
        let mid = (low + high) / 2.0;
        if mid.tan() - mid < want {
            low = mid;
        } else {
            high = mid;
        }
    }
    let distance = 40.0 * a.cos() / low.cos();
    assert!((distance - 40.7768).abs() < 1e-4, "{distance}");

    let r = build(vec![gear(json!({"teeth": 10, "bore": 0, "mate": true, "mateTeeth": 30, "mateAngle": 37}))]);
    sound(&r, 2);
    let (g, m) = (&r.bodies[0].shape, &r.bodies[1].shape);
    // Beside its mate both tips are cut by what the axes did not move apart, so it is a little less than the lone 3495.844.
    let cut = x - (distance - 40.0) / 2.0;
    assert!((cut - 0.02672).abs() < 1e-5, "{cut}");
    close(straight_volume(g), area(2.0, 10.0, x, 0.0, 0.0, 1.25 - x, 1.0 + x - cut) * 10.0);
    close(straight_volume(m), area(2.0, 30.0, 0.0, 0.0, 0.0, 1.25, 1.0 - cut) * 10.0);
    let c = kernel::center_of_mass(m).expect("a center");
    assert!((c[0].hypot(c[1]) - distance).abs() < 1e-4, "{c:?}");
    assert!((c[1].atan2(c[0]).to_degrees() - 37.0).abs() < 1e-4, "{c:?}");
    assert_eq!((r.bodies[0].name.as_str(), r.bodies[1].name.as_str()), ("Gear", "Mate gear"));

    // Plain pairs stand at the sum of the pitch radii, a ring's pinion at the difference.
    for (with, want) in [
        (json!({"teeth": 20, "mateTeeth": 20}), 40.0),
        (json!({"teeth": 20, "mateTeeth": 30}), 50.0),
        (json!({"gear": "ring", "teeth": 40, "mateTeeth": 10}), 30.0),
    ] {
        let mut f = gear(with);
        f["mate"] = json!(true);
        let r = build(vec![f]);
        sound(&r, 2);
        let c = kernel::center_of_mass(&r.bodies[1].shape).expect("a center");
        assert!((c[0].hypot(c[1]) - want).abs() < 1e-4, "{c:?} is not {want} away");
    }
}

fn shared(a: &Shape, b: &Shape) -> f64 {
    kernel::boolean_op(a, &[b], BoolKind::Common).map_or(0.0, |s| kernel::volume(&s).abs())
}

fn turned(s: &Shape, about: [f64; 3], radians: f64) -> Shape {
    kernel::rotated_about(s, about, [0.0, 0.0, 1.0], radians.to_degrees()).expect("turns")
}

#[isolated_test]
fn a_pair_turns_freely_and_jams_when_one_is_turned_alone() {
    if !built() {
        return;
    }
    // Options, then the teeth of both, the radius the play is measured at, and which way the mate turns.
    let cases = [
        (json!({"teeth": 20, "mateTeeth": 30, "mateAngle": 37}), 20.0, 30.0, 20.0, -1.0),
        (json!({"teeth": 10, "mateTeeth": 30, "mateAngle": 200, "bore": 0}), 10.0, 30.0, 10.0, -1.0),
        (json!({"teeth": 17, "mateTeeth": 12, "tooth": "helical", "mateAngle": 71}), 17.0, 12.0, 18.0, -1.0),
        (json!({"teeth": 18, "mateTeeth": 25, "tooth": "herringbone", "mateAngle": -20}), 18.0, 25.0, 19.2, -1.0),
        (json!({"gear": "ring", "teeth": 40, "mateTeeth": 14, "mateAngle": 50}), 40.0, 14.0, 40.0, 1.0),
        (
            json!({"gear": "ring", "teeth": 30, "mateTeeth": 18, "mateAngle": 11, "tooth": "helical"}),
            30.0,
            18.0,
            32.0,
            1.0,
        ),
    ];
    for (with, z1, z2, radius, way) in cases {
        let mut f = gear(with);
        f["mate"] = json!(true);
        f["backlash"] = json!(0.2);
        f["offsetX"] = json!(-13);
        f["offsetY"] = json!(6);
        let r = build(vec![f.clone()]);
        sound(&r, 2);
        let (g, m) = (&r.bodies[0].shape, &r.bodies[1].shape);
        let c = kernel::center_of_mass(m).expect("a center");
        let own = [-13.0, 6.0, 0.0];
        for part in [0.0, 0.25, 0.5] {
            let t = part * 2.0 * PI / z1;
            let v = shared(&turned(g, own, t), &turned(m, c, way * t * z1 / z2));
            assert!(v < 1e-6, "{f}: {v} mm3 shared after {part} of a tooth");
        }
        for side in [-1.0, 1.0] {
            let free = shared(&turned(g, own, side * 0.08 / radius), m);
            assert!(free < 1e-6, "{f}: {free} mm3 shared inside the play");
            let jammed = shared(&turned(g, own, side * 0.13 / radius), m);
            assert!(jammed > 1e-3, "{f}: turned alone past the play it shares only {jammed} mm3");
        }
    }
}

#[test]
fn every_outer_pair_keeps_a_quarter_module_at_its_roots_and_stays_in_contact() {
    let pair = |tooth, helix_angle, pressure_angle, shift, z1: u32, z2: u32| {
        maths::pair(&maths::Options {
            ring: false,
            module: 1.5,
            teeth: f64::from(z1),
            width: 11.0,
            pressure_angle,
            tooth,
            helix_angle,
            left_hand: false,
            backlash: 0.1,
            auto_shift: true,
            shift,
            rim: 4.0,
            mate: Some((f64::from(z2), 37.0)),
        })
    };
    use maths::Tooth::{Helical, Herringbone, Straight};
    let teeth = [5, 7, 9, 10, 11, 12, 13, 15, 17, 20, 26, 35, 60];
    let (mut made, mut lost) = (0, 0);
    for (tooth, helix) in [(Straight, 0.0), (Helical, 20.0), (Helical, 45.0), (Herringbone, 30.0)] {
        for pressure in [12.0, 14.5, 20.0, 25.0] {
            for shift in [0.0, 0.5, 1.0, 1.5] {
                for (z1, z2) in teeth.iter().flat_map(|a| teeth.iter().map(move |b| (*a, *b))) {
                    let what = format!("{tooth:?} {helix}, {z1}/{z2} at {pressure}, shift {shift}");
                    let p = match pair(tooth, helix, pressure, shift, z1, z2) {
                        Ok(p) => p,
                        Err(e) => {
                            assert!(e.contains("lose contact") || e.contains("come to a point"), "{what}: {e}");
                            lost += u32::from(e.contains("lose contact"));
                            continue;
                        }
                    };
                    made += 1;
                    let (g, m) = (&p.gear, p.mate.as_ref().expect("a mate"));
                    let (w, a) = (&m.wheel, m.distance);
                    for clear in [a - g.tip - w.root, a - w.tip - g.root] {
                        assert!((clear - 0.375).abs() < 1e-9, "{what}: {clear} mm at the root");
                    }
                    let beta = f64::to_radians(helix);
                    let base_pitch = 2.0 * PI * g.base_radius / f64::from(z1);
                    let path = (a * a - (g.base_radius + w.base_radius).powi(2)).sqrt();
                    let reach = |w: &maths::Wheel| (w.tip * w.tip - w.base_radius * w.base_radius).sqrt();
                    let face = if tooth == Herringbone { 5.5 } else { 11.0 };
                    let contact = (reach(g) + reach(w) - path) / base_pitch + face * beta.sin() / (PI * 1.5);
                    assert!(contact >= 1.0, "{what}: {contact} teeth in contact");
                }
            }
        }
    }
    assert!(made > 6000 && lost > 0, "{made} made, {lost} lost contact");
    for (z1, z2, pressure, shift) in [(12, 12, 14.5, 0.0), (15, 15, 14.5, 0.0), (20, 9, 20.0, 1.0)] {
        assert!(pair(Straight, 0.0, pressure, shift, z1, z2).is_ok(), "{z1}/{z2} at {pressure}");
    }
}

#[isolated_test]
fn a_shifted_pair_never_shares_space() {
    if !built() {
        return;
    }
    let mut overlaps = Vec::new();
    for (z1, z2, with) in [
        (12.0, 12.0, json!({"pressureAngle": 14.5})),
        (15.0, 15.0, json!({"pressureAngle": 14.5})),
        (20.0, 9.0, json!({"shift": 1.0})),
        (9.0, 9.0, json!({"pressureAngle": 14.5, "tooth": "helical"})),
    ] {
        let mut f = gear(with);
        for (k, v) in [("teeth", json!(z1)), ("mateTeeth", json!(z2)), ("mate", json!(true)), ("bore", json!(0))] {
            f[k] = v;
        }
        f["backlash"] = json!(0.2);
        // A tooth points right at the mate, where it reaches deepest.
        f["mateAngle"] = json!(2.0 * 360.0 / z1);
        let r = build(vec![f.clone()]);
        sound(&r, 2);
        let (g, m) = (&r.bodies[0].shape, &r.bodies[1].shape);
        let c = kernel::center_of_mass(m).expect("a center");
        for part in [0.0, 0.25, 0.5, 0.75] {
            let t = part * 2.0 * PI / z1;
            let v = shared(&turned(g, [0.0; 3], t), &turned(m, c, -t * z1 / z2));
            if v >= 1e-6 {
                overlaps.push(format!("{z1}/{z2}: {v:.4} mm3 after {part} of a tooth"));
            }
        }
    }
    assert!(overlaps.is_empty(), "{overlaps:#?}");
}

/// A block turned and moved off the origin, and where a point of it went.
fn slanted(base: Value) -> (Vec<Value>, impl Fn([f64; 3]) -> [f64; 3]) {
    let (turn, shift) = ([25.0, -35.0, 15.0], [40.0, -12.0, 9.0]);
    let moved = json!({"id": "mv", "type": "move", "rx": turn[0], "ry": turn[1], "rz": turn[2],
                       "dx": shift[0], "dy": shift[1], "dz": shift[2], "bodies": ["body1"]});
    (vec![base, moved], move |p| kernel::euler_point(turn, shift, p))
}

fn face_at(p: [f64; 3]) -> Value {
    json!({"kind": "face", "by": "nearest", "point": p, "body": "body1"})
}

/// The centers of a straight gear's two flat ends.
fn ends(s: &Shape) -> Vec<[f64; 3]> {
    let mut all: Vec<[f64; 4]> =
        kernel::subshapes(s, Kind::Face).iter().filter_map(|f| kernel::face_area_centre(f)).collect();
    all.sort_by(|a, b| b[0].total_cmp(&a[0]));
    all[..2].iter().map(|c| [c[1], c[2], c[3]]).collect()
}

fn stands_between(s: &Shape, from: [f64; 3], to: [f64; 3]) {
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4);
    let e = ends(s);
    assert!(near(e[0], from) && near(e[1], to) || near(e[1], from) && near(e[0], to), "{e:?} is not {from:?} {to:?}");
}

#[isolated_test]
fn a_gear_stands_on_a_flat_face_and_around_a_shaft() {
    if !built() {
        return;
    }
    let (mut doc, at) = slanted(json!({"id": "b", "type": "box", "length": 30, "width": 20, "height": 12}));
    doc.push(gear(json!({"face": face_at(at([3.0, 2.0, 6.0])), "lift": 1.5, "angle": 13})));
    let r = build(doc.clone());
    sound(&r, 2);
    close(straight_volume(&r.bodies[1].shape), 12064.707);
    stands_between(&r.bodies[1].shape, at([0.0, 0.0, 7.5]), at([0.0, 0.0, 17.5]));

    doc[2]["offsetX"] = json!(3);
    doc[2]["offsetY"] = json!(-4);
    let r = build(doc.clone());
    sound(&r, 2);
    let (c, o) = (kernel::center_of_mass(&r.bodies[1].shape).unwrap(), at([0.0, 0.0, 12.5]));
    let off = c.iter().zip(o).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
    assert!((off - 5.0).abs() < 1e-4, "{off}");

    // A lone pick kept in a list is still one face, two are not.
    doc[2]["face"] = json!([face_at(at([3.0, 2.0, 6.0]))]);
    sound(&build(doc.clone()), 2);
    doc[2]["face"] = json!([face_at(at([3.0, 2.0, 6.0])), face_at(at([15.0, 0.0, 0.0]))]);
    refuses(&build(doc.clone()), "pick only one face to place it on");
    doc[2]["face"] = json!({"kind": "face", "by": "all", "body": "body1"});
    refuses(&build(doc), "pick only one face to place it on");

    let (mut doc, at) = slanted(json!({"id": "c", "type": "cylinder", "radius": 2.5, "height": 60}));
    doc.push(gear(json!({"face": face_at(at([2.5, 0.0, 4.0])), "lift": 8})));
    let r = build(doc);
    sound(&r, 2);
    stands_between(&r.bodies[1].shape, at([0.0, 0.0, -22.0]), at([0.0, 0.0, -12.0]));
    assert!(shared(&r.bodies[0].shape, &r.bodies[1].shape) < 1e-6, "the shaft runs into the gear");

    let ball = json!({"id": "s", "type": "sphere", "radius": 9});
    let r = build(vec![ball, gear(json!({"face": face_at([0.0, 9.0, 0.0])}))]);
    refuses(&r, "the picked face is neither flat nor round, pick a flat or round one");
}

#[isolated_test]
fn a_gear_stands_outside_every_flat_face_of_a_mirrored_body() {
    if !built() {
        return;
    }
    let (mut doc, at) = slanted(json!({"id": "b", "type": "box", "length": 30, "width": 20, "height": 12}));
    doc.push(json!({"id": "mi", "type": "mirror", "plane": {"name": "YZ"}, "bodies": ["body1"]}));
    for side in [1.0, -1.0] {
        for (axis, half) in [(0, 15.0), (1, 10.0), (2, 6.0)] {
            for way in [1.0, -1.0] {
                let out = |far: f64| {
                    let mut p = [0.0; 3];
                    p[axis] = way * (half + far);
                    let p = at(p);
                    [side * p[0], p[1], p[2]]
                };
                let mut all = doc.clone();
                all.push(gear(
                    json!({"module": 0.5, "teeth": 12, "bore": 0, "width": 7, "lift": 1.5, "face": face_at(out(0.0))}),
                ));
                let r = build(all);
                assert!(r.errors.is_empty(), "{:?}", r.errors);
                stands_between(&r.bodies.last().expect("the gear").shape, out(1.5), out(8.5));
            }
        }
    }
}

/// How far the nearest face is from the two flanks of tooth 0 on the pitch circle, `turned` degrees round at `z`.
fn off_the_flanks(s: &Shape, pitch: f64, teeth: f64, turned: f64, about: [f64; 2], z: f64) -> f64 {
    let faces = kernel::subshapes(s, Kind::Face);
    [-90.0, 90.0]
        .into_iter()
        .map(|half| {
            let (sin, cos) = (turned + half / teeth).to_radians().sin_cos();
            let p = [about[0] + pitch * cos, about[1] + pitch * sin, z];
            faces.iter().filter_map(|f| kernel::distance_to_point(f, p)).fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

#[isolated_test]
fn the_teeth_climb_the_way_of_the_hand_from_the_angle() {
    if !built() {
        return;
    }
    let pitch = 17.0 / 30f64.to_radians().cos();
    let climb = (30f64.to_radians().tan() / pitch).to_degrees();
    for tooth in ["helical", "herringbone"] {
        for (hand, way) in [("right", 1.0), ("left", -1.0)] {
            let f = gear(json!({"teeth": 17, "tooth": tooth, "helixAngle": 30,
                                "hand": hand, "angle": 13, "offsetX": -13, "offsetY": 6, "lift": 4}));
            let r = build(vec![f]);
            sound(&r, 1);
            let s = &r.bodies[0].shape;
            for z in [0.4, 3.7, 7.2] {
                let up = if tooth == "herringbone" { f64::min(z, 10.0 - z) } else { z };
                let off = |turned: f64| off_the_flanks(s, pitch, 17.0, turned, [-13.0, 6.0], z + 4.0);
                let right = off(13.0 + way * climb * up);
                assert!(right < 2e-3, "{tooth} {hand} at {z}: {right} mm off");
                assert!(off(13.0 - way * climb * up) > 0.1, "{tooth} {hand} at {z}: the other hand fits too");
                assert!(off(way * climb * up) > 0.1, "{tooth} {hand} at {z}: the angle is not taken");
            }
        }
    }
}

#[isolated_test]
fn a_ring_and_its_pinion_never_share_space() {
    if !built() {
        return;
    }
    let pair = |ring: u32, pinion: u32, pressure: f64| {
        gear(json!({"gear": "ring", "teeth": ring, "mate": true, "mateTeeth": pinion, "pressureAngle": pressure,
                    "width": 6, "backlash": 0.2, "mateAngle": 23}))
    };
    for (ring, pinion, pressure, least) in [(100, 88, 12.0, 106), (60, 48, 14.5, 61)] {
        refuses(
            &build(vec![pair(ring, pinion, pressure)]),
            &format!(
                "the mate's teeth would catch on the ring's, use {least} teeth or more for the ring or a higher pressure angle"
            ),
        );
    }
    refuses(
        &build(vec![pair(200, 188, 14.5)]),
        "the mate's teeth would catch on the ring's, use a higher pressure angle or fewer teeth for the mate",
    );
    for (ring, pinion, pressure) in [(106, 88, 12.0), (61, 48, 14.5), (60, 48, 20.0), (24, 12, 14.5)] {
        let r = build(vec![pair(ring, pinion, pressure)]);
        sound(&r, 2);
        let (g, m) = (&r.bodies[0].shape, &r.bodies[1].shape);
        let c = kernel::center_of_mass(m).expect("a center");
        for i in 0..6 {
            let t = f64::from(i) / 6.0 * 2.0 * PI / f64::from(ring);
            let v = shared(&turned(g, [0.0; 3], t), &turned(m, c, t * f64::from(ring) / f64::from(pinion)));
            assert!(v < 1e-6, "{ring}/{pinion} at {pressure}: {v} mm3 shared");
        }
    }
}

#[isolated_test]
fn a_tooth_count_bound_to_a_parameter_follows_it() {
    if !built() {
        return;
    }
    let made = |n: u32| {
        let f = gear(json!({"teeth": "n", "bore": "hole"}));
        let r = build_doc(json!({"parameters": {"n": n, "hole": 6}, "features": [f]}));
        sound(&r, 1);
        straight_volume(&r.bodies[0].shape)
    };
    for n in [20, 24] {
        close(made(n), (outer_area(2.0, f64::from(n), 0.0, 0.0, 0.0) - PI * 9.0) * 10.0);
    }
}

#[isolated_test]
fn a_part_takes_the_names_its_step_was_given_and_its_own_for_the_rest() {
    if !built() {
        return;
    }
    let names = |step: Value| {
        let r = build_doc(json!({"parameters": {}, "bodyIds": {}, "features": [step]}));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        r.bodies.iter().map(|b| b.name.clone()).collect::<Vec<_>>()
    };
    let german = json!({"gear": "Zahnrad", "ring": "Hohlrad", "mate": "  "});
    assert_eq!(names(gear(json!({"mate": true, "bodyNames": german}))), ["Zahnrad", "Mate gear"]);
    assert_eq!(names(gear(json!({"gear": "ring", "teeth": 45, "bodyNames": german}))), ["Hohlrad"]);
    let pulley = |more: Value| json!({"id": "p", "type": "beltPulley", "bodyNames": more});
    assert_eq!(names(pulley(json!({"pulley": "Riemenscheibe"}))), ["Riemenscheibe"]);
    assert_eq!(names(pulley(json!(["Riemenscheibe"]))), ["Pulley"]);
    let bearing = json!({"id": "b", "type": "printedBearing",
        "bodyNames": {"outerRing": "Au\u{df}enring", "innerRing": "Innenring", "rollers": "Rollen"}});
    assert_eq!(names(bearing), ["Au\u{df}enring", "Innenring", "Rollen"]);
}

#[isolated_test]
fn a_gear_keeps_its_body_id_through_every_edit() {
    if !built() {
        return;
    }
    let after = json!({"id": "bx", "type": "box", "length": 5, "width": 6, "height": 7});
    let mut ids = json!({});
    let mut step = |with: Value| {
        let r = build_doc(json!({"parameters": {}, "bodyIds": ids.clone(), "features": [gear(with), after.clone()]}));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        ids = serde_json::to_value(&r.body_ids).expect("a map");
        r.bodies.iter().map(|b| (b.name.clone(), b.id.clone())).collect::<Vec<_>>()
    };
    let first = step(json!({"teeth": 20}));
    assert_eq!(first.len(), 2);
    assert_eq!(step(json!({"teeth": 24})), first);
    let paired = step(json!({"teeth": 24, "mate": true}));
    assert_eq!((paired.len(), &paired[0], &paired[2]), (3, &first[0], &first[1]));
    assert!(first.iter().all(|b| b.1 != paired[1].1), "{paired:?}");
    assert_eq!(step(json!({"teeth": 24, "tooth": "helical"})), first);
    assert_eq!(step(json!({"teeth": 20, "mate": true})), paired);
}

#[isolated_test]
fn a_fillet_on_the_bore_survives_a_new_width() {
    if !built() {
        return;
    }
    let lone = build(vec![gear(json!({}))]);
    let part = &lone.bodies[0].shape;
    // The bore's rims are the only edges that stay within its radius.
    let rim = |z: f64| {
        let found: Vec<Shape> = kernel::subshapes(part, Kind::Edge)
            .into_iter()
            .filter(|e| {
                let b = kernel::bbox(e).expect("a box");
                b[..2].iter().all(|v| *v > -2.6)
                    && b[3..5].iter().all(|v| *v < 2.6)
                    && (b[2] - z).abs() < 1e-3
                    && (b[5] - z).abs() < 1e-3
            })
            .collect();
        assert_eq!(found.len(), 1, "one rim at {z}");
        edge_fingerprint(&found[0], part).expect("a fingerprint")
    };
    let edge = json!({"kind": "edge", "by": "match", "fp": rim(0.0), "body": "body1"});
    let round = json!({"id": "f", "type": "fillet", "radius": 1, "edges": edge});
    // A quarter round's corner turned about the axis, by Pappus.
    let corner = 1.0 - PI / 4.0;
    let center = 2.5 + (0.5 - PI / 4.0 * (1.0 - 4.0 / (3.0 * PI))) / corner;
    let gone = corner * 2.0 * PI * center;
    for width in [10.0, 16.0] {
        let r = build(vec![gear(json!({"width": width})), round.clone()]);
        sound(&r, 1);
        let s = &r.bodies[0].shape;
        let lost = (outer_area(2.0, 20.0, 0.0, 0.0, 0.0) - HOLE) * width - straight_volume(s);
        assert!((lost - gone).abs() < 0.05 * gone, "width {width}: {lost} mm3 gone, not {gone}");
        let c = kernel::center_of_mass(s).expect("a center");
        assert!(c[2] > width / 2.0 + 1e-4, "the upper rim was rounded: {c:?}");
    }
}

fn refuses(r: &Rebuild, said: &str) {
    let all: Vec<&str> = r.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(all.len(), 1, "{all:?} should say {said:?}");
    assert!(all[0].ends_with(said), "{:?} does not say {said:?}", all[0]);
}

#[isolated_test]
fn what_cannot_be_made_is_refused_in_plain_words() {
    if !built() {
        return;
    }
    let ring = |with: Value| {
        let mut f = json!({"gear": "ring", "mate": true});
        for (k, v) in with.as_object().unwrap() {
            f[k] = v.clone();
        }
        f
    };
    let cases = [
        (json!({"teeth": 20.5}), "the gear must be a whole number of teeth"),
        (json!({"teeth": 4}), "the gear must have 5 to 200 teeth"),
        (json!({"teeth": 201}), "the gear must have 5 to 200 teeth"),
        (json!({"mate": true, "mateTeeth": 201}), "the mate must have 5 to 200 teeth"),
        (
            json!({"tooth": "herringbone", "teeth": 61}),
            "the gear can have at most 60 teeth as a herringbone, use helical for more",
        ),
        (
            json!({"tooth": "herringbone", "mate": true, "mateTeeth": 61}),
            "the mate can have at most 60 teeth as a herringbone, use helical for more",
        ),
        (json!({"module": 0}), "the module must be more than 0"),
        (json!({"width": -3}), "the width must be more than 0"),
        (json!({"gear": "ring", "teeth": 40, "rim": 0}), "the rim must be more than 0"),
        (json!({"bore": -1}), "the bore must be 0 or more"),
        (json!({"boreClearance": -0.1}), "the bore clearance must be 0 or more"),
        (json!({"backlash": -0.1}), "the backlash must be 0 or more"),
        (json!({"flatDepth": 2.5}), "the flat depth must be less than half the bore"),
        (json!({"pressureAngle": 9}), "the pressure angle must be 10 to 35 degrees"),
        (json!({"tooth": "helical", "helixAngle": 0}), "the helix angle must be above 0 and at most 45 degrees"),
        (json!({"tooth": "helical", "helixAngle": 45.5}), "the helix angle must be above 0 and at most 45 degrees"),
        (
            json!({"teeth": 10, "bore": 0, "autoShift": false}),
            "10 teeth would be undercut, turn on Avoid undercut or set the shift to 0.42 or more",
        ),
        (json!({"teeth": 7, "bore": 0}), "the teeth come to a point, use 9 teeth or more"),
        (
            json!({"teeth": 9, "bore": 0, "module": 1, "backlash": 0.2}),
            "the teeth come to a point, use 10 teeth or more",
        ),
        (json!({"mate": true, "mateTeeth": 6}), "the mate's teeth come to a point, use 9 teeth or more"),
        (json!({"bore": 33.5}), "the bore leaves the gear less than 0.8 mm under the teeth, make it 33.4 mm or less"),
        (json!({"module": 0.15, "teeth": 12, "bore": 1}), "the gear is too small for a bore, set the bore to 0"),
        (
            ring(json!({"teeth": 41, "mateTeeth": 30})),
            "a ring needs at least 12 teeth more than the gear inside it, use 42 or more",
        ),
        (
            json!({"tooth": "herringbone", "width": 55.2}),
            "a herringbone of this helix angle can be at most 55.1 mm wide, make it narrower or lower the angle",
        ),
        (
            json!({"tooth": "helical", "helixAngle": 45, "teeth": 10, "module": 1, "bore": 0, "width": 1500}),
            "this helical gear can be at most 444.7 mm wide, make it narrower or lower the helix angle",
        ),
        (
            json!({"tooth": "helical", "helixAngle": 45, "teeth": 10, "module": 1, "bore": 0, "width": 444,
                   "mate": true, "mateTeeth": 10}),
            "this helical pair can be at most 283.1 mm wide, make it narrower or lower the helix angle",
        ),
        (json!({"pressureAngle": 35, "teeth": 30}), "the teeth come to a point, use a lower pressure angle"),
        (
            json!({"pressureAngle": 35, "teeth": 200}),
            "the gaps between the teeth come to a point, use a lower pressure angle",
        ),
        (
            json!({"pressureAngle": 35, "gear": "ring", "teeth": 60}),
            "the ring's gaps between the teeth come to a point, use a lower pressure angle",
        ),
        (json!({"shift": 5}), "the teeth come to a point, use less backlash or set the shift nearer 0"),
        (
            json!({"pressureAngle": 14.5, "teeth": 11, "mate": true, "mateTeeth": 11}),
            "the teeth would lose contact before the next ones meet, use 12 teeth or more for the gear",
        ),
        (
            json!({"pressureAngle": 14.5, "teeth": 18, "shift": 1, "mate": true, "mateTeeth": 11}),
            "the teeth would lose contact before the next ones meet, set the shift nearer 0",
        ),
        (
            json!({"tooth": "helical", "helixAngle": 45, "teeth": 5, "mate": true, "mateTeeth": 5, "bore": 0, "width": 1}),
            "the teeth would lose contact before the next ones meet, make the gears 2.3 mm wide or more",
        ),
        (json!({"tooth": "spiral"}), "tooth must be one of straight, helical, herringbone"),
    ];
    for (with, said) in cases {
        refuses(&build(vec![gear(with)]), said);
    }
    for with in [
        json!({"teeth": 10, "bore": 0, "autoShift": false, "shift": 0.42}),
        json!({"teeth": 9, "bore": 0, "backlash": 0.2}),
        json!({"teeth": 10, "bore": 0, "module": 1, "backlash": 0.2}),
        json!({"bore": 33.4}),
        json!({"tooth": "helical", "helixAngle": 45}),
        json!({"flatDepth": 2.4}),
        json!({"tooth": "herringbone", "width": 55.1}),
        json!({"width": 1500}),
        json!({"pressureAngle": 32, "teeth": 30}),
    ] {
        sound(&build(vec![gear(with)]), 1);
    }
    sound(&build(vec![gear(ring(json!({"teeth": 42, "mateTeeth": 30})))]), 2);
}

#[isolated_test]
fn the_largest_gear_builds_well_inside_its_time() {
    if !built() {
        return;
    }
    // One test at a time, see isolated.rs: side by side the others tripled these times.
    let timed = |with: Value| {
        let f = gear(with);
        let from = Instant::now();
        let r = build(vec![f.clone()]);
        let took = from.elapsed();
        eprintln!("{f}: {took:?}");
        sound(&r, if f["mate"] == true { 2 } else { 1 });
        // Under the 60 s a feature has, a pair being two gears.
        let most = if f["mate"] == true { 50 } else { 40 };
        assert!(took < Duration::from_secs(most), "{f}: {took:?}");
    };
    for (tooth, teeth, width) in
        [("helical", 200, 10), ("helical", 200, 200), ("herringbone", 60, 10), ("herringbone", 60, 55)]
    {
        for kind in ["outer", "ring"] {
            timed(json!({"gear": kind, "teeth": teeth, "tooth": tooth, "width": width}));
        }
    }
    timed(json!({"teeth": 60, "tooth": "herringbone", "width": 55, "mate": true, "mateTeeth": 60}));
    timed(json!({"gear": "ring", "teeth": 60, "tooth": "herringbone", "width": 55, "mate": true, "mateTeeth": 48}));
    // The widest a helical one may be, few turns of many teeth and many turns of few.
    let widest = |with: Value| {
        let mut f = json!({"tooth": "helical", "helixAngle": 45, "module": 1, "bore": 0});
        for (k, v) in with.as_object().expect("an object") {
            f[k] = v.clone();
        }
        timed(f);
    };
    widest(json!({"teeth": 10, "width": 444}));
    widest(json!({"teeth": 200, "width": 502, "mate": true, "mateTeeth": 200}));
    widest(json!({"gear": "ring", "teeth": 60, "width": 306, "mate": true, "mateTeeth": 48}));
}
