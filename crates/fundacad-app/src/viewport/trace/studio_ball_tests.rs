use super::rooms::linear;
use super::studio_ball::*;
use fundacad_tracer::{LampKind, PageMaterial};
use std::collections::HashMap;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

/// Whether quad `q` of the sweep lies flat on the floor; the bend's first quad starts there but rises.
fn is_floor(m: &fundacad_tracer::Mesh, q: usize) -> bool {
    (q * 4..q * 4 + 4).all(|v| m.normals[v] == [0.0, 0.0, 1.0] && m.positions[v][2] == 0.0)
}

#[test]
fn the_floor_cells_alternate_their_two_colours_on_every_neighbour() {
    let m = sweep();
    let colors = m.colors.as_ref().unwrap();
    let mut cells: HashMap<(i32, i32), [f32; 3]> = HashMap::new();
    for q in 0..m.positions.len() / 4 {
        let v = q * 4;
        if is_floor(&m, q) {
            let p = m.positions[v];
            cells.insert(((p[0] / CELL).round() as i32, (p[1] / CELL).round() as i32), colors[v]);
        }
    }
    assert_eq!(cells.len(), 24 * 17);
    let (light, dark) = (linear(LIGHT_CELL), linear(DARK_CELL));
    let mut pairs = 0;
    for (&(i, j), &c) in &cells {
        assert!(c == light || c == dark);
        for n in [(i + 1, j), (i, j + 1)] {
            if let Some(&o) = cells.get(&n) {
                assert_ne!(c, o, "cells {:?} and {:?}", (i, j), n);
                pairs += 1;
            }
        }
    }
    assert_eq!(pairs, 23 * 17 + 24 * 16);
}

#[test]
fn no_triangle_of_the_sweep_blends_two_colours() {
    let m = sweep();
    let colors = m.colors.as_ref().unwrap();
    assert_eq!(colors.len(), m.positions.len());
    for t in m.indices.chunks_exact(3) {
        let c = colors[t[0] as usize];
        assert_eq!([colors[t[1] as usize], colors[t[2] as usize]], [c, c]);
    }
    let mut used = vec![0; m.positions.len()];
    m.indices.iter().for_each(|&i| used[i as usize] += 1);
    assert!(used.iter().all(|&n| n == 2 || n == 1), "every vertex belongs to one quad");
}

#[test]
fn the_bend_and_wall_face_the_camera() {
    let m = sweep();
    let eye = camera().eye;
    let mut wall = 0;
    for q in (0..m.positions.len() / 4).filter(|&q| !is_floor(&m, q)) {
        for v in q * 4..q * 4 + 4 {
            let (p, n) = (m.positions[v], m.normals[v]);
            assert!(near(len(n), 1.0));
            assert!(dot(n, sub(eye, p)) > 0.0, "{p:?} faces away");
        }
        wall += 1;
    }
    assert_eq!(wall, 17);
    let top = m.positions.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
    assert_eq!(top, WALL_TOP);
}

#[test]
fn the_ball_rests_on_the_floor() {
    let lowest = ball().positions.iter().map(|p| p[2] + CENTRE[2]).fold(f32::MAX, f32::min);
    assert!(near(lowest, 0.0), "{lowest}");
    let widest = ball().positions.iter().map(|p| len(*p)).fold(0.0, f32::max);
    assert!(near(widest, RADIUS));
}

#[test]
fn the_camera_frames_the_ball_from_slightly_above() {
    let c = camera();
    assert_eq!(c.target, CENTRE);
    let to_eye = sub(c.eye, c.target);
    assert!(near(len(to_eye), DISTANCE));
    let above = (to_eye[2] / len(to_eye)).asin().to_degrees();
    assert!(near(above, ELEVATION_DEG), "{above}");
    let seen = (RADIUS / DISTANCE).asin().tan() / (c.fov.to_radians() / 2.0).tan();
    let of_side = seen / 2.0;
    assert!((0.30..=0.45).contains(&of_side), "ball radius {of_side} of the frame side");
}

#[test]
fn three_area_lamps_aim_at_the_ball_with_key_brighter_than_rim_brighter_than_fill() {
    let [key, fill, rim] = lamps();
    for l in [key, fill, rim] {
        assert_eq!(l.kind, LampKind::Area);
        let to = sub(CENTRE, l.position);
        let along = dot(to, l.direction);
        assert!(near(along, len(to)), "{l:?} misses the ball centre");
        assert!(near(dot(l.direction, l.tangent), 0.0));
        assert!(l.size[0] > 0.0 && l.size[1] > 0.0);
    }
    assert!(key.power > rim.power && rim.power > fill.power);
    assert!(key.position[0] < 0.0 && fill.position[0] > 0.0 && rim.position[1] > CENTRE[1]);
    let look = look();
    assert_eq!(look.lamps.as_slice(), &lamps()[..]);
    assert_eq!(look.light_list().as_slice().len(), 0, "the default sun stays off");
    assert_eq!(look.env_intensity, ENV_INTENSITY);
}

#[test]
fn the_material_reaches_the_ball_unchanged() {
    let m = PageMaterial {
        color: Some(linear(0x3a7f2c)),
        roughness: Some(0.37),
        metalness: Some(0.2),
        transmission: Some(0.6),
        ior: Some(1.47),
        ..PageMaterial::default()
    };
    let b = bodies(m.clone());
    let ids: Vec<&str> = b.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["studio-ball", "studio-sweep"]);
    assert_eq!(b[0].materials, vec![m]);
    assert_eq!(b[1].materials, vec![floor_material()]);
    assert_eq!(&b[0].matrix[12..15], &CENTRE);
    assert_eq!(&b[1].matrix[12..15], &[0.0; 3]);
    let other = bodies(PageMaterial { roughness: Some(0.38), ..PageMaterial::default() });
    assert_ne!(other[0], b[0]);
    assert_eq!(other[1], b[1], "the sweep is the same for every material");
}

#[test]
fn the_render_is_version_four_at_160_px_and_256_samples() {
    assert_eq!((RENDER_VERSION, SIDE, SAMPLES), (4, 160, 256));
}

#[test]
fn a_material_that_reads_edges_is_shown_on_the_box_and_any_other_on_the_ball() {
    let plain = PageMaterial {
        graph: vec![[1.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0], [3.0, 2.0, 0.5, 0.0]],
        ..Default::default()
    };
    let worn = PageMaterial {
        graph: vec![[1.0, 0.0, 0.0, 0.0], [40.0, 0.0, 0.0, 0.0], [1.5, 0.5, 0.0, 1.0]],
        ..Default::default()
    };
    assert_eq!(bodies(plain)[0].key, "studio-ball");
    assert_eq!(bodies(worn)[0].key, "studio-box");
}

#[test]
fn the_soft_box_is_closed_faces_out_and_has_its_rounds_for_edges() {
    let half = [7.0, 5.0, 3.0];
    let m = soft_box(half, 0.75);
    assert_eq!(m.faces.len(), m.indices.len() / 3);
    let mut volume = 0.0;
    for t in m.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
        let (u, v) = (sub(b, a), sub(c, a));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        assert!(dot(n, m.normals[t[0] as usize]) > 0.0, "{a:?} {b:?} {c:?}");
        volume += dot(a, n) / 6.0;
    }
    assert!((volume - 8.0 * 7.0 * 5.0 * 3.0 + 20.0).abs() < 20.0, "{volume}");
    for k in 0..3 {
        assert!(near(m.positions.iter().fold(0.0f32, |s, p| s.max(p[k])), half[k]));
    }
    let [outer, inner] = fundacad_tracer::wear::stretches(&m);
    let long = |s: &&fundacad_tracer::wear::Stretch| s.a.distance(s.b) > 1.0;
    assert_eq!(outer.iter().filter(long).count(), 12, "{outer:?}");
    assert!(inner.is_empty() && outer.iter().all(|s| near(s.radius, 0.75)));
}

#[test]
#[ignore = "needs a GPU"]
fn the_turned_box_wears_like_the_same_box_built_turned() {
    use fundacad_tracer::Tracer;
    let f = crate::viewport::material::finish_of(&serde_json::json!({"id": "m", "color": "#2f5f8f", "metalness": 0,
        "roughness": 0.45, "wearAmount": 1.0, "wearWidth": 1.5, "wearBreakup": 0}))
    .unwrap();
    let worn = super::feed::page_material(Some(&f));
    let bare = PageMaterial { graph: vec![], ..worn.clone() };
    let draw = |m: &PageMaterial, built: bool| {
        let mut t = Tracer::new(Default::default()).expect("a tracer");
        stage(&mut t, worn.clone(), (160, 160));
        let mut list = bodies(worn.clone());
        list[0].materials = vec![m.clone()];
        let place = list[0].matrix;
        if built {
            list[0].key = "built".into();
            list[0].matrix = list[1].matrix;
        }
        for key in t.set_bodies(list) {
            assert_eq!(key, "built");
            let mut mesh = soft_box([7.6; 3], 0.8);
            let turn = |p: [f32; 3], w: f32| {
                [0, 1, 2].map(|k| place[k] * p[0] + place[4 + k] * p[1] + place[8 + k] * p[2] + place[12 + k] * w)
            };
            mesh.positions.iter_mut().for_each(|p| *p = turn(*p, 1.0));
            mesh.normals.iter_mut().for_each(|n| *n = turn(*n, 0.0));
            t.add_mesh(&key, mesh);
        }
        t.apply();
        for _ in 0..4 {
            t.render_samples(64);
        }
        t.resolve()
    };
    let differ = |a: &[u8], b: &[u8]| {
        a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 24)).count()
    };
    let (turned, built, plain) = (draw(&worn, false), draw(&worn, true), draw(&bare, false));
    let (off, wears) = (differ(&turned, &built), differ(&turned, &plain));
    println!("{off} pixels differ, {wears} wear");
    assert!(wears > 500 && off * 50 < wears, "{off} of {wears}");
}
