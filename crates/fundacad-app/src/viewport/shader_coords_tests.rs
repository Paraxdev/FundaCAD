use glam::{vec3, Vec3};
use serde_json::{json, Value};

use super::*;
use crate::viewport::shader_program::patterns::tests::{color_of, colors, colors_near, At, HI, LO};

fn middle() -> Vec3 {
    (LO + HI) * 0.5
}

/// `from` as a color, `by` times it plus a half.
fn shown(mut nodes: Value, from: &str, by: f32) -> Program {
    let all = nodes.as_array_mut().unwrap();
    let node = |id: &str, op: &str, a: &str, b: f32| json!({"id": id, "type": "vectormath", "params": {"op": op, "bX": b, "bY": b, "bZ": b}, "in": {"a": a}});
    all.push(node("by", "multiply", from, by));
    all.push(node("plus", "add", "by", 0.5));
    color_of(nodes, "plus")
}

fn near(got: Vec3, want: Vec3, what: &str) {
    assert!((got - want).abs().max_element() < 2e-3, "{what}: {got} for {want}");
}

#[test]
fn a_place_reads_in_the_body_and_from_the_camera() {
    let node = |kind: &str| json!([{"id": "k", "type": kind}]);
    let programs = [
        color_of(node("position"), "k:box"),
        color_of(node("position"), "k:window"),
        shown(node("position"), "k:camera", 0.004),
        shown(node("camera"), "k", 0.004),
        shown(node("camera"), "k:depth", 0.004),
        shown(node("camera"), "k:direction", 0.5),
        shown(node("direction"), "k:reflection", 0.5),
        shown(node("bodyrandom"), "k:center", 0.004),
        shown(node("bodyrandom"), "k:size", 0.01),
    ];
    // The test's camera looks along y from 100 mm before the body's middle, the last point is behind it.
    let up = vec3(0.6, 0.0, 0.8);
    let places: Vec<At> =
        [LO, middle(), HI, vec3(101.0, 3.0, 41.0), vec3(101.0, -150.0, 41.0)].map(|p| (p, up, 0.01)).into();
    let Some(got) = colors(&programs, &places) else { return };
    for (i, (p, n, _)) in places.iter().enumerate() {
        let d = vec3(p.x - 110.0, p.z - 32.0, p.y + 91.0);
        near(got[0][i], ((p - LO) / (HI - LO)).max(Vec3::ZERO), "in the box");
        near(
            got[1][i],
            vec3(0.5 + 0.5 * d.x / (0.5 * d.z.abs()), 0.5 + 0.5 * d.y / (0.4 * d.z.abs()), 0.0),
            "in the view",
        );
        near(got[2][i], d * 0.004 + 0.5, "from the camera");
        near(got[3][i], Vec3::splat(d.length() * 0.004 + 0.5), "the distance");
        near(got[4][i], Vec3::splat(d.z * 0.004 + 0.5), "the depth");
        near(got[5][i], d.normalize() * 0.5 + 0.5, "the line of sight");
        // The test looks straight at the surface, so the mirrored view is the way it faces.
        near(got[6][i], *n * 0.5 + 0.5, "the mirrored view");
        near(got[7][i], middle() * 0.004 + 0.5, "the middle");
        near(got[8][i], ((HI - LO) * 0.01 + 0.5).min(Vec3::ONE), "the size");
    }
}

fn faces() -> Vec<At> {
    let ways = [
        vec3(0.96, 0.2, 0.19),
        vec3(-0.96, 0.2, 0.19),
        vec3(0.2, 0.96, -0.19),
        vec3(0.2, -0.96, 0.19),
        vec3(0.2, 0.19, 0.96),
        vec3(-0.2, 0.19, -0.96),
    ];
    let at = |i: usize| vec3(i as f32 * 7.3 % 19.0 - 9.5, i as f32 * 4.1 % 13.0 - 6.4, i as f32 * 5.7 % 17.0 - 8.6);
    (0..30).map(|i| (middle() + at(i), ways[i % 6].normalize(), 0.01)).collect()
}

#[test]
fn a_projection_lays_a_picture_as_the_pictures_own_does() {
    let mut programs = vec![];
    for way in ["box", "flat", "cylinder", "sphere"] {
        for axis in AXES {
            let own =
                json!({"projection": way, "axis": axis, "repeat": "once", "blend": 0.0, "width": 31.0, "turn": 0.4});
            programs.push(color_of(json!([{"id": "k", "type": "picture", "params": own}]), "k"));
            // The picture's own projection no longer counts.
            let laid =
                json!({"projection": "decalPlus", "axis": "alongX", "repeat": "once", "width": 31.0, "turn": 0.4});
            let nodes = json!([
                {"id": "p", "type": "projection", "params": {"projection": way, "axis": axis}},
                {"id": "k", "type": "picture", "params": laid, "in": {"position": "p"}},
            ]);
            programs.push(color_of(nodes, "k"));
        }
    }
    let Some(got) = colors(&programs, &faces()) else { return };
    for (i, pair) in got.chunks_exact(2).enumerate() {
        let apart = pair[0].iter().zip(&pair[1]).filter(|(a, b)| a.distance(**b) > 1e-3).count();
        assert_eq!(apart, 0, "way {} axis {}", i / 3, AXES[i % 3]);
        assert!(pair[0].iter().any(|c| c.x > pair[0][0].x) || pair[0].iter().any(|c| c.x < pair[0][0].x), "{i} varies");
    }
}

#[test]
fn a_tilted_chip_leans_the_way_the_projections_face_lies() {
    let chips = |way: &str, axis: &str, turned: f32| {
        let nodes = json!([
            {"id": "p", "type": "projection", "params": {"projection": way, "axis": axis, "centerX": 0.0}},
            {"id": "m", "type": "mapping", "params": {"turnZ": turned}, "in": {"position": "p"}},
            {"id": "k", "type": "flakes", "params": {"scale": 3.0, "cover": 1.0, "tilt": 0.5}, "in": {"position": "m"}},
        ]);
        shown(nodes, "k:normal", 0.5)
    };
    for turned in [0.0, 0.7] {
        let programs =
            [chips("flat", "alongZ", turned), chips("flat", "alongX", turned), chips("fromView", "alongZ", turned)];
        let flat: Vec<(f32, f32)> =
            (0..12).map(|i| (i as f32 * 5.3 % 17.0 - 8.0, i as f32 * 3.7 % 19.0 - 9.0)).collect();
        let on = |face: fn(f32, f32) -> Vec3, n: Vec3| -> Vec<At> {
            flat.iter().map(|(x, y)| (middle() + face(*x, *y), n, 0.01)).collect()
        };
        let top = on(|x, y| vec3(x, y, 0.0), Vec3::Z);
        let side = on(|x, y| vec3(0.0, x, y), Vec3::X);
        let back = on(|x, y| vec3(0.0, -x, y), -Vec3::X);
        let front = on(|x, y| vec3(x, 0.0, y), -Vec3::Y);
        let Some(a) = colors(&programs[..1], &top) else { return };
        let b = colors(&programs[1..2], &side).unwrap();
        let c = colors(&programs[1..2], &back).unwrap();
        let d = colors(&programs[2..], &front).unwrap();
        let dir = |c: Vec3| c * 2.0 - 1.0;
        assert!(a[0].iter().any(|c| dir(*c).z < 0.99), "the chips tilt");
        for i in 0..flat.len() {
            let lean = dir(a[0][i]);
            near(dir(b[0][i]), Vec3::Y * lean.x + Vec3::Z * lean.y + Vec3::X * lean.z, "on +x");
            near(dir(c[0][i]), -Vec3::Y * lean.x + Vec3::Z * lean.y - Vec3::X * lean.z, "on -x");
            near(dir(d[0][i]), Vec3::X * lean.x + Vec3::Z * lean.y - Vec3::Y * lean.z, "from the view");
        }
    }
}

#[test]
fn a_projection_from_the_view_shows_a_picture_undistorted() {
    let nodes = json!([{"id": "p", "type": "projection", "params": {"projection": "fromView", "centerX": 4.0}}]);
    // Two points on one line of sight, and one at the depth of the projection's middle.
    let eye = vec3(110.0, -91.0, 32.0);
    let far = middle() + vec3(9.0, 12.0, -6.0);
    let places = [far, eye + (far - eye) * 0.8, middle() + vec3(9.0, 0.0, -6.0)].map(|p| (p, -Vec3::Y, 0.01));
    let Some(got) = colors(&[shown(nodes, "p", 0.02)], &places) else { return };
    near(got[0][0], got[0][1], "one line of sight");
    near(got[0][2], vec3(5.0, -6.0, 0.0) * 0.02 + 0.5, "in mm at the middle");
}

#[test]
fn the_places_are_ops_of_the_built_kernel() {
    for code in CODES {
        assert!(fundacad_tracer::GRAPH_WGSL.contains(&format!("case {code}u: {{")), "op {code}");
        assert!(code >= 60.0, "the tracer picks the kernel with coords.wgsl by it");
    }
    let g = json!([{"id": "p", "type": "projection"}, {"id": "k", "type": "noise", "in": {"position": "p"}}]);
    let p = color_of(g, "k");
    let codes: Vec<f32> = p.used()[1..].chunks_exact(2).map(|r| r[0][0]).collect();
    assert_eq!(
        codes,
        [PROJECT, PROJECT, super::super::vectors::AT, NOISE, OUT_BASE],
        "the place, its face, then both held"
    );
}

#[test]
fn a_surface_reads_how_near_the_closest_body_is_and_where() {
    let node = json!([{"id": "k", "type": "near", "params": {"reach": 8.0}}]);
    let programs = [
        color_of(node.clone(), "k"),
        shown(node.clone(), "k:distance", 0.05),
        shown(node, "k:toward", 0.5),
        // Another material of the body that looks less far.
        color_of(json!([{"id": "k", "type": "near", "params": {"reach": 4.0}}]), "k"),
    ];
    let mesh = |lo: Vec3, hi: Vec3| {
        let b = crate::viewport::scene::tests::block(lo, hi, "f1");
        let m = crate::viewport::trace::feed::mesh_of(&b, &[]);
        near::Surface::new(&m.positions, &m.indices).unwrap()
    };
    // A block 2 mm above the top.
    let (own, above) = (mesh(LO, HI), mesh(vec3(90.0, -7.0, 45.0), vec3(110.0, 25.0, 60.0)));
    let grid = Grid::new(near::field(&own, &[&above], 8.0, 600, &|| false).unwrap());
    let by = vec3(3.0, -5.0, 1.0);
    let at = [vec3(100.0, 9.0, 43.0), vec3(113.0, 9.0, 43.0), vec3(128.0, 9.0, 43.0), vec3(100.0, 9.0, 21.0)];
    let places: Vec<At> = at.map(|p| (p + by, Vec3::Z, 0.01)).into();
    let Some(got) = colors_near(&programs, &places, Some((&grid, by))) else { return };
    let close = |got: Vec3, want: Vec3, what: &str| assert!((got - want).abs().max_element() < 0.04, "{what}: {got}");
    let side = vec3(-3.0, 0.0, 2.0);
    for (i, (d, way)) in [(2.0, Vec3::Z), (side.length(), side.normalize()), (8.0, Vec3::ZERO), (8.0, Vec3::ZERO)]
        .into_iter()
        .enumerate()
    {
        close(got[0][i], Vec3::splat(1.0 - d / 8.0), "closeness");
        close(got[1][i], Vec3::splat(d * 0.05 + 0.5), "distance");
        close(got[2][i], way * 0.5 + 0.5, "the way there");
        close(got[3][i], Vec3::splat((1.0 - d / 4.0).max(0.0)), "closeness of the shorter look");
    }
    let alone = colors(&programs, &places).unwrap();
    assert!(alone[0].iter().all(|c| *c == Vec3::ZERO), "nothing is near without a grid");
    near(alone[1][0], Vec3::splat(0.9), "the farthest it looks");
}
