//! The lines of a print on what is traced.
mod common;

use fundacad_tracer::{Camera, Look, Ortho, PageMaterial, Printed, TracerOptions};

/// The mean luminance of a level wall where layers of 1 mm meet and midway between, 16 pixels to a layer.
fn wall(printed: Printed, look: Look) -> Option<[f32; 2]> {
    let mut t = match common::tracer(TracerOptions::default()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("skipped: no tracer, {e}");
            return None;
        }
    };
    let (w, h) = (64, 128);
    t.resize(w, h);
    let page = PageMaterial { color: Some([0.6; 3]), roughness: Some(0.5), printed, ..Default::default() };
    let missing = t.set_bodies(vec![common::place("wall", "wall", 1.0, [0.0; 3], page)]);
    for key in missing {
        t.add_mesh(&key, common::cuboid(20.0, 5.0, 20.0));
    }
    t.set_look(Look { sun_dir: [0.0, -1.0, 0.6], sun_color: [2.0; 3], ..look });
    t.set_camera(Camera {
        eye: [0.0, -40.0, 0.0],
        target: [0.0; 3],
        up: [0.0, 0.0, 1.0],
        ortho: Some(Ortho { half_height: 4.0, back: 0.0 }),
        ..Default::default()
    });
    t.set_cap(64);
    t.apply();
    t.render_samples(64);
    let px = t.read_hdr();
    let row = |y: u32| (0..w).map(|x| px[(y * w + x) as usize][1]).sum::<f32>() / w as f32;
    // z falls from 4 at the top, a layer ends half way between whole heights.
    let near = |off: u32| (1..7).map(|k| (row(k * 16 + off) + row(k * 16 + off - 1)) / 2.0).sum::<f32>() / 6.0;
    Some([near(8), near(16)])
}

#[test]
fn the_layers_of_a_print_show_on_a_wall() {
    let look = Look { print: [1.0, -100.0, 0.42], ..Look::default() };
    let Some([seam, mid]) = wall(Printed::Lines, look.clone()) else { return };
    let [flat_seam, flat_mid] = wall(Printed::No, look).unwrap();
    println!("printed {seam:.3} {mid:.3}, plain {flat_seam:.3} {flat_mid:.3}");
    assert!((flat_seam / flat_mid - 1.0).abs() < 0.02, "a plain wall is even");
    assert!(seam < 0.93 * mid, "a groove is darker than the middle of its line");
}
