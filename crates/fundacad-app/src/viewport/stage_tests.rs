//! The stage's pictures against the path traced ones they stand in for.

use gpui_wgpu::wgpu;

use super::*;
use crate::viewport::trace::{feed, rooms::Room};

fn stage() -> Option<Stage> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(desc);
    let adapter = answer(instance.request_adapter(&Default::default())).ok()?;
    let (device, queue) = answer(adapter.request_device(&Default::default())).ok()?;
    println!("on {}", adapter.get_info().name);
    Some(Stage::on(device, queue, crate::viewport::shadow::float_targets(&adapter)))
}

fn finishes() -> Vec<(&'static str, Finish)> {
    let of = |rgb, metallic, roughness| Finish { metallic, roughness, ..Finish::plain(rgb) };
    vec![
        ("plastic", of(0x3a78c8, 0.0, 0.45)),
        ("white", of(0xf2f2f0, 0.0, 0.6)),
        ("chrome", of(0xf4f5f6, 1.0, 0.04)),
        ("gold", of(0xd4af37, 1.0, 0.25)),
        ("rubber", of(0x1c1d1f, 0.0, 0.9)),
        ("coat", Finish { coat_weight: 1.0, coat_roughness: 0.03, ..of(0xb01c1c, 0.0, 0.5) }),
        ("glass", Finish { transmission_weight: 1.0, ..of(0xffffff, 0.0, 0.0) }),
        ("glow", Finish { emission_strength: 1.0, ..of(0xffb040, 0.0, 0.5) }),
    ]
}

fn traced(t: &mut fundacad_tracer::Tracer, f: &Finish, (w, h): (u32, u32)) -> Vec<u8> {
    studio_ball::stage(t, feed::page_material(Some(f)), (w, h));
    t.set_bloom(None);
    for _ in 0..8 {
        t.render_samples(64);
    }
    t.resolve()
}

fn keep(name: &str, rgba: &[u8], (w, h): (u32, u32)) {
    let Some(dir) = std::env::var_os("FUNDA_STAGE_SHOTS").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(dir.join(format!("{name}.png")), rgba, w, h, image::ColorType::Rgba8).unwrap();
}

#[test]
#[ignore = "needs a GPU, set FUNDA_STAGE_SHOTS"]
fn the_stage_pictures_for_the_eye() {
    let mut s = stage().expect("a GPU");
    let mut t = fundacad_tracer::Tracer::new(Default::default()).expect("a tracer");
    let at = (160, 160);
    for (name, f) in finishes() {
        let started = Instant::now();
        let got = s.material(&f, at).unwrap();
        println!("{name} in {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
        keep(&format!("mat-{name}-stage"), &got, at);
        keep(&format!("mat-{name}-traced"), &traced(&mut t, &f, at), at);
    }
    for room in Room::ALL {
        let started = Instant::now();
        let got = s.place(&Place::Room(room)).unwrap();
        let mean = studio_look::room_mean(room);
        println!("{room:?} in {:.1} ms, mean {mean:.3}", started.elapsed().as_secs_f64() * 1e3);
        keep(&format!("env-{room:?}"), &got, PLACE_SIZE);
    }
    for (i, file) in std::env::var("FUNDA_STAGE_HDR").unwrap_or_default().split(',').enumerate() {
        if !file.is_empty() {
            let hash = format!("{i:032x}");
            let got = s.place(&Place::Pano { hash, file: Some(file.into()) }).unwrap();
            keep(&format!("env-pano{i}"), &got, PLACE_SIZE);
        }
    }
}

#[test]
fn the_two_floors_hold_every_triangle_of_the_studio_floor_once() {
    let floor = studio_ball::sweep();
    let colors = floor.colors.clone().unwrap();
    let parts = CELLS.map(|(_, c)| triangles(&floor, |i| colors[i] == rooms::linear(c)));
    assert!(parts.iter().all(|p| !p.indices.is_empty()));
    assert_eq!(parts.iter().map(|p| p.indices.len()).sum::<usize>(), floor.indices.len());
}

#[test]
fn a_turned_subject_keeps_its_place_under_the_lamps_and_the_camera() {
    let shown = studio_ball::Subject { key: "studio-box", turn: 0.6, height: 7.6 };
    let (s, c) = shown.turn.sin_cos();
    let out = |p: [f64; 3], drop: f32| {
        let p = Vec3::from(p.map(|v| v as f32));
        Vec3::new(p.x * c - p.y * s, p.x * s + p.y * c, p.z + drop)
    };
    for (lamp, light) in stage_surround::lamps().iter().zip(lamps(shown, 1.0)) {
        assert!(out(light.position, shown.height).distance(lamp.position.into()) < 1e-4);
        assert!(out(light.direction, 0.0).distance(lamp.direction.into()) < 1e-5);
    }
}
