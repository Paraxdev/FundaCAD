//! The feature scenes: each looks like a picture and leans on a set of tracer features, so a broken one shows.

use super::*;
use fundacad_tracer::{Group, Up};

// ---- mesh helpers ----

fn xlate(mut m: Mesh, t: V3) -> Mesh {
    for p in &mut m.positions {
        *p = add(*p, t);
    }
    m
}

/// Turned `deg` about +Z.
fn turn(mut m: Mesh, deg: f32) -> Mesh {
    let (s, c) = deg.to_radians().sin_cos();
    let r = |v: V3| [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]];
    for p in m.positions.iter_mut().chain(m.normals.iter_mut()) {
        *p = r(*p);
    }
    m
}

/// Every triangle on its own vertices with its face normal, for cut facets.
fn flat(m: &Mesh) -> Mesh {
    let mut o = Mesh::default();
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]);
        let n = norm(cross(sub(b, a), sub(c, a)));
        let base = o.positions.len() as u32;
        o.positions.extend([a, b, c]);
        o.normals.extend([n; 3]);
        o.indices.extend([base, base + 1, base + 2]);
    }
    o
}

fn merge(parts: Vec<Mesh>) -> Mesh {
    let mut m = Mesh::default();
    let coloured = parts.iter().any(|p| p.colors.is_some());
    let mut cols = vec![];
    for p in parts {
        if coloured {
            cols.extend(p.colors.clone().unwrap_or_else(|| vec![[1.0; 3]; p.positions.len()]));
        }
        append(&mut m, p);
    }
    if coloured {
        m.colors = Some(cols);
    }
    m
}

fn paint(mut m: Mesh, c: V3) -> Mesh {
    m.colors = Some(vec![c; m.positions.len()]);
    m
}

fn cylinder(r: f32, h: f32, seg: u32) -> Mesh {
    lathe(&[[0.0, 0.0], [r, 0.0], [r, h], [0.0, h]], seg, 30.0)
}

/// A box from `lo` to `hi`.
fn slab(lo: V3, hi: V3) -> Mesh {
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    xlate(cuboid([(hi[0] - lo[0]) / 2.0, (hi[1] - lo[1]) / 2.0, (hi[2] - lo[2]) / 2.0]), c)
}

/// An `nx` by `ny` grid of `cell` sized squares at z 0 centred on the origin, each square one colour.
fn tiles(nx: i32, ny: i32, cell: f32, f: impl Fn(i32, i32) -> V3) -> Mesh {
    let mut m = Mesh::default();
    let mut cols = vec![];
    for i in 0..nx {
        for j in 0..ny {
            let x0 = (i as f32 - nx as f32 / 2.0) * cell;
            let y0 = (j as f32 - ny as f32 / 2.0) * cell;
            let b = m.positions.len() as u32;
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                m.positions.push([x0 + dx * cell, y0 + dy * cell, 0.0]);
                m.normals.push([0.0, 0.0, 1.0]);
                cols.push(f(i, j));
            }
            push_tri(&mut m, b, b + 1, b + 2);
            push_tri(&mut m, b, b + 2, b + 3);
        }
    }
    m.colors = Some(cols);
    m
}

/// A painted material: white base, the colour from the vertices.
fn painted(rough: f32) -> PageMaterial {
    PageMaterial { vertex_colors: true, ..mat(0xffffff, 0.0, rough) }
}

/// A tube of radius `r` along a closed curve, its frames carried along by parallel transport.
fn sweep(curve: impl Fn(f32) -> V3, n: u32, r: f32, sides: u32) -> Mesh {
    let pts: Vec<V3> = (0..n).map(|i| curve(TAU * i as f32 / n as f32)).collect();
    let nu = n as usize;
    let tang: Vec<V3> = (0..nu).map(|i| norm(sub(pts[(i + 1) % nu], pts[(i + nu - 1) % nu]))).collect();
    let mut nr = norm(cross(tang[0], [0.0, 0.0, 1.0]));
    let mut m = Mesh::default();
    for i in 0..nu {
        let t = tang[i];
        nr = norm(sub(nr, t.map(|x| x * dot(nr, t))));
        let bn = cross(t, nr);
        for j in 0..sides {
            let a = TAU * j as f32 / sides as f32;
            let d = add(nr.map(|x| x * a.cos()), bn.map(|x| x * a.sin()));
            m.positions.push(add(pts[i], d.map(|x| x * r)));
            m.normals.push(d);
        }
    }
    let at = |i: u32, j: u32| (i % n) * sides + j % sides;
    for i in 0..n {
        for j in 0..sides {
            push_tri(&mut m, at(i, j), at(i + 1, j), at(i + 1, j + 1));
            push_tri(&mut m, at(i, j), at(i + 1, j + 1), at(i, j + 1));
        }
    }
    orient(&mut m, |g| {
        // Nearest curve point, close enough from a coarse search for a tube this thin.
        *pts.iter().min_by(|a, b| dot(sub(**a, g), sub(**a, g)).total_cmp(&dot(sub(**b, g), sub(**b, g)))).unwrap()
    });
    m
}

fn hsv(h: f32, s: f32, v: f32) -> V3 {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    // Linear from an sRGB triple.
    [r + m, g + m, b + m].map(|v| v.powf(2.2))
}

fn sun(toward: V3, power: f32, angle: f32, color: V3) -> Lamp {
    Lamp { kind: LampKind::Sun, direction: norm(toward).map(|x| -x), power, angle, color, ..Default::default() }
}

fn point(pos: V3, radius: f32, power: f32, color: V3) -> Lamp {
    Lamp { kind: LampKind::Point, position: pos, radius, power, color, ..Default::default() }
}

/// A sky over a dim ground, brightest at the horizon, for scenes seen through a window.
fn sky() -> Environment {
    let (w, h) = (512, 256);
    Environment::from_rgb("showcase-sky", w, h, Up::Z, |c, r| {
        let d = fundacad_tracer::env::direction(Up::Z, (c as f32 + 0.5) / w as f32, (r as f32 + 0.5) / h as f32);
        let z = d[2];
        if z >= 0.0 {
            let k = z.powf(0.45);
            let hz = [1.15, 1.18, 1.2];
            let zen = [0.28, 0.48, 0.95];
            [0, 1, 2].map(|i| hz[i] + (zen[i] - hz[i]) * k)
        } else {
            let k = (-z).powf(0.5);
            [0.32 - 0.1 * k, 0.33 - 0.1 * k, 0.26 - 0.08 * k]
        }
    })
}

// ---- glass from above, and the render flags over the same set ----

/// Clear, tinted, rough, concave and dispersive glass standing on z 0.
fn glass_set(s: &mut Scene) {
    s.add("g_ball", sphere(40.0, 128, 64), at([-175.0, 70.0, 40.0]), glass(0.0, None));
    s.add(
        "g_tint",
        superq([30.0, 30.0, 30.0], 0.3, 0.3, 96, 48),
        at_r([-60.0, 95.0, 30.0], [0.0, 0.0, 25.0]),
        glass(0.0, Some((0x1f9e5a, 70.0))),
    );
    let can = [[0.0, 0.0], [34.0, 0.0], [35.0, 1.0], [35.0, 59.0], [34.0, 60.0], [0.0, 60.0]];
    s.add("g_rough", lathe(&can, 128, 30.0), at([65.0, 95.0, 0.0]), glass(0.3, Some((0xa8c8ff, 120.0))));
    let bowl = [
        [0.0, 0.0],
        [30.0, 0.0],
        [44.0, 8.0],
        [56.0, 24.0],
        [62.0, 42.0],
        [60.0, 44.0],
        [54.0, 28.0],
        [42.0, 14.0],
        [28.0, 8.0],
        [0.0, 7.0],
    ];
    s.add("g_bowl", lathe(&bowl, 160, 40.0), at([-160.0, -85.0, 0.0]), glass(0.0, Some((0xd8ecff, 300.0))));
    let mut lens = vec![[0.0, 0.0], [45.0, 0.0], [45.0, 14.0]];
    for i in 1..=16 {
        let r = 45.0 * (1.0 - i as f32 / 16.0);
        lens.push([r, 4.0 + 10.0 * (r / 45.0).powi(2)]);
    }
    s.add("g_lens", lathe(&lens, 160, 40.0), at([-30.0, -55.0, 0.0]), glass(0.0, None));
    s.add("g_ring", torus(34.0, 12.0, 128, 48), at([85.0, -75.0, 12.0]), glass(0.0, Some((0xe39a2e, 45.0))));
    let tri: Vec<[f32; 2]> = (0..3)
        .map(|i| {
            let a = PI / 2.0 + TAU * i as f32 / 3.0 + PI;
            [44.0 * a.cos(), 44.0 * a.sin() + 22.0]
        })
        .collect();
    let mut prism = glass(0.0, None);
    prism.ior = Some(1.7);
    prism.dispersion = Some(5.0);
    s.add("g_prism", ring_prism(&tri, &[], -55.0, 55.0), at_r([190.0, 70.0, 0.0], [90.0, 0.0, 30.0]), prism);
    let gem_prof = [[0.0, 0.0], [19.0, 0.0], [34.0, 9.5], [34.0, 11.5], [0.0, 40.0]];
    let mut gem = glass(0.0, None);
    gem.ior = Some(2.42);
    gem.dispersion = Some(2.0);
    s.add("g_gem", flat(&lathe(&gem_prof, 16, 0.0)), at_r([200.0, -60.0, 0.0], [0.0, 0.0, 10.0]), gem);
    if std::env::var_os("SHOW_FLUSH_GLASS").is_none() {
        // Note: glass resting flush on the floor shows the environment under it instead of the floor, so lift it a hair.
        for b in s.bodies.iter_mut().filter(|b| b.id.starts_with("g_")) {
            b.matrix[14] += 0.5;
        }
    }
}

fn glass_look(lamps: &[Lamp], env_k: f32, bg: V3) -> Look {
    let mut l = base_look(1.0, env_k, bg, lamps);
    l.bounces = 24;
    l.transmission_bounces = 20;
    l.glossy_bounces = 8;
    l.diffuse_bounces = 4;
    l.roulette_start = 6;
    l
}

pub fn glass_top() -> Scene {
    let mut s = Scene::new("Glass from above");
    let hues = [0xc8442f, 0xe0a030, 0x6aa84f, 0x3d85c6, 0x8e5bb5, 0xd06b9c];
    let floor = tiles(40, 40, 30.0, |i, j| {
        if (i + j) % 2 == 0 {
            srgb(0xe8e2d6)
        } else if j % 4 == 1 {
            srgb(hues[(i / 2).rem_euclid(6) as usize])
        } else {
            srgb(0x55524d)
        }
    });
    s.add("floor", floor, at([0.0; 3]), painted(0.6));
    glass_set(&mut s);
    s.camera = cam([0.0, -240.0, 620.0], [10.0, 5.0, 0.0], 40.0, None);
    let lamps = [sun([-0.45, -0.3, 0.84], 5.0, 1.0, [1.0, 0.95, 0.86])];
    s.look = glass_look(&lamps, 0.5, srgb(0x9fb4c8));
    s.look.exposure = 0.3;
    s.env = Some(rooms::environment(rooms::Room::Bright));
    s.crop = [0.75, 0.4];
    s
}

/// A plate of `nx` by `ny` squares in the XZ plane, facing -Y, its odd squares on material slot 1.
fn cutout_plate(w: f32, h: f32, nx: u32, ny: u32) -> Mesh {
    let mut m = Mesh::default();
    let (cw, chh) = (w / nx as f32, h / ny as f32);
    let add_cell = |m: &mut Mesh, i: u32, j: u32| {
        let (x0, z0) = (-w / 2.0 + i as f32 * cw, j as f32 * chh);
        let b = m.positions.len() as u32;
        for (dx, dz) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            m.positions.push([x0 + dx * cw, 0.0, z0 + dz * chh]);
            m.normals.push([0.0, -1.0, 0.0]);
        }
        push_tri(m, b, b + 2, b + 1);
        push_tri(m, b, b + 3, b + 2);
    };
    for odd in [false, true] {
        for i in 0..nx {
            for j in 0..ny {
                if ((i + j) % 2 == 1) == odd {
                    add_cell(&mut m, i, j);
                }
            }
        }
        if !odd {
            let n = m.indices.len() as u32;
            m.groups.push(Group { start: 0, count: n, slot: 0 });
        }
    }
    let n0 = m.groups[0].count;
    m.groups.push(Group { start: n0, count: m.indices.len() as u32 - n0, slot: 1 });
    m
}

pub fn flags() -> Scene {
    let mut s = Scene::new("Render flags");
    glass_set(&mut s);
    let red = mat(0xc0392b, 0.0, 0.35);
    s.add("shadow_on", sphere(26.0, 96, 48), at([-250.0, 200.0, 26.0]), red.clone());
    s.add("shadow_off", sphere(26.0, 96, 48), at([-185.0, 200.0, 26.0]), red).cast_shadow = false;
    s.add("holdout", superq([16.0, 16.0, 60.0], 0.2, 0.2, 64, 32), at([-25.0, 262.0, 60.0]), mat(0xf2c230, 0.0, 0.5))
        .holdout = true;
    s.add("hidden", torus(30.0, 9.0, 96, 32), at_r([140.0, 250.0, 48.0], [90.0, 0.0, 0.0]), mat(0xe2b13c, 1.0, 0.2))
        .camera = false;
    s.add("mirror", cuboid([95.0, 3.0, 70.0]), at([140.0, 330.0, 70.0]), mat(0xf4f4f4, 1.0, 0.02));
    s.add("chrome", sphere(24.0, 96, 48), at([235.0, 195.0, 24.0]), mat(0xe8e8e8, 1.0, 0.03));
    let mut plate_mats = vec![mat(0x2b6cb0, 0.0, 0.45), PageMaterial { opacity: Some(0.0), ..mat(0xffffff, 0.0, 0.5) }];
    let plate = s.add("cutout", cutout_plate(110.0, 100.0, 8, 7), at([10.0, 300.0, 0.0]), plate_mats.remove(0));
    plate.materials.extend(plate_mats);
    let mut ghost = mat(0x7fd0a0, 0.0, 0.3);
    ghost.opacity = Some(0.4);
    s.add("alpha", sphere(24.0, 96, 48), at([45.0, 200.0, 24.0]), ghost);
    s.add("pillar", cylinder(9.0, 130.0, 48), at([-290.0, 300.0, 0.0]), mat(0xd8d4cc, 0.0, 0.6));
    s.add("no_receive", cuboid([45.0, 40.0, 3.0]), at([-230.0, 345.0, 3.0]), mat(0xf0ede6, 0.0, 0.7)).receive_shadow =
        false;
    s.camera = cam([0.0, -500.0, 340.0], [-5.0, 140.0, 40.0], 35.0, None);
    let bg = srgb(0x5d7684);
    let lamps = [
        sun([-0.45, -0.3, 0.84], 5.0, 1.0, [1.0, 0.95, 0.86]),
        area([300.0, -300.0, 300.0], [0.0, 100.0, 0.0], 300.0, 300.0, 40.0, [0.9, 0.95, 1.0]),
    ];
    s.look = glass_look(&lamps, 0.5, bg);
    s.look.ground =
        Some(Ground { mode: GroundMode::Shadow, z: 0.0, centre: [0.0, 100.0], extent: 1200.0, albedo: 0.0 });
    s.env = Some(rooms::environment(rooms::Room::Studio));
    let (w, h) = (16, 9);
    for (p, text) in [
        ([-265.0, 200.0, 58.0], "SHADOW"),
        ([-150.0, 200.0, 26.0], "NO SHADOW"),
        ([-45.0, 262.0, 132.0], "HOLDOUT"),
        ([105.0, 330.0, 150.0], "CAMERA OFF, IN MIRROR"),
        ([20.0, 300.0, 112.0], "CUTOUT"),
        ([25.0, 200.0, 56.0], "ALPHA 0.4"),
        ([-230.0, 345.0, 3.0], "NO RECEIVE"),
    ] {
        s.label(s.project(p, w, h), text, 1);
    }
    s.label([0.02, 0.05], "SHADOW CATCHER GROUND, SET BACKGROUND", 1);
    s.crop = [0.5, 0.4];
    s
}

// ---- many lights ----

pub fn lights() -> Scene {
    let mut s = Scene::new("Many lights");
    let floor = tiles(14, 10, 100.0, |i, j| {
        let k = ((i * 7 + j * 3) % 5) as f32 * 0.03;
        if (i + j) % 2 == 0 {
            [0.16 + k, 0.09 + k * 0.6, 0.05]
        } else {
            [0.11 + k, 0.065 + k * 0.5, 0.04]
        }
    });
    s.add("floor", floor, at([0.0, 500.0, 0.0]), painted(0.22));
    let wall = mat(0xa8a49c, 0.0, 0.85);
    s.add("ceiling", slab([-720.0, -20.0, 520.0], [720.0, 1020.0, 540.0]), at([0.0; 3]), wall.clone());
    s.add("back", slab([-720.0, 1000.0, 0.0], [720.0, 1020.0, 540.0]), at([0.0; 3]), wall.clone());
    s.add("left", slab([-720.0, -20.0, 0.0], [-700.0, 1020.0, 540.0]), at([0.0; 3]), wall.clone());
    s.add("right", slab([700.0, -20.0, 0.0], [720.0, 1020.0, 540.0]), at([0.0; 3]), wall.clone());
    s.add("front", slab([-720.0, -20.0, 0.0], [720.0, 0.0, 540.0]), at([0.0; 3]), wall.clone());

    let cols =
        [[1.0, 0.55, 0.25], [1.0, 0.2, 0.25], [0.3, 1.0, 0.4], [0.25, 0.45, 1.0], [0.95, 0.3, 1.0], [0.3, 0.95, 1.0]];
    let mut lamps = vec![];
    // Hanging bulbs: a point lamp inside a glowing shell that casts no shadow and lights nothing itself.
    for (i, c) in cols.iter().enumerate() {
        let x = -500.0 + 200.0 * i as f32;
        let p = [x, 620.0, 380.0];
        lamps.push(point(p, 6.0, 45.0, *c));
        let mut shell = glow(0xffffff, 3.0);
        shell.emissive = Some(*c);
        shell.no_light = true;
        s.add(&format!("bulb{i}"), sphere(9.0, 32, 16), at(p), shell).cast_shadow = false;
        s.add(&format!("cord{i}"), cylinder(1.0, 130.0, 8), at([x, 620.0, 389.0]), mat(0x111111, 0.0, 0.5))
            .cast_shadow = false;
    }
    // Ceiling spots in a row, pools on the floor.
    for (i, c) in cols.iter().rev().enumerate() {
        let x = -500.0 + 200.0 * i as f32;
        lamps.push(spot([x, 300.0, 515.0], [x * 1.1, 330.0, 0.0], 34.0, 0.3, 3.0, 220.0, *c));
    }
    lamps.push(area([-695.0, 600.0, 260.0], [0.0, 600.0, 260.0], 300.0, 160.0, 120.0, [1.0, 0.75, 0.45]));
    lamps.push(area([695.0, 500.0, 260.0], [0.0, 500.0, 260.0], 300.0, 160.0, 120.0, [0.45, 0.7, 1.0]));
    lamps.push(area([0.0, 820.0, 515.0], [0.0, 820.0, 0.0], 500.0, 200.0, 140.0, [1.0, 0.97, 0.92]));
    lamps.push(area([0.0, 990.0, 40.0], [0.0, 900.0, 200.0], 1200.0, 40.0, 60.0, [1.0, 0.4, 0.7]));
    // Lamps 17 to 20: four spots on the frames, past the tracer's sixteen, so the frames stay unlit.
    for i in 0..4 {
        let x = -450.0 + 300.0 * i as f32;
        lamps.push(spot([x, 700.0, 515.0], [x, 1000.0, 320.0], 22.0, 0.1, 2.0, 400.0, [1.0, 1.0, 1.0]));
        s.add(&format!("frame{i}"), slab([x - 70.0, 990.0, 260.0], [x + 70.0, 1000.0, 380.0]), at([0.0; 3]), {
            mat(0xeeeeee, 0.0, 0.7)
        });
    }
    s.lamps_asked = lamps.len();
    // Emissive meshes, sampled from the emitter table beside the lamps.
    s.add("neon_ring", torus(70.0, 4.0, 160, 16), at_r([0.0, 985.0, 170.0], [90.0, 0.0, 0.0]), glow(0xff2a8a, 3.0));
    s.add("neon_bar", cylinder(4.0, 600.0, 16), at_r([-690.0, 200.0, 120.0], [-90.0, 0.0, 0.0]), glow(0x28d8ff, 3.0));
    s.add("orb", sphere(30.0, 64, 32), at([380.0, 420.0, 150.0]), glow(0xffc070, 1.5));
    s.add("orb_stand", cylinder(8.0, 120.0, 24), at([380.0, 420.0, 0.0]), mat(0x222222, 1.0, 0.3));
    for (i, x) in [-600.0f32, 600.0].into_iter().enumerate() {
        s.add(&format!("strip{i}"), slab([x - 6.0, 50.0, 510.0], [x + 6.0, 980.0, 518.0]), at([0.0; 3]), {
            glow(0xfff2dd, 0.4)
        });
    }
    let mut sign = glow(0x3dff6a, 3.0);
    sign.no_light = true;
    s.add("sign", torus(45.0, 4.0, 128, 16), at_r([695.0, 760.0, 260.0], [0.0, 90.0, 0.0]), sign);
    // Bodies to catch it all.
    s.add("chrome", sphere(55.0, 128, 64), at([-180.0, 520.0, 55.0]), mat(0xe8e8e8, 1.0, 0.04));
    s.add("black", sphere(45.0, 128, 64), at([60.0, 600.0, 45.0]), coat(mat(0x0d0d0f, 0.0, 0.3), 0.02));
    s.add("white", superq([50.0, 50.0, 70.0], 0.6, 0.4, 96, 48), at_r([-420.0, 500.0, 70.0], [0.0, 0.0, 30.0]), {
        mat(0xf2f0ea, 0.0, 0.6)
    });
    s.add(
        "glass_block",
        superq([40.0, 40.0, 40.0], 0.25, 0.25, 64, 32),
        at_r([230.0, 450.0, 40.0], [0.0, 0.0, 20.0]),
        glass(0.0, Some((0xd0e8ff, 150.0))),
    );
    s.add("plinth", slab([-60.0, 380.0, 0.0], [60.0, 440.0, 60.0]), at([-10.0, 0.0, 0.0]), mat(0x6a6460, 0.0, 0.5));
    s.camera = cam([0.0, 40.0, 240.0], [0.0, 800.0, 190.0], 72.0, None);
    s.look = base_look(0.03, 0.0, [0.0; 3], &lamps);
    s.look.bounces = 10;
    s.look.diffuse_bounces = 5;
    s.look.firefly = 6.0;
    s.look.firefly_direct = 40.0;
    let (w, h) = (16, 9);
    s.label(s.project([-570.0, 1000.0, 420.0], w, h), "LAMPS 17-20 LEFT OUT (16 MAX)", 1);
    s.label(s.project([690.0, 760.0, 330.0], w, h), "NO LIGHT", 1);
    s.crop = [0.5, 0.6];
    s
}

// ---- material sweeps ----

pub fn materials() -> Scene {
    let mut s = Scene::new("Material sweeps");
    let cols = 7;
    let (dx, dy, r) = (30.0, 30.0, 11.0);
    let rows: Vec<(&str, Box<dyn Fn(f32) -> PageMaterial>)> = vec![
        ("ROUGHNESS 0-1", Box::new(|t| mat(0xd06a2a, 0.0, t))),
        ("METAL ROUGHNESS 0-1", Box::new(|t| mat(0xffc56b, 1.0, t))),
        ("METALNESS 0-1", Box::new(|t| mat(0xd9825b, t, 0.25))),
        ("GLASS ROUGHNESS 0-0.6", Box::new(|t| glass(0.6 * t, None))),
        ("IOR 1.0-2.4", Box::new(|t| PageMaterial { ior: Some(1.0 + 1.4 * t), ..glass(0.0, None) })),
        (
            "DISPERSION 0-6",
            Box::new(|t| PageMaterial { ior: Some(1.6), dispersion: Some(6.0 * t), ..glass(0.0, None) }),
        ),
        ("TINT DISTANCE 80-5", Box::new(|t| glass(0.0, Some((0xc03050, 80.0 - 75.0 * t))))),
        ("COAT ROUGHNESS 0-0.6", Box::new(|t| coat(mat(0x1f4f9a, 0.0, 0.7), 0.6 * t))),
        ("SUBSURFACE SCALE 0.5-8", Box::new(|t| sss(0xf0d0b0, 0.4, [1.0, 0.4, 0.2], 0.5 + 7.5 * t))),
        (
            "SHEEN 0-1",
            Box::new(|t| PageMaterial {
                sheen: Some(t),
                sheen_color: Some([1.0, 0.85, 0.95]),
                sheen_roughness: Some(0.35),
                ..mat(0x2a1a45, 0.0, 0.85)
            }),
        ),
        ("EMISSION 0-8", Box::new(|t| glow(0xff9a40, 8.0 * t))),
    ];
    let n = rows.len();
    let x0 = 40.0;
    let y_of = |k: usize| (n as f32 / 2.0 - k as f32 - 0.5) * dy;
    s.meshes.insert("ball".into(), sphere(r, 96, 48));
    for (k, (_, f)) in rows.iter().enumerate() {
        for c in 0..cols {
            let t = c as f32 / (cols - 1) as f32;
            let x = x0 + (c as f32 - (cols - 1) as f32 / 2.0) * dx;
            s.inst(&format!("m{k}_{c}"), "ball", at([x, y_of(k), r]), f(t));
        }
    }
    let floor = tiles(60, 44, 10.0, |i, j| if (i + j) % 2 == 0 { srgb(0xd8d4cc) } else { srgb(0x3c3a38) });
    s.add("floor", floor, at([40.0, 0.0, 0.0]), painted(0.7));
    s.add("table", quad(3000.0, 3000.0), at([0.0, 0.0, -0.5]), mat(0x2a2a2c, 0.0, 0.8));
    let tilt = 52f32.to_radians();
    let target = [-20.0, 0.0, 0.0];
    s.camera = Camera {
        eye: add(target, [0.0, -1000.0 * tilt.cos(), 1000.0 * tilt.sin()]),
        target,
        up: [0.0, 0.0, 1.0],
        fov: 30.0,
        ortho: Some(fundacad_tracer::Ortho { half_height: 158.0 }),
        lens: None,
    };
    let lamps = [
        area([-200.0, -250.0, 400.0], [0.0, 0.0, 0.0], 400.0, 300.0, 300.0, [1.0, 0.96, 0.9]),
        area([350.0, 150.0, 200.0], [0.0, 0.0, 0.0], 150.0, 400.0, 80.0, [0.85, 0.92, 1.0]),
    ];
    s.look = base_look(1.0, 0.4, srgb(0x202124), &lamps);
    s.look.bounces = 16;
    s.look.transmission_bounces = 12;
    s.look.exposure = 0.03;
    s.env = Some(rooms::environment(rooms::Room::Studio));
    let (w, h) = (16, 9);
    for (k, (name, _)) in rows.iter().enumerate() {
        let p = s.project([0.0, y_of(k), r], w, h);
        s.label([0.02, p[1]], name, 1);
    }
    s.crop = [0.6, 0.5];
    s
}

// ---- a room ----

fn furnished_room(s: &mut Scene) {
    let (hw, depth, height) = (2500.0, 4500.0, 2700.0);
    let wall = mat(0xe4dfd6, 0.0, 0.85);
    // Planks a shade apart, staggered.
    let mut planks = vec![];
    let (pw, pl) = (180.0, 1200.0);
    let mut i = 0;
    let mut x = -hw;
    while x < hw {
        let mut y = -((i * 397) % 1200) as f32;
        let mut k = 0;
        while y < depth {
            let tone = 0.85 + 0.15 * (((i * 13 + k * 7) % 9) as f32 / 8.0);
            let c = srgb(0x9a6a42).map(|v| v * tone);
            let (y0, y1) = (y.max(0.0), (y + pl).min(depth));
            planks.push(paint(slab([x + 1.0, y0 + 1.0, -10.0], [x + pw - 1.0, y1 - 1.0, 0.0]), c));
            y += pl;
            k += 1;
        }
        x += pw;
        i += 1;
    }
    s.add("planks", merge(planks), at([0.0; 3]), painted(0.32));
    s.add("subfloor", slab([-hw, 0.0, -30.0], [hw, depth, -8.0]), at([0.0; 3]), mat(0x2a2018, 0.0, 0.9));
    s.add("ceiling", slab([-hw - 200.0, -300.0, height], [hw + 200.0, depth + 200.0, height + 150.0]), at([0.0; 3]), {
        wall.clone()
    });
    s.add("wall_l", slab([-hw - 200.0, -300.0, -30.0], [-hw, depth, height]), at([0.0; 3]), wall.clone());
    s.add("wall_r", slab([hw, -300.0, -30.0], [hw + 200.0, depth, height]), at([0.0; 3]), wall.clone());
    s.add("wall_f", slab([-hw, -300.0, -30.0], [hw, -100.0, height]), at([0.0; 3]), wall.clone());
    // The back wall around a window.
    let (wx, wz0, wz1) = (1300.0, 700.0, 2400.0);
    let back = merge(vec![
        slab([-hw, depth, -30.0], [-wx, depth + 200.0, height]),
        slab([wx, depth, -30.0], [hw, depth + 200.0, height]),
        slab([-wx, depth, -30.0], [wx, depth + 200.0, wz0]),
        slab([-wx, depth, wz1], [wx, depth + 200.0, height]),
    ]);
    s.add("wall_b", back, at([0.0; 3]), wall.clone());
    let frame = mat(0x2b2b2b, 0.0, 0.45);
    let mut bars = vec![
        slab([-wx, depth + 60.0, 1520.0], [wx, depth + 140.0, 1580.0]),
        slab([-wx, depth - 20.0, wz0 - 10.0], [wx, depth + 200.0, wz0 + 30.0]),
    ];
    for x in [-433.0f32, 433.0] {
        bars.push(slab([x - 30.0, depth + 60.0, wz0], [x + 30.0, depth + 140.0, wz1]));
    }
    s.add("mullions", merge(bars), at([0.0; 3]), frame);
    // One pane glazed, thin walled, the rest open.
    let pane = PageMaterial { thin_walled: true, ..glass(0.0, None) };
    s.add("pane", slab([-wx, depth + 98.0, 1580.0], [-463.0, depth + 102.0, wz1]), at([0.0; 3]), pane);
    // Outside: a lawn and a hedge.
    s.add("lawn", quad(20000.0, 8000.0), at([0.0, depth + 4000.0, -40.0]), mat(0x4f7a32, 0.0, 0.9));
    s.add("hedge", superq([3000.0, 300.0, 600.0], 0.3, 0.6, 96, 48), at([0.0, depth + 2600.0, 500.0]), {
        mat(0x2f5a24, 0.0, 0.9)
    });

    // Rug, striped.
    let rug_cols = [0xb6463a, 0xe8d8b8, 0x2f4f6f, 0xe8d8b8, 0xc89a3a];
    let rug = tiles(24, 17, 100.0, |i, j| {
        let e = i.min(23 - i).min(j).min(16 - j);
        if e == 0 {
            srgb(0x2a2a2a)
        } else {
            srgb(rug_cols[((i + j / 3) % 5) as usize])
        }
    });
    s.add("rug", rug, at([-300.0, 2300.0, 4.0]), painted(0.95));

    // Sofa, fabric with sheen.
    let fabric = PageMaterial {
        sheen: Some(0.8),
        sheen_color: Some([0.6, 0.8, 0.8]),
        sheen_roughness: Some(0.5),
        ..mat(0x2d5a5a, 0.0, 0.85)
    };
    let sx = -1850.0;
    s.add("sofa_base", superq([430.0, 1000.0, 150.0], 0.15, 0.15, 96, 48), at([sx, 2400.0, 170.0]), fabric.clone());
    for (k, y) in [-490.0f32, 490.0].into_iter().enumerate() {
        s.add(
            &format!("seat{k}"),
            superq([400.0, 480.0, 80.0], 0.35, 0.3, 96, 48),
            at([sx + 20.0, 2400.0 + y, 390.0]),
            fabric.clone(),
        );
        s.add(
            &format!("back{k}"),
            superq([110.0, 470.0, 230.0], 0.4, 0.3, 96, 48),
            at_r([sx - 310.0, 2400.0 + y, 620.0], [0.0, -10.0, 0.0]),
            fabric.clone(),
        );
    }
    for (k, y) in [-1080.0f32, 1080.0].into_iter().enumerate() {
        s.add(&format!("arm{k}"), superq([430.0, 90.0, 210.0], 0.25, 0.25, 96, 48), at([sx, 2400.0 + y, 330.0]), {
            fabric.clone()
        });
    }
    for (k, (y, c)) in [(-750.0f32, 0xd9a441u32), (700.0, 0xc4553f)].into_iter().enumerate() {
        s.add(
            &format!("pillow{k}"),
            superq([90.0, 190.0, 190.0], 0.5, 0.5, 64, 32),
            at_r([sx - 180.0, 2400.0 + y, 620.0], [0.0, -12.0, 8.0 - 16.0 * k as f32]),
            PageMaterial { sheen: Some(0.6), ..mat(c, 0.0, 0.8) },
        );
    }

    // Coffee table: glass top on a steel frame, with things on it.
    let (tx, ty) = (-450.0, 2350.0);
    let steel = mat(0x9a9ea4, 1.0, 0.3);
    let mut legs = vec![];
    for (ax, ay) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        legs.push(xlate(cylinder(18.0, 380.0, 32), [tx + ax * 540.0, ty + ay * 300.0, 0.0]));
    }
    legs.push(slab([tx - 560.0, ty - 320.0, 360.0], [tx + 560.0, ty + 320.0, 380.0]));
    s.add("table_frame", merge(legs), at([0.0; 3]), steel.clone());
    s.add("table_top", slab([tx - 600.0, ty - 360.0, 380.0], [tx + 600.0, ty + 360.0, 405.0]), at([0.0; 3]), {
        glass(0.0, Some((0x9fd8c0, 200.0)))
    });
    let vase = [
        [0.0, 0.0],
        [50.0, 0.0],
        [70.0, 80.0],
        [80.0, 160.0],
        [45.0, 260.0],
        [40.0, 320.0],
        [52.0, 340.0],
        [48.0, 342.0],
        [34.0, 320.0],
        [38.0, 260.0],
        [70.0, 160.0],
        [60.0, 80.0],
        [40.0, 12.0],
        [0.0, 12.0],
    ];
    s.add("vase", lathe(&vase, 128, 60.0), at([tx - 300.0, ty + 100.0, 405.0]), coat(mat(0x1d4f7a, 0.0, 0.4), 0.05));
    let bowl = [[0.0, 0.0], [60.0, 0.0], [130.0, 60.0], [126.0, 64.0], [56.0, 8.0], [0.0, 8.0]];
    s.add("fruit_bowl", lathe(&bowl, 96, 40.0), at([tx + 250.0, ty - 50.0, 405.0]), mat(0xd8d2c4, 0.0, 0.3));
    let orange = sss(0xe8761c, 0.45, [1.0, 0.5, 0.2], 6.0);
    for k in 0..5 {
        let a = TAU * k as f32 / 5.0;
        s.add(
            &format!("orange{k}"),
            sphere(38.0, 64, 32),
            at([tx + 250.0 + 55.0 * a.cos(), ty - 50.0 + 55.0 * a.sin(), 450.0]),
            orange.clone(),
        );
    }
    let mut stack = vec![];
    for (k, c) in [0x7a2e2e, 0x2e4a7a, 0xe0d6c0].into_iter().enumerate() {
        let z = 405.0 + 30.0 * k as f32;
        stack.push(paint(turn(slab([-110.0, -80.0, z], [110.0, 80.0, z + 28.0]), 8.0 * k as f32 - 6.0), srgb(c)));
    }
    s.add("book_stack", xlate(merge(stack), [tx - 10.0, ty - 160.0, 0.0]), at([0.0; 3]), painted(0.6));

    // Bookshelf on the right wall.
    let wood = mat(0x6b4a2f, 0.0, 0.5);
    let (bx, by0, by1) = (2490.0, 1400.0, 3400.0);
    let mut shelf = vec![
        slab([bx - 360.0, by0, 0.0], [bx, by0 + 30.0, 2200.0]),
        slab([bx - 360.0, by1 - 30.0, 0.0], [bx, by1, 2200.0]),
        slab([bx - 20.0, by0, 0.0], [bx, by1, 2200.0]),
    ];
    let shelves = [0.0f32, 420.0, 840.0, 1260.0, 1680.0, 2170.0];
    for z in shelves {
        shelf.push(slab([bx - 360.0, by0, z], [bx, by1, z + 30.0]));
    }
    s.add("shelf", merge(shelf), at([0.0; 3]), wood);
    let book_cols = [0x7a2e2e, 0x2e4a7a, 0xe0d6c0, 0x3d6b3d, 0xc9a227, 0x5b3a6b, 0x1e1e1e, 0xb5651d];
    let mut books = vec![];
    let mut seed = 7u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    for z in &shelves[..5] {
        let mut y = by0 + 40.0;
        while y < by1 - 80.0 {
            let t = 25.0 + 30.0 * rnd();
            let hgt = 250.0 + 120.0 * rnd();
            let d = 180.0 + 80.0 * rnd();
            if rnd() < 0.08 {
                y += 60.0;
                continue;
            }
            let c = srgb(book_cols[(rnd() * 8.0) as usize % 8]).map(|v| v * (0.8 + 0.3 * rnd()));
            books.push(paint(slab([bx - 20.0 - d, y, z + 30.0], [bx - 20.0, y + t, z + 30.0 + hgt]), c));
            y += t + 2.0;
        }
    }
    s.add("books", merge(books), at([0.0; 3]), painted(0.55));

    // Floor lamp by the sofa, a warm bulb in a shade.
    let lx = (sx + 50.0, 1100.0);
    s.add("lamp_pole", merge(vec![cylinder(140.0, 20.0, 64), cylinder(12.0, 1500.0, 24)]), at([lx.0, lx.1, 0.0]), {
        mat(0x1a1a1a, 1.0, 0.35)
    });
    let shade = [[180.0, 1380.0], [120.0, 1640.0], [116.0, 1640.0], [176.0, 1380.0]];
    s.add("shade", lathe(&shade, 96, 60.0), at([lx.0, lx.1, 0.0]), sss(0xf2e6cc, 0.6, [1.0, 0.8, 0.6], 3.0));
    s.add("lamp_bulb", sphere(40.0, 48, 24), at([lx.0, lx.1, 1500.0]), glow(0xffc27a, 25.0));

    // Pendants over the dining corner.
    for k in 0..3 {
        let p = [900.0 + 330.0 * k as f32, 3300.0, 1800.0];
        let pend = [[0.0, 0.0], [160.0, 0.0], [150.0, 20.0], [40.0, 180.0], [8.0, 200.0], [8.0, 900.0], [0.0, 900.0]];
        let mut m = lathe(&pend, 96, 40.0);
        // Hollow underneath: drop the bottom disc and let the bulb show.
        m.indices.drain(0..(96 * 6) as usize);
        s.add(&format!("pendant{k}"), m, at(p), mat(0xd9b26a, 1.0, 0.25));
        s.add(&format!("pbulb{k}"), sphere(28.0, 32, 16), at([p[0], p[1], p[2] + 30.0]), glow(0xffd8a0, 20.0));
    }
    // Dining table and chairs.
    let dt = (1230.0, 3300.0);
    let mut dining = vec![slab([dt.0 - 600.0, dt.1 - 400.0, 720.0], [dt.0 + 600.0, dt.1 + 400.0, 760.0])];
    for (ax, ay) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        dining.push(slab(
            [dt.0 + ax * 540.0 - 30.0, dt.1 + ay * 340.0 - 30.0, 0.0],
            [dt.0 + ax * 540.0 + 30.0, dt.1 + ay * 340.0 + 30.0, 720.0],
        ));
    }
    s.add("dining", merge(dining), at([0.0; 3]), mat(0x8a5a36, 0.0, 0.4));
    for k in 0..4 {
        let (cx, cy, r) = match k {
            0 => (dt.0 - 300.0, dt.1 - 520.0, 0.0),
            1 => (dt.0 + 300.0, dt.1 - 520.0, 0.0),
            2 => (dt.0 - 300.0, dt.1 + 520.0, 180.0),
            _ => (dt.0 + 300.0, dt.1 + 520.0, 180.0),
        };
        let mut c = vec![
            slab([-220.0, -220.0, 430.0], [220.0, 220.0, 460.0]),
            slab([-220.0, -240.0, 460.0], [220.0, -210.0, 950.0]),
        ];
        for (ax, ay) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            c.push(xlate(cylinder(15.0, 430.0, 16), [ax * 195.0, ay * 195.0, 0.0]));
        }
        s.add(&format!("chair{k}"), xlate(turn(merge(c), r), [cx, cy, 0.0]), at([0.0; 3]), mat(0x2a2a2a, 0.0, 0.35));
    }

    // A chrome knot on a plinth in the sun, the dense mesh of the room.
    s.add(
        "plinth",
        slab([-250.0, -250.0, 0.0], [250.0, 250.0, 700.0]),
        at([-1400.0, 3800.0, 0.0]),
        mat(0xf0eee8, 0.0, 0.5),
    );
    let knot = sweep(
        |t| {
            let (p, q) = (3.0, 5.0);
            let rr = 200.0 + 80.0 * (q * t).cos();
            [rr * (p * t).cos(), rr * (p * t).sin(), 80.0 * (q * t).sin()]
        },
        3200,
        24.0,
        48,
    );
    s.add("knot", knot, at_r([-1400.0, 3800.0, 1060.0], [60.0, 0.0, 20.0]), mat(0xe6e6e6, 1.0, 0.08));

    // A plant: a pot and a mesh of leaves.
    let pot = [[0.0, 0.0], [150.0, 0.0], [210.0, 500.0], [225.0, 520.0], [205.0, 520.0], [190.0, 480.0], [0.0, 470.0]];
    let (px, py) = (2050.0, 600.0);
    s.add("pot", lathe(&pot, 96, 40.0), at([px, py, 0.0]), mat(0xb5603a, 0.0, 0.7));
    let mut leaves = vec![];
    for k in 0..90 {
        let a = k as f32 * 2.39996;
        let up = 0.25 + 0.7 * ((k * 37) % 90) as f32 / 90.0;
        let len = 260.0 + 140.0 * ((k * 53) % 17) as f32 / 17.0;
        let mut leaf = superq([len / 2.0, 70.0, 6.0], 1.0, 1.0, 24, 12);
        for p in &mut leaf.positions {
            p[0] += len / 2.0;
            // Lift the tip.
            p[2] += (p[0] / len).powi(2) * 120.0 * up;
        }
        smooth(&mut leaf);
        let tilt = (1.0 - up) * 40.0;
        let lm = leaf.positions.iter().map(|p| {
            let (s1, c1) = tilt.to_radians().sin_cos();
            [p[0] * c1 - p[2] * s1, p[1], p[0] * s1 + p[2] * c1]
        });
        leaf.positions = lm.collect();
        smooth(&mut leaf);
        let leaf = xlate(turn(leaf, a.to_degrees()), [px, py, 480.0 + 400.0 * up]);
        leaves.push(leaf);
    }
    s.add("leaves", merge(leaves), at([0.0; 3]), mat(0x3e7a2e, 0.0, 0.45));

    // Wall art, painted panels in frames.
    for k in 0..2 {
        let art = tiles(10, 7, 70.0, |i, j| hsv(0.05 + 0.08 * ((i * 3 + j * 5 + k as i32 * 2) % 7) as f32, 0.6, 0.85));
        let art = merge(vec![paint(slab([-380.0, -10.0, -270.0], [380.0, 0.0, 270.0]), srgb(0x111111)), {
            let mut a = art;
            for p in a.positions.iter_mut() {
                *p = [p[0], -10.5, p[1]];
            }
            for n in a.normals.iter_mut() {
                *n = [0.0, -1.0, 0.0];
            }
            a
        }]);
        s.add(&format!("art{k}"), turn(art, 90.0), at([-2490.0, 1500.0 + 1800.0 * k as f32, 1500.0]), painted(0.6));
    }
}

fn room_look(s: &mut Scene) {
    let sun_dir = [0.35, 1.0, 0.75];
    let lamps = [
        sun(sun_dir, 250.0, 0.8, [1.0, 0.93, 0.82]),
        // Note: an area lamp in the window opening would block the sun, so the fill hangs under the ceiling instead.
        area([0.0, 2200.0, 2690.0], [0.0, 2200.0, 0.0], 1800.0, 1200.0, 300.0, [0.85, 0.9, 1.0]),
    ];
    s.look = base_look(1.0, 1.0, srgb(0xb8c8d8), &lamps);
    s.look.environment_behind = true;
    s.look.bounces = 10;
    s.look.diffuse_bounces = 5;
    s.look.roulette_start = 4;
    s.look.firefly = 8.0;
    s.look.exposure = 0.22;
    s.env = Some(sky());
}

pub fn archviz() -> Scene {
    let mut s = Scene::new("Living room");
    furnished_room(&mut s);
    let focus = [-450.0, 2350.0, 420.0];
    let eye = [1700.0, 350.0, 1500.0];
    let f = dot(sub(focus, eye), norm(sub([-350.0, 3200.0, 700.0], eye)));
    s.camera = cam(eye, [-350.0, 3200.0, 700.0], 64.0, Some((f, 14.0)));
    room_look(&mut s);
    s.crop = [0.45, 0.6];
    s
}

pub fn denoise() -> Scene {
    let mut s = archviz();
    s.title = "Denoise at low samples";
    s.camera.lens = None;
    s.spp = Some(16);
    s
}

// ---- many instances ----

pub fn big() -> Scene {
    let mut s = Scene::new("Instanced field");
    let shapes: Vec<(&str, Mesh)> = vec![
        ("i_sphere", xlate(sphere(18.0, 64, 32), [0.0, 0.0, 18.0])),
        ("i_torus", xlate(torus(15.0, 6.0, 64, 24), [0.0, 0.0, 6.0])),
        ("i_gear", ring_prism(&gear_outline(14, 15.0, 19.0, 16, 0.0), &circle(5.0, 224), 0.0, 10.0)),
        ("i_cube", xlate(superq([15.0, 15.0, 15.0], 0.2, 0.2, 48, 24), [0.0, 0.0, 15.0])),
        (
            "i_pawn",
            lathe(
                &[
                    [0.0, 0.0],
                    [13.0, 0.0],
                    [13.5, 1.5],
                    [9.0, 6.0],
                    [5.0, 12.0],
                    [4.0, 24.0],
                    [8.0, 26.0],
                    [4.5, 28.0],
                    [8.5, 33.0],
                    [7.5, 39.0],
                    [3.0, 42.0],
                    [0.0, 42.5],
                ],
                64,
                40.0,
            ),
        ),
        ("i_cone", lathe(&[[0.0, 0.0], [16.0, 0.0], [0.0, 40.0]], 64, 30.0)),
    ];
    for (k, m) in shapes {
        s.meshes.insert(k.into(), m);
    }
    let keys = ["i_sphere", "i_torus", "i_gear", "i_cube", "i_pawn", "i_cone"];
    let n = 44;
    let sp = 48.0;
    for i in 0..n {
        for j in 0..n {
            let (x, y) = ((i as f32 - n as f32 / 2.0 + 0.5) * sp, (j as f32 - n as f32 / 2.0 + 0.5) * sp);
            let wave = ((x * 0.006).sin() + (y * 0.009).cos()) * 0.5;
            let key = keys[((i * 7 + j * 3 + (i * j) % 5) % 6) as usize];
            let hue = 0.45 * (i as f32 / n as f32) + 0.55 * (j as f32 / n as f32) + 0.08 * wave;
            let c = hsv(hue, 0.5, 0.75);
            let mut m =
                PageMaterial { color: Some(c), metalness: Some(0.0), roughness: Some(0.35), ..Default::default() };
            if (i * 31 + j * 17) % 9 == 0 {
                m.metalness = Some(1.0);
                m.roughness = Some(0.15);
            } else if (i * 13 + j * 29) % 11 == 0 {
                m = glass(0.0, Some((0x80c0ff, 60.0)));
            } else {
                m.clearcoat = Some(0.6);
                m.clearcoat_roughness = Some(0.05);
            }
            let scale = 0.85 + 0.35 * wave;
            s.inst(
                &format!("b{i}_{j}"),
                key,
                Xf { t: [x, y, 0.0], r: [0.0, 0.0, (i * 37 + j * 11) as f32], s: scale },
                m,
            );
        }
    }
    s.add("ground", quad(20000.0, 20000.0), at([0.0; 3]), mat(0x8c8880, 0.0, 0.6));
    let target = [0.0, 150.0, 0.0];
    let eye = [-520.0, -1500.0, 520.0];
    s.camera = cam(eye, target, 38.0, Some((dot(sub([-150.0, -350.0, 20.0], eye), norm(sub(target, eye))), 7.0)));
    let lamps = [sun([-0.5, -0.4, 0.55], 4.0, 1.5, [1.0, 0.9, 0.78])];
    s.look = base_look(1.0, 0.8, srgb(0x9fb4c8), &lamps);
    s.look.environment_behind = true;
    s.look.bounces = 8;
    s.look.exposure = 0.3;
    s.env = Some(rooms::environment(rooms::Room::Bright));
    s.crop = [0.4, 0.6];
    s
}
