//! Light through glass: a tinted ball's shadow takes its colour, and the photon pass focuses the sun under a clear
//! ball. Without an adapter it says so and passes.

mod common;

use fundacad_tracer::{Camera, Look, PageMaterial, Tracer, TracerOptions};

const W: u32 = 128;
const H: u32 = 96;
const SPP: u32 = 96;
const EYE: [f32; 3] = [-3.0, -6.0, 4.0];
const AIM: [f32; 3] = [-0.8, 0.0, 0.3];
/// Where the ball's shadow falls with the sun at 45 degrees, which is near the ball lens's focus.
const SPOT: [f32; 3] = [-1.0, 0.0, 0.0];
const LIT: [f32; 3] = [1.5, -2.0, 0.0];

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    a.map(|x| x / l)
}

/// The pixel a world point lands on, as trace.wgsl's camera rays.
fn pixel(p: [f32; 3]) -> (i32, i32) {
    let fwd = norm(sub(AIM, EYE));
    let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
    let up = cross(right, fwd);
    let th = 20f32.to_radians().tan();
    let d = sub(p, EYE);
    let z = dot(d, fwd);
    let px = dot(d, right) / z / (th * W as f32 / H as f32);
    let py = dot(d, up) / z / th;
    (((px + 1.0) * 0.5 * W as f32) as i32, ((1.0 - py) * 0.5 * H as f32) as i32)
}

fn tracer() -> Option<Tracer> {
    match common::tracer(TracerOptions::default()) {
        Ok(t) => Some(t),
        Err(e) => {
            println!("skipped, no GPU adapter: {e}");
            None
        }
    }
}

fn render(t: &mut Tracer, ball: PageMaterial, caustics: bool) -> Vec<[f32; 3]> {
    t.resize(W, H);
    t.set_cap(SPP);
    t.set_caustics(caustics);
    t.set_camera(Camera { eye: EYE, target: AIM, up: [0.0, 0.0, 1.0], fov: 40.0, ..Default::default() });
    t.set_look(Look {
        sun_dir: [1.0, 0.0, 1.0],
        sun_color: [2.0; 3],
        sky_top: [0.02; 3],
        sky_bottom: [0.02; 3],
        ..Look::default()
    });
    let bodies = vec![
        common::place("ball", "ball.1", 1.0, [0.0, 0.0, 1.0], ball),
        common::place("floor", "floor.1", 1.0, [0.0; 3], common::matte([0.7; 3])),
    ];
    for key in t.set_bodies(bodies) {
        let mesh = if key.starts_with("ball") { common::sphere(1.0, 96, 48) } else { common::floor(20.0) };
        t.add_mesh(&key, mesh);
    }
    t.apply();
    t.render_samples(SPP);
    assert_eq!(t.samples(), SPP, "{:?}", t.fault());
    let img = t.read_hdr();
    if let Ok(dir) = std::env::var("TRACER_DUMP") {
        let px: Vec<u8> = img
            .iter()
            .flat_map(|c| {
                let q = |x: f32| (x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                [q(c[0]), q(c[1]), q(c[2]), 255]
            })
            .collect();
        let name = format!("{dir}/caustics-{}.png", if caustics { "on" } else { "off" });
        std::fs::write(name, fundacad_tracer::encode_png(W, H, &px).unwrap()).unwrap();
    }
    img
}

/// The mean colour within `r` pixels of a world point, and the brightest luminance there.
fn around(img: &[[f32; 3]], p: [f32; 3], r: i32) -> ([f32; 3], f32) {
    let (cx, cy) = pixel(p);
    let (mut sum, mut n, mut peak) = ([0.0f32; 3], 0.0, 0.0f32);
    for y in (cy - r).max(0)..(cy + r + 1).min(H as i32) {
        for x in (cx - r).max(0)..(cx + r + 1).min(W as i32) {
            let c = img[(y as u32 * W + x as u32) as usize];
            for k in 0..3 {
                sum[k] += c[k];
            }
            n += 1.0;
            peak = peak.max(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
        }
    }
    (sum.map(|s| s / n), peak)
}

fn glass(color: [f32; 3]) -> PageMaterial {
    PageMaterial {
        color: Some(color),
        transmission: Some(1.0),
        roughness: Some(0.0),
        ior: Some(1.5),
        ..Default::default()
    }
}

#[test]
fn a_tinted_glass_ball_casts_a_coloured_shadow() {
    let Some(mut t) = tracer() else { return };
    let img = render(&mut t, glass([0.2, 0.45, 1.0]), false);
    let (shadow, _) = around(&img, SPOT, 2);
    let (lit, _) = around(&img, LIT, 2);
    println!("{:?} on {}: shadow {shadow:?}, lit {lit:?}", t.path(), t.adapter());
    assert!(shadow[2] > 0.3 * lit[2], "the light passes the glass: shadow {shadow:?}, lit {lit:?}");
    assert!(shadow[2] > 2.0 * shadow[0], "the shadow takes the glass's blue: {shadow:?}");
}

#[test]
fn photons_focus_the_sun_under_a_clear_ball_and_keep_its_power() {
    let Some(mut t) = tracer() else { return };
    let off = render(&mut t, glass([1.0; 3]), false);
    let on = render(&mut t, glass([1.0; 3]), true);
    let (_, peak_off) = around(&off, SPOT, 3);
    let (_, peak_on) = around(&on, SPOT, 3);
    let (wide_off, _) = around(&off, SPOT, 14);
    let (wide_on, _) = around(&on, SPOT, 14);
    let (lit, _) = around(&on, LIT, 2);
    println!(
        "{:?} on {}: peak {peak_off:.3} off, {peak_on:.3} on, wide {wide_off:?} off, {wide_on:?} on, lit {lit:?}",
        t.path(),
        t.adapter()
    );
    assert!(peak_on > 2.0 * peak_off && peak_on > 2.0 * lit[1], "no focus: {peak_on:.3} on, {peak_off:.3} off");
    let ratio = wide_on[1] / wide_off[1];
    assert!((0.7..1.4).contains(&ratio), "the photons change the power through the ball by {ratio:.3}");
}

#[test]
fn glass_a_graph_roughens_casts_the_light_of_glass_that_rough() {
    let Some(mut t) = tracer() else { return };
    let rough = |r: f32| PageMaterial { roughness: Some(r), ..glass([1.0; 3]) };
    let by_graph = PageMaterial {
        graph: vec![
            [2.0, 0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.4; 4],
            [21.0, 11.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [1.0; 4],
        ],
        ..glass([1.0; 3])
    };
    for caustics in [false, true] {
        let clear = render(&mut t, rough(0.0), caustics);
        let number = render(&mut t, rough(0.4), caustics);
        let graph = render(&mut t, by_graph.clone(), caustics);
        let [clear, number, graph] = [&clear, &number, &graph].map(|img| around(img, SPOT, 6).0[1]);
        println!("caustics {caustics}: clear {clear:.4}, number {number:.4}, graph {graph:.4}");
        assert!((graph / number - 1.0).abs() < 0.05, "{graph:.4} by the graph, {number:.4} by the number");
        assert!((clear / number - 1.0).abs() > 0.1, "the roughness shows: {clear:.4} clear, {number:.4} rough");
    }
}
