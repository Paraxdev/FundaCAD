//! What the denoise is told about a pixel: the first thing behind clear glass, and no sky brighter than white.

mod common;

use common::{cuboid, frosted, matte, place, sphere};
use fundacad_tracer::{Camera, Look, Mesh, PageMaterial, TracerOptions};

const W: u32 = 48;
const H: u32 = 48;
const COLOR: [f32; 3] = [0.6, 0.3, 0.1];

/// The three guides of the pixel at `x`, `y`: the wall is left of the middle, the open sky right of it.
fn guides(pane: Option<f32>, at: (u32, u32)) -> Option<[[f32; 4]; 3]> {
    guides_of(pane, cuboid(4.0, 0.05, 4.0), [1.0; 3], at)
}

fn guides_of(pane: Option<f32>, shape: Mesh, tint: [f32; 3], (x, y): (u32, u32)) -> Option<[[f32; 4]; 3]> {
    let mut t = match common::tracer(TracerOptions::default()) {
        Ok(t) => t,
        Err(e) => {
            println!("skipped, no GPU adapter: {e}");
            return None;
        }
    };
    t.resize(W, H);
    t.set_camera(Camera { eye: [0.0, -10.0, 0.0], target: [0.0; 3], fov: 30.0, ..Default::default() });
    t.set_look(Look { sky_top: [5.0; 3], sky_bottom: [5.0; 3], ..Look::default() });
    let mut bodies = vec![
        place("wall", "wall.1", 1.0, [-2.0, 3.0, 0.0], matte(COLOR)),
        // Behind the camera, so the pane mirrors it.
        place("back", "back.1", 1.0, [0.0, -20.0, 0.0], matte([0.0, 0.2, 1.0])),
    ];
    if let Some(rough) = pane {
        let glass = PageMaterial { color: Some(tint), ..frosted(rough, 0.0) };
        bodies.push(place("pane", "pane.1", 1.0, [0.0, -2.0, 0.0], glass));
    }
    for key in t.set_bodies(bodies) {
        t.add_mesh(
            &key,
            match key.as_str() {
                "wall.1" => cuboid(2.0, 0.5, 4.0),
                "back.1" => cuboid(20.0, 0.5, 20.0),
                _ => shape.clone(),
            },
        );
    }
    t.apply();
    t.set_cap(64);
    t.render_samples(64);
    let i = ((y * W + x) * 3) as usize;
    let aov = t.read_aovs();
    Some([aov[i], aov[i + 1], aov[i + 2]])
}

#[test]
fn a_wall_behind_clear_glass_guides_as_the_wall_itself() {
    let at = (12, 24);
    let (Some(bare), Some(behind), Some(frost)) = (guides(None, at), guides(Some(0.0), at), guides(Some(0.5), at))
    else {
        return;
    };
    for k in 0..3 {
        assert!((behind[0][k] - bare[0][k]).abs() < 0.03, "albedo {behind:?} for {bare:?}");
        assert!((behind[1][k] - bare[1][k]).abs() < 0.01, "normal {behind:?} for {bare:?}");
    }
    assert!((behind[0][3] - bare[0][3]).abs() < 0.1, "depth {behind:?} for {bare:?}");
    assert!(behind[2][2] > 0.9999, "one surface, {behind:?}");
    assert!(frost[0][3] < bare[0][3] - 3.0, "frosted glass guides as itself, {frost:?}");
}

#[test]
fn curved_solid_glass_guides_as_itself() {
    let Some(ball) = guides_of(Some(0.0), sphere(1.5, 48, 24), COLOR, (22, 27)) else { return };
    assert!((ball[0][3] - 6.6).abs() < 0.3, "the depth of its front, {ball:?}");
    assert!(ball[2][2] > 0.9999, "one surface, {ball:?}");
    assert!(ball[0][..3].iter().all(|c| *c > 0.99), "its color would tint what it reflects, {ball:?}");
}

#[test]
fn a_sky_brighter_than_white_guides_as_white() {
    let Some(sky) = guides(None, (40, 24)) else { return };
    assert_eq!(sky[0], [1.0, 1.0, 1.0, 0.0]);
}
