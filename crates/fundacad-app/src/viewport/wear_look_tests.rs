//! Worn edges in Realtime beside the path traced picture of the same body, and what they cost.

use super::*;

/// A solid pulled up from a closed outline seen from `eye`, every stretch of it a face with its two end normals.
fn pulled(id: &str, outline: &[([f32; 2], [f32; 2], u32)], eye: [f32; 2], high: f32) -> Body {
    let (mut p, mut n, mut ix, mut faces) = (vec![], vec![], vec![], vec![]);
    let mut tri = |c: [(Vec3, Vec3); 3], face: u32| {
        if (c[1].0 - c[0].0).cross(c[2].0 - c[0].0).length() > 1e-6 {
            for (at, normal) in c {
                ix.push(p.len() as u32);
                p.push(at);
                n.push(normal);
            }
            faces.push(face);
        }
    };
    let last = outline.iter().map(|o| o.2).max().unwrap();
    for (i, (a, na, face)) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()].0;
        let d = [b[0] - a[0], b[1] - a[1]];
        let flat = Vec3::new(d[1], -d[0], 0.0).normalize();
        // A flat stretch has no normal of its own.
        let (n0, n1) = if *na == [0.0; 2] {
            (flat, flat)
        } else {
            let after = outline[(i + 1) % outline.len()].1;
            (Vec3::new(na[0], na[1], 0.0), Vec3::new(after[0], after[1], 0.0))
        };
        let at = |q: [f32; 2], z: f32| Vec3::new(q[0], q[1], z);
        tri([(at(*a, 0.0), n0), (at(b, 0.0), n1), (at(b, high), n1)], *face);
        tri([(at(*a, 0.0), n0), (at(b, high), n1), (at(*a, high), n0)], *face);
        tri([at(eye, high), at(*a, high), at(b, high)].map(|q| (q, Vec3::Z)), last + 1);
        tri([at(eye, 0.0), at(b, 0.0), at(*a, 0.0)].map(|q| (q, -Vec3::Z)), last + 2);
    }
    Body { face_ids: faces, ..body(id, p, n, ix) }
}

fn sharp(points: &[[f32; 2]]) -> Vec<([f32; 2], [f32; 2], u32)> {
    points.iter().enumerate().map(|(i, p)| (*p, [0.0; 2], i as u32)).collect()
}

fn bracket() -> Body {
    let points = [[-20.0, -15.0], [40.0, -15.0], [40.0, -3.0], [-8.0, -3.0], [-8.0, 35.0], [-20.0, 35.0]];
    pulled("bracket", &sharp(&points), [-8.0, -3.0], 30.0)
}

fn gear(teeth: usize, size: f32) -> Body {
    let points: Vec<_> = (0..teeth * 4)
        .map(|i| {
            let r = if i % 4 < 2 { size - 6.0 } else { size };
            let (s, c) = ((i as f32 + 0.3) / (teeth * 4) as f32 * std::f32::consts::TAU).sin_cos();
            [5.0 + r * c, -4.0 + r * s]
        })
        .collect();
    pulled("gear", &sharp(&points), [5.0, -4.0], 14.0)
}

fn soft_box(round: f32) -> Body {
    let m = crate::viewport::trace::studio_ball::soft_box([22.0, 16.0, 11.0], round);
    let at = Vec3::new(9.0, -6.0, 11.0);
    let p = m.positions.iter().map(|p| Vec3::from(*p) + at).collect();
    let faces = m.faces.clone();
    Body { face_ids: faces, ..body("box", p, m.normals.iter().map(|n| Vec3::from(*n)).collect(), m.indices) }
}

pub(super) fn finish(m: serde_json::Value) -> Finish {
    material::finish_of(&m).unwrap()
}

fn painted() -> Finish {
    finish(serde_json::json!({"id": "m", "color": "#2f5f8f", "metalness": 0, "roughness": 0.45,
        "wearAmount": 0.6, "wearWidth": 1.5, "dirtAmount": 0.6}))
}

/// A material with one noise in its graph, what wear is measured against.
fn noisy() -> Finish {
    finish(serde_json::json!({"id": "m", "color": "#2f5f8f", "surfaceGraph": {"nodes": [
        {"id": "n", "type": "noise", "params": {"scale": 3}},
        {"id": "b", "type": "principled", "in": {"roughness": "n"}},
        {"id": "o", "type": "output", "in": {"surface": "b"}}], "output": "o"}}))
}

fn occluded() -> Finish {
    finish(serde_json::json!({"id": "m", "color": "#808080", "metalness": 0, "roughness": 0.6, "surfaceGraph": {
        "nodes": [{"id": "a", "type": "occlusion", "params": {"reach": 8}},
            {"id": "r", "type": "colorramp", "in": {"t": "a"}, "params": {"stops": "0:#d0d0d0;1:#8a2010"}},
            {"id": "b", "type": "principled", "in": {"baseColor": "r"}},
            {"id": "o", "type": "output", "in": {"surface": "b"}}], "output": "o"}}))
}

fn one(name: &str, b: Body, f: Finish, aspect: f32) -> Case {
    let bodies = vec![(Arc::new(b), f)];
    let cam = framed(&bodies, aspect);
    Case { name: name.into(), bodies, cam, back: LIGHT, room: Room::Softbox, behind: false }
}

fn with_graphs(c: &Case) -> Overlay {
    Overlay { graphs: c.bodies.iter().map(|(_, f)| f.graph.clone()).collect(), ..overlay(c, Refraction::Full) }
}

/// The Realtime picture once the room and the edges are there.
fn shown((r, scene): (&mut Renderer, &mut Scene), c: &Case, (w, h): (u32, u32)) -> Vec<u8> {
    drawn((r, scene), c, (w, h), Refraction::Full);
    let px = size(DevicePixels(w as i32), DevicePixels(h as i32));
    let got = r.picture(scene, &c.cam, &with_graphs(c), px);
    assert!(!r.uploading(), "a picture reads the edges itself");
    got.read().expect("a picture")
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn filament_inclusions_line_up_in_both_renderers() {
    set_sketch_flat(true);
    let at = (840, 640);
    let (mut r, mut scene) = (renderer(), Scene::default());
    for id in ["pla-glitter-gold", "pla-speckled"] {
        let row = fundacad_core::material_library::built_in(id).unwrap();
        let c = one(id, soft_box(4.0), finish(row.clone()), at.0 as f32 / at.1 as f32);
        let real = shown((&mut r, &mut scene), &c, at);
        let path = traced(&c, at, 256);
        keep(&format!("mat-layers-{id}-realtime"), &real, at);
        keep(&format!("mat-layers-{id}-traced"), &path, at);
        let spot = |p: &[u8]| match id {
            "pla-glitter-gold" => p[0].saturating_sub(p[2]) > 25,
            _ => p[0] < 165 && p[1] < 165 && p[2] < 165,
        };
        let mut both = 0;
        let mut either = 0;
        for (a, b) in real.chunks_exact(4).zip(path.chunks_exact(4)) {
            both += usize::from(spot(a) && spot(b));
            either += usize::from(spot(a) || spot(b));
        }
        println!("{id}: {both} of {either} pixels in common");
        assert!(both > 1000 && both * 2 > either, "{id}: {both} of {either}");
    }
    set_sketch_flat(false);
}

fn worn_cases(aspect: f32) -> Vec<Case> {
    vec![
        one("bracket", bracket(), painted(), aspect),
        one("gear", gear(14, 30.0), painted(), aspect),
        one("fine", gear(416, 30.0), painted(), aspect),
        one("box", soft_box(1.0), painted(), aspect),
        one("occlusion", bracket(), occluded(), aspect),
    ]
}

/// The mean of the picture's change against the same body without wear, per 20 pixel tile.
fn change(px: &[u8], plain: &[u8], (w, h): (u32, u32)) -> Vec<f32> {
    let (w, h, t) = (w as usize, h as usize, 20);
    let mut out = vec![0.0; (w / t) * (h / t)];
    for y in 0..h / t * t {
        for x in 0..w / t * t {
            let i = (y * w + x) * 4;
            let d: f32 = (0..3).map(|c| f32::from(px[i + c]) - f32::from(plain[i + c])).sum();
            out[y / t * (w / t) + x / t] += d / (3 * t * t) as f32;
        }
    }
    out
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn wear_and_occlusion_lie_where_the_tracer_puts_them() {
    set_sketch_flat(true);
    let at = (900, 540);
    let mut r = renderer();
    let mut scene = Scene::default();
    for c in worn_cases(at.0 as f32 / at.1 as f32) {
        let mut bare = one(&c.name, (*c.bodies[0].0).clone(), c.bodies[0].1.clone(), 1.0);
        bare.cam = c.cam.clone();
        bare.bodies[0].1.graph = Default::default();
        let mut both = |c: &Case| (shown((&mut r, &mut scene), c, at), traced(c, at, 256));
        let ((worn, worn_pt), (plain, plain_pt)) = (both(&c), both(&bare));
        keep(&format!("{}-realtime", c.name), &worn, at);
        keep(&format!("{}-traced", c.name), &worn_pt, at);
        let (a, b) = (change(&worn, &plain, at), change(&worn_pt, &plain_pt, at));
        let most = b.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(most > 8.0, "{}: the tracer shows {most}", c.name);
        let (dot, aa, bb) =
            a.iter().zip(&b).fold((0.0, 0.0, 0.0), |(d, x, y), (a, b)| (d + a * b, x + a * a, y + b * b));
        let alike = dot / (aa * bb).sqrt();
        println!("{}: alike {alike:.3}, strength {:.2}", c.name, (aa / bb).sqrt());
        assert!(alike > 0.85, "{}: {alike}", c.name);
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU"]
fn a_fillet_up_to_about_the_width_wears_at_any_amount() {
    set_sketch_flat(true);
    let at = (900, 540);
    let mut r = renderer();
    let mut scene = Scene::default();
    let cases =
        [(0.8, 0.5, true), (0.8, 1.0, true), (1.0, 0.3, true), (1.0, 1.0, true), (1.5, 0.5, false), (3.0, 1.0, false)];
    for (round, amount, wears) in cases {
        let f = finish(serde_json::json!({"id": "m", "color": "#2f5f8f", "metalness": 0, "roughness": 0.45,
            "wearAmount": amount, "wearWidth": 1.0}));
        let c = one("fillet", soft_box(round), f.clone(), at.0 as f32 / at.1 as f32);
        let mut bare = one("fillet", soft_box(round), Finish { graph: Default::default(), ..f }, 1.0);
        bare.cam = c.cam.clone();
        let (a, z) = (shown((&mut r, &mut scene), &c, at), shown((&mut r, &mut scene), &bare, at));
        let n = a.chunks(4).zip(z.chunks(4)).filter(|(a, z)| (0..3).any(|k| a[k].abs_diff(z[k]) > 8)).count();
        println!("radius {round}, amount {amount}: {n} pixels changed");
        assert!(if wears { n > 5000 } else { n == 0 }, "radius {round}, amount {amount}: {n} pixels changed");
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU"]
fn cells_and_the_tree_give_one_picture() {
    set_sketch_flat(true);
    let at = (900, 540);
    let (mut tree, mut cells, mut scene) = (renderer(), renderer(), Scene::default());
    cells.edge_rows.cells_now = true;
    let aspect = at.0 as f32 / at.1 as f32;
    let mut cases = worn_cases(aspect);
    cases.push(one("fine gear", gear(104, 30.0), painted(), aspect));
    cases.push(one("occluded", bracket(), occluded(), aspect));
    for c in cases {
        let (a, b) = (shown((&mut tree, &mut scene), &c, at), shown((&mut cells, &mut scene), &c, at));
        let off = a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 3).count();
        println!("{}: {off} of {} values differ", c.name, a.len());
        assert!(off < a.len() / 2000, "{}: {off} values differ", c.name);
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn the_map_shows_the_wear_the_bodies_work_out_themselves() {
    set_sketch_flat(true);
    let at = (900, 540);
    let (mut map, mut own, mut scene) = (renderer(), renderer(), Scene::default());
    let aspect = at.0 as f32 / at.1 as f32;
    let mut cases = worn_cases(aspect);
    let mut bumpy = painted();
    bumpy.graph = finish(serde_json::json!({"id": "m", "color": "#2f5f8f", "wearAmount": 0.6, "wearWidth": 1.5,
        "surfaceGraph": {"nodes": [{"id": "n", "type": "noise", "params": {"scale": 3}},
            {"id": "u", "type": "bump", "in": {"height": "n"}, "params": {"strength": 1, "distance": 1}},
            {"id": "b", "type": "principled", "in": {"normal": "u", "roughness": "n"}},
            {"id": "o", "type": "output", "in": {"surface": "b"}}], "output": "o"}}))
    .graph;
    cases.push(one("bumpy", bracket(), bumpy, aspect));
    let mut two = one("beside a plain body", bracket(), painted(), aspect);
    two.bodies.push((Arc::new(gear(14, 26.0)), finish(serde_json::json!({"id": "p", "color": "#c03010"}))));
    cases.push(two);
    for c in cases {
        let a = shown((&mut map, &mut scene), &c, at);
        shown((&mut own, &mut scene), &c, at);
        own.studio.as_mut().expect("a studio").wear_map_mut().off = true;
        let b = shown((&mut own, &mut scene), &c, at);
        keep(&format!("map-{}", c.name), &a, at);
        keep(&format!("own-{}", c.name), &b, at);
        let off = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 6)).count();
        let tile = change(&a, &b, at).into_iter().fold(0.0f32, |m, d| m.max(d.abs()));
        println!("{}: {off} pixels differ, the most a tile does is {tile:.2}", c.name);
        assert!(off < a.len() / 4 / 200 && tile < 2.0, "{}: {off} pixels, {tile}", c.name);
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU"]
fn the_wear_timing() {
    set_sketch_flat(true);
    let at = (3700, 2200);
    let (mut r, clock) = timed_renderer();
    r.edge_rows.cells_now = true;
    let clock = clock.expect("timestamps");
    let mut scene = Scene::default();
    let px = size(DevicePixels(at.0), DevicePixels(at.1));
    for (name, teeth, size) in
        [("gear of 14 teeth", 14, 30.0), ("wide gear of 416 teeth", 416, 400.0), ("small gear of 416 teeth", 416, 30.0)]
    {
        let c = one(name, gear(teeth, size), painted(), at.0 as f32 / at.1 as f32);
        shown((&mut r, &mut scene), &c, (at.0 as u32, at.1 as u32));
        let [outer, inner] = fundacad_tracer::wear::stretches(&feed::mesh_of(&c.bodies[0].0, &[]));
        let began = std::time::Instant::now();
        let rows = fundacad_tracer::wear::field(&feed::mesh_of(&c.bodies[0].0, &[])).len();
        let read = began.elapsed().as_secs_f32() * 1e3;
        let mut ms = |f: Finish, off: bool| {
            r.studio.as_mut().expect("a studio").wear_map_mut().off = off;
            let mut look = overlay(&c, Refraction::Full);
            look.materials = vec![material::gpu(Some(&f))];
            look.graphs = vec![f.graph];
            let mut one = || {
                clock.ms(|| {
                    r.picture(&scene, &c.cam, &look, px);
                })
            };
            let mut all: Vec<f64> = (0..24).map(|_| one()).skip(4).collect();
            all.sort_by(f64::total_cmp);
            let frames = f64::from(crate::viewport::jitter::FRAMES);
            crate::viewport::pass_time::start(&clock.device, &clock.queue);
            r.picture(&scene, &c.cam, &look, px);
            for (part, ms) in crate::viewport::pass_time::take(&clock.device, &clock.queue) {
                println!("    {:6.2}  {part}", ms / frames);
            }
            all[all.len() / 4] / frames
        };
        let plain = ms(Finish { graph: Default::default(), ..painted() }, false);
        let (noise, worn, own) = (ms(noisy(), false), ms(painted(), false), ms(painted(), true));
        println!(
            "{name}: {} edges, {rows} rows {} KB read in {read:.1} ms, frame {plain:.2} ms plain, a noise +{:.2}, wear +{:.2}, without the map +{:.2}",
            outer.len() + inner.len(),
            rows * 16 / 1024,
            noise - plain,
            worn - plain,
            own - plain
        );
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn dirt_stays_off_the_open_face_an_inner_corner_ends_at() {
    set_sketch_flat(true);
    let at = (900, 540);
    let mut r = renderer();
    let mut scene = Scene::default();
    let dirt = serde_json::json!({"id": "m", "color": "#d0d0d0", "metalness": 0, "roughness": 0.6,
        "dirtAmount": 1.0, "dirtColor": "#801000", "wearWidth": 6.0, "wearBreakup": 0.0});
    let mut occluded = occluded();
    occluded.base_color = 0xd0d0d0;
    for (name, f) in [("dirt", finish(dirt)), ("occlusion", occluded)] {
        let c = one(name, bracket(), f, at.0 as f32 / at.1 as f32);
        let [real, traced] = [shown((&mut r, &mut scene), &c, at), traced(&c, at, 256)];
        keep(&format!("{name}-top-realtime"), &real, at);
        keep(&format!("{name}-top-traced"), &traced, at);
        let pixel = |px: &[u8], p: Vec3| {
            let q = (c.cam.projection(at.0 as f32 / at.1 as f32) * c.cam.view()).project_point3(p);
            let (x, y) = ((q.x * 0.5 + 0.5) * at.0 as f32, (0.5 - q.y * 0.5) * at.1 as f32);
            let i = (y as usize * at.0 as usize + x as usize) * 4;
            [px[i], px[i + 1], px[i + 2]].map(f32::from)
        };
        // On the top face beside the inner corner at (-8, -3), clear of every edge, and far from all of them.
        let (near, far) = (Vec3::new(-10.0, -5.0, 30.0), Vec3::new(-14.0, -9.0, 30.0));
        for (who, px) in [("Realtime", &real), ("Path traced", &traced)] {
            let (a, b) = (pixel(px, near), pixel(px, far));
            println!("{name}, {who}: {a:?} beside the corner, {b:?} away from it");
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 14.0), "{name}, {who}: {a:?} for {b:?}");
        }
    }
    set_sketch_flat(false);
}
