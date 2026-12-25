//! Printed bearings, their sizes worked out here on their own and their rollers pushed at the lips.

use std::collections::HashMap;

use super::*;
use crate::bearing_maths::Bearing;
use crate::maths::Read;

const NAMES: [&str; 3] = ["Outer ring", "Inner ring", "Rollers"];

/// A bearing with the acceptance numbers' exact bore, changed by `with`.
fn bearing(with: Value) -> Value {
    let mut f = json!({"id": "b1", "type": "printedBearing", "boreClearance": 0});
    for (k, v) in with.as_object().expect("an object") {
        f[k] = v.clone();
    }
    f
}

/// Three valid bodies in their order, the rollers `count` solids.
fn whole(r: &Rebuild, from: usize, count: usize) {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies[from..].iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), NAMES);
    for (b, solids) in r.bodies[from..].iter().zip([1, 1, count]) {
        assert_eq!(kernel::count(&b.shape, Kind::Solid), solids, "{}", b.name);
        assert!(po_is_valid(b.shape.raw()), "{} is not valid", b.name);
    }
}

fn made(with: Value, count: usize) -> [Shape; 3] {
    let r = build(vec![bearing(with)]);
    whole(&r, 0, count);
    let Ok(parts) = <[_; 3]>::try_from(r.bodies) else { panic!("three bodies") };
    parts.map(|b| b.shape)
}

fn moved(s: &Shape, by: [f64; 3]) -> Shape {
    kernel::translated(s, by).expect("moves")
}

#[isolated_test]
fn the_default_bearing_has_its_volumes_and_nothing_touches() {
    if !built() {
        return;
    }
    let parts = made(json!({}), 12);
    let volumes = parts.each_ref().map(kernel::volume);
    for (got, want) in volumes.into_iter().zip([747.3950, 356.6531, 693.488]) {
        assert!((got - want).abs() < 1e-3, "{got} is not {want}");
    }
    for roller in kernel::subshapes(&parts[2], Kind::Solid) {
        let v = kernel::volume(&roller);
        assert!((v - 57.7906).abs() < 1e-4, "{v}");
    }
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        assert!(shared(&parts[a], &parts[b]) < 1e-9, "{} runs into {}", NAMES[a], NAMES[b]);
    }
    // The form's own values, whose hole is 0.2 wider.
    let r = build(vec![json!({"id": "b1", "type": "printedBearing"})]);
    whole(&r, 0, 12);
    assert!((kernel::volume(&r.bodies[1].shape) - 338.8403).abs() < 1e-3);
    assert!((kernel::volume(&r.bodies[0].shape) - 747.3950).abs() < 1e-3);
}

/// The volume between two radii, `race` sloping to `edge` at 45 degrees at both ends.
fn sleeve(back: f64, race: f64, edge: f64, height: f64) -> f64 {
    let rise = (edge - race).abs();
    let disc = |r: f64| PI * r * r;
    let sloped = PI * rise * (edge * edge + edge * race + race * race) / 3.0;
    (disc(race) * (height - 2.0 * rise) + 2.0 * sloped - disc(back) * height).abs()
}

#[isolated_test]
fn any_bearing_follows_its_formula() {
    if !built() {
        return;
    }
    // The lip held by its limit, the roller's radius and the height, one each.
    let cases = [
        (15.0, 47.0, 14.0, 2.5, 0.3, 0.8, 8),
        (8.0, 20.0, 9.0, 1.7, 0.2, 0.55, 0),
        (20.0, 42.0, 2.4, 2.0, 0.22, 0.6, 0),
    ];
    for (bore, outer, height, wall, c, lip, count) in cases {
        let (inner, race) = (bore / 2.0 + wall, outer / 2.0 - wall);
        let r = (race - inner - 2.0 * c) / 2.0;
        let on = inner + c + r;
        // As many as leave the clearance between two neighbors.
        let mut n = 6;
        while 2.0 * on * (PI / f64::from(n + 1)).sin() >= 2.0 * r + c {
            n += 1;
        }
        assert!(count == 0 || n == count, "{n} rollers");
        let parts = made(
            json!({"bore": bore, "outer": outer, "height": height, "wall": wall, "clearance": c,
                   "boreClearance": 0.3, "angle": 17, "offsetX": 7, "offsetY": -4, "lift": 2.5}),
            n as usize,
        );
        let short = lip - (2f64.sqrt() - 1.0) * c;
        close(kernel::volume(&parts[0]), sleeve(outer / 2.0, race, race - short, height));
        close(kernel::volume(&parts[1]), sleeve(bore / 2.0 + 0.15, inner, inner + short, height));
        close(kernel::volume(&parts[2]), f64::from(n) * sleeve(0.0, r, r - lip, height));
        let b = kernel::bbox(&parts[0]).expect("a box");
        let want = [7.0 - outer / 2.0, -4.0 - outer / 2.0, 2.5, 7.0 + outer / 2.0, -4.0 + outer / 2.0, 2.5 + height];
        assert!(b.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3), "{b:?} is not {want:?}");
        let a = 17f64.to_radians();
        let first = [7.0 + on * a.cos(), -4.0 + on * a.sin(), 2.5 + height];
        assert!(kernel::distance_to_point(&parts[2], first).expect("a distance") < 1e-6, "the first roller");
    }
}

#[isolated_test]
fn the_gap_is_the_clearance_all_along_a_roller() {
    if !built() {
        return;
    }
    let away = |s: &Shape, p: [f64; 3]| kernel::distance_to_point(s, p).expect("a distance");
    for c in [0.2, 0.13] {
        let parts = made(json!({"clearance": c}), 12);
        let (r, on) = (1.9 - c, 7.5);
        let lip = 0.8f64.min(r / 2.0);
        let mut least = [f64::INFINITY; 2];
        for i in 0..=28 {
            let z = 7.0 * f64::from(i) / 28.0;
            let wide = r - (lip - z.min(7.0 - z)).max(0.0);
            for k in 0..24 {
                let a = PI * f64::from(k) / 12.0;
                let p = [on + wide * a.cos(), wide * a.sin(), z];
                assert!(away(&parts[2], p) < 1e-6, "{p:?} is on the roller");
                for (ring, facing) in [(0, 0), (1, 12)] {
                    let gap = away(&parts[ring], p);
                    least[ring] = least[ring].min(gap);
                    // Past its own edge the slope ends, only there the gap may be wider.
                    if k == facing && (0.25..=6.75).contains(&z) {
                        assert!(gap < c * 1.09 && gap > c - 1e-6, "{} at {z}: {gap}", NAMES[ring]);
                    }
                }
            }
        }
        assert!(least.iter().all(|g| (g - c).abs() < 1e-6), "{least:?} is not {c}");
        let apart = 2.0 * on * (PI / 12.0).sin() - 2.0 * r;
        assert!(apart >= c, "two rollers are {apart} apart");
    }
}

/// How deep a part gets into the rings on its way out along the axis, the most over all heights.
fn stopped(rings: [&Shape; 2], part: &Shape, up: f64) -> f64 {
    (1..=14)
        .map(|i| moved(part, [0.0, 0.0, up * 0.5 * f64::from(i)]))
        .map(|p| rings.iter().map(|r| shared(r, &p)).sum::<f64>())
        .fold(0.0, f64::max)
}

#[isolated_test]
fn the_rollers_run_into_the_lips_and_cannot_fall_out() {
    if !built() {
        return;
    }
    let [outer, inner, rollers] = made(json!({}), 12);
    for up in [1.0, -1.0] {
        // Loose for the clearance along the slope, 0.2828, then both lips hold every roller.
        let loose = moved(&rollers, [0.0, 0.0, up * 0.27]);
        assert!(shared(&outer, &loose) < 1e-9 && shared(&inner, &loose) < 1e-9);
        for ring in [&outer, &inner] {
            let hit =
                kernel::boolean_op(ring, &[&moved(&rollers, [0.0, 0.0, up * 0.5])], BoolKind::Common).expect("meets");
            assert_eq!(kernel::count(&hit, Kind::Solid), 12, "each roller is caught");
            // The ring cannot leave the rollers either.
            assert!(shared(&moved(ring, [0.0, 0.0, up * 0.5]), &rollers) > 0.1);
        }
    }
    // At the default and at the largest clearance, with the outer ring pushed aside as far as it goes, the roller
    // on the wide side is still caught wherever it stands.
    for (c, count) in [(0.2, 12), (0.32, 13)] {
        let [outer, inner, rollers] = made(json!({"clearance": c}), count);
        let roller = kernel::subshapes(&rollers, Kind::Solid)
            .into_iter()
            .find(|s| kernel::bbox(s).is_some_and(|b| b[0] > 5.0))
            .expect("the roller on +X");
        let aside = moved(&outer, [2.0 * c, 0.0, 0.0]);
        for i in 0..=4 {
            let out = moved(&roller, [2.0 * c * f64::from(i) / 4.0, 0.0, 0.0]);
            assert!(shared(&aside, &out) + shared(&inner, &out) < 1e-9, "it has room there");
            for up in [1.0, -1.0] {
                let deep = stopped([&aside, &inner], &out, up);
                assert!(deep > 1e-5, "clearance {c}, {i} quarters out: {deep}");
            }
        }
    }
}

#[isolated_test]
fn a_bearing_stands_on_a_flat_face_and_around_a_shaft() {
    if !built() {
        return;
    }
    let middles = |r: &Rebuild, want: [f64; 3]| {
        for b in &r.bodies[1..] {
            let got = kernel::center_of_mass(&b.shape).expect("a center");
            let off = got.iter().zip(want).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
            assert!(off < 1e-3, "{}: {got:?} is not {want:?}", b.name);
        }
    };
    let (mut doc, at) = slanted(json!({"id": "b", "type": "box", "length": 30, "width": 20, "height": 12}));
    doc.push(bearing(json!({"face": face_at(at([3.0, 2.0, 6.0])), "lift": 1.5, "angle": 13})));
    let r = build(doc);
    whole(&r, 1, 12);
    middles(&r, at([0.0, 0.0, 6.0 + 1.5 + 3.5]));

    let (mut doc, at) = slanted(json!({"id": "c", "type": "cylinder", "radius": 4, "height": 60}));
    doc.push(bearing(json!({"face": face_at(at([4.0, 0.0, 4.0])), "lift": 8, "boreClearance": 0.2})));
    let r = build(doc);
    whole(&r, 1, 12);
    middles(&r, at([0.0, 0.0, -30.0 + 8.0 + 3.5]));
    assert!(shared(&r.bodies[0].shape, &r.bodies[2].shape) < 1e-9, "the shaft runs into the inner ring");
}

#[isolated_test]
fn a_bearing_follows_its_parameters_and_keeps_its_body_ids() {
    if !built() {
        return;
    }
    let after = json!({"id": "bx", "type": "box", "length": 5, "width": 6, "height": 7});
    let mut ids = json!({});
    let mut step = |with: Value, params: Value| {
        let doc = json!({"parameters": params, "bodyIds": ids.clone(), "features": [bearing(with), after.clone()]});
        let r = build_doc(doc);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        ids = serde_json::to_value(&r.body_ids).expect("a map");
        let names = r.bodies.iter().map(|b| (b.name.clone(), b.id.clone())).collect::<Vec<_>>();
        (names, r.bodies.iter().map(|b| kernel::volume(&b.shape)).collect::<Vec<_>>())
    };
    let bound = json!({"clearance": "c", "outer": "d"});
    let (first, v) = step(bound.clone(), json!({"c": 0.2, "d": 22}));
    assert_eq!(first.len(), 4);
    close(v[2], 693.488);
    let (now, v) = step(bound, json!({"c": 0.1, "d": 22}));
    assert_eq!(now, first);
    let short = 0.8 - (2f64.sqrt() - 1.0) * 0.1;
    close(v[0], sleeve(11.0, 9.4, 9.4 - short, 7.0));
    close(v[1], sleeve(4.0, 5.6, 5.6 + short, 7.0));
    close(v[2], 12.0 * sleeve(0.0, 1.8, 1.0, 7.0));
    for with in [json!({"outer": 30}), json!({"bore": 14, "outer": 28, "height": 12}), json!({})] {
        assert_eq!(step(with, json!({})).0, first);
    }
}

#[isolated_test]
fn a_bearing_that_cannot_be_made_is_refused_in_plain_words() {
    if !built() {
        return;
    }
    let (mut doc, at) = slanted(json!({"id": "s", "type": "sphere", "radius": 9}));
    doc.push(bearing(json!({"face": face_at(at([0.0, 0.0, 9.0]))})));
    refuses(&build(doc), "the picked face is neither flat nor round, pick a flat or round one");
    let (mut doc, at) = slanted(json!({"id": "b", "type": "box", "length": 30, "width": 20, "height": 12}));
    let two = [face_at(at([3.0, 2.0, 6.0])), face_at(at([15.0, 2.0, 1.0]))];
    doc.push(bearing(json!({"face": two})));
    refuses(&build(doc), "pick only one face to place it on");

    let cases = [
        (json!({"bore": 0}), "the bore must be more than 0"),
        (json!({"outer": 0}), "the outside diameter must be more than 0"),
        (json!({"height": -7}), "the height must be more than 0"),
        (json!({"wall": 0}), "the wall must be more than 0"),
        (json!({"clearance": 0}), "the clearance must be more than 0"),
        (json!({"boreClearance": -0.1}), "the bore clearance must be 0 or more"),
        (
            json!({"wall": 0.89, "boreClearance": 0.2}),
            "the bore leaves the inner ring less than 0.8 mm, set the wall to 0.9 mm or more",
        ),
        (json!({"outer": 19.1}), "there is no room for the rollers, make the outside diameter 19.2 mm or more"),
        (json!({"outer": 5}), "there is no room for the rollers, make the outside diameter 19.2 mm or more"),
        (json!({"outer": 37.7}), "only 5 rollers fit and a bearing needs 6, make the outside diameter 37.6 mm or less"),
        (
            json!({"bore": 0.2, "wall": 0.8, "outer": 8.2}),
            "only 5 rollers fit and a bearing needs 6, make the bore 0.4 mm or more",
        ),
        (json!({"clearance": 0.33}), "the rollers would fall out, set the clearance to 0.32 mm or less"),
        (json!({"height": 1.93}), "the rollers would fall out, make the bearing 1.94 mm tall or more"),
        (
            json!({"clearance": 0.4, "height": 2}),
            "the rollers would fall out, set the clearance to 0.32 mm or less and make the bearing 3.1 mm tall or more",
        ),
    ];
    for (with, said) in cases {
        refuses(&build(vec![bearing(with)]), said);
    }
    for (with, count) in [
        (json!({"wall": 0.9, "boreClearance": 0.2}), 9),
        (json!({"outer": 19.2}), 19),
        (json!({"outer": 37.6}), 6),
        (json!({"clearance": 0.32}), 13),
        (json!({"height": 1.94}), 12),
        (json!({"clearance": 0.32, "height": 3.1}), 13),
    ] {
        made(with, count);
    }
}

#[isolated_test]
fn the_bearing_with_the_most_rollers_builds_well_inside_its_time() {
    if !built() {
        return;
    }
    let most = |outer: f64| json!({"bore": 200, "wall": 3, "outer": outer, "height": 25});
    let r = build(vec![bearing(most(217.0))]);
    let said = r.errors[0].message.clone();
    let least = said.split("make the outside diameter ").nth(1).and_then(|s| s.split(' ').next()).expect("a size");
    assert!(said.contains("a bearing can have at most 200 rollers"), "{said}");
    let from = Instant::now();
    made(most(least.parse().expect("a number")), 200);
    let took = from.elapsed();
    eprintln!("200 rollers: {took:?}");
    assert!(took < Duration::from_secs(30), "{took:?}");
}

struct Sizes(HashMap<&'static str, f64>);

impl Read for Sizes {
    fn num(&self, key: &str, default: f64) -> Result<f64, String> {
        Ok(self.0.get(key).copied().unwrap_or(default))
    }
    fn flag(&self, _: &str, default: bool) -> Result<bool, String> {
        Ok(default)
    }
    fn choice(&self, _: &str, choices: &[&'static str]) -> Result<&'static str, String> {
        Ok(choices[0])
    }
}

/// Whatever sizes are typed, following what each refusal says ends at a bearing.
#[test]
fn every_refusal_names_a_fix_that_works() {
    let fixes = [
        ("set the wall to ", "wall"),
        ("make the outside diameter ", "outer"),
        ("make the bore ", "bore"),
        ("set the clearance to ", "clearance"),
        ("make the bearing ", "height"),
    ];
    let mut seen = [0; 5];
    for bore in [0.1, 0.37, 3.0, 8.0, 61.3, 700.0] {
        for outer in [1.0, 11.7, 22.0, 90.1, 720.0, 5000.0] {
            for height in [0.04, 1.93, 7.0, 40.0] {
                for wall in [0.3, 0.8, 1.6, 9.3] {
                    for c in [0.01, 0.2, 0.31, 0.77, 6.0] {
                        let mut s = Sizes(HashMap::from([
                            ("bore", bore),
                            ("outer", outer),
                            ("height", height),
                            ("wall", wall),
                            ("clearance", c),
                        ]));
                        let from = format!("{:?}", s.0);
                        let mut steps = Vec::new();
                        while let Err(said) = Bearing::read(&s) {
                            for (i, (words, field)) in fixes.iter().enumerate() {
                                let Some(to) = said.split(words).nth(1) else { continue };
                                let to: f64 =
                                    to.split(' ').next().unwrap().parse().unwrap_or_else(|_| panic!("{said}"));
                                assert!(to > 0.0, "{said}");
                                s.0.insert(field, to);
                                seen[i] += 1;
                            }
                            steps.push(said);
                            assert!(steps.len() < 12, "{from} goes on: {steps:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(seen.iter().all(|n| *n > 0), "{seen:?}");
}
