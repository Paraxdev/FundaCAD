use super::*;

fn texel_dir(level: u32, col: u32, row: u32) -> Vec3 {
    let (w, h) = level_size(level);
    direction((col as f32 + 0.5) / w as f32, (row as f32 + 0.5) / h as f32)
}

fn close(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= tol * b[i].abs().max(1e-4))
}

/// Solid angle weighted mean over an equirect level, each row weighted by sin of its polar angle.
fn mean(level: &[[f32; 4]], (w, h): (u32, u32)) -> [f32; 3] {
    let (mut sum, mut weight) = ([0.0f64; 3], 0.0f64);
    for row in 0..h {
        let s = (PI * (row as f32 + 0.5) / h as f32).sin() as f64;
        for col in 0..w {
            let t = level[(row * w + col) as usize];
            (0..3).for_each(|i| sum[i] += t[i] as f64 * s);
            weight += s;
        }
    }
    sum.map(|v| (v / weight) as f32)
}

fn luma(t: [f32; 4]) -> f32 {
    0.2126 * t[0] + 0.7152 * t[1] + 0.0722 * t[2]
}

#[test]
fn uv_and_direction_round_trip_off_the_axes_and_at_the_poles() {
    for (u, v) in [(0.13, 0.71), (0.87, 0.29), (0.5, 0.5)] {
        let d = direction(u, v);
        assert!((d.length() - 1.0).abs() < 1e-5);
        let (bu, bv) = uv(d);
        assert!((bu - u).abs() < 1e-5 && (bv - v).abs() < 1e-5, "{u} {v} came back as {bu} {bv}");
    }
    assert_eq!(uv(Vec3::Z).1, 0.0);
    assert_eq!(uv(-Vec3::Z).1, 1.0);
    assert!(direction(0.37, 0.0).abs_diff_eq(Vec3::Z, 1e-6));
    assert!(direction(0.81, 1.0).abs_diff_eq(-Vec3::Z, 1e-6));
    let slanted = Vec3::new(0.3, -0.8, 0.52).normalize();
    let (u, v) = uv(slanted);
    assert!(direction(u, v).abs_diff_eq(slanted, 1e-5));
}

#[test]
fn the_top_level_is_the_room_radiance_for_two_rooms_and_each_room_bakes_once() {
    for room in [Room::Studio, Room::Softbox] {
        let levels = baked(room);
        let (w, _) = level_size(0);
        for (col, row) in [(17, 9), (201, 40), (90, 77), (133, 120)] {
            let t = levels[0][(row * w + col) as usize];
            let want = rooms::mirrored(room, texel_dir(0, col, row).into());
            assert!(close([t[0], t[1], t[2]], want, 0.02), "{room:?} at {col},{row}: {t:?} against {want:?}");
        }
    }
    assert!(std::ptr::eq(baked(Room::Studio), baked(Room::Studio)));
    assert!(!std::ptr::eq(baked(Room::Studio), baked(Room::Softbox)));
    assert_ne!(baked(Room::Studio)[0], baked(Room::Softbox)[0]);
}

#[test]
fn every_level_has_its_size_and_keeps_the_rooms_energy() {
    for room in [Room::Studio, Room::Warm] {
        let levels = baked(room);
        assert_eq!(levels.len(), MIPS as usize);
        let top = mean(&levels[0], level_size(0));
        for (i, level) in levels.iter().enumerate() {
            let size = level_size(i as u32);
            assert_eq!(level.len(), (size.0 * size.1) as usize);
            assert!(close(mean(level, size), top, 0.03), "{room:?} level {i}: {:?} against {top:?}", mean(level, size));
        }
    }
    assert_eq!(level_size(MIPS - 1), (8, 4));
}

#[test]
fn rougher_levels_blur_the_softboxes() {
    let levels = baked(Room::Softbox);
    let peak = |l: &Vec<[f32; 4]>| l.iter().copied().map(luma).fold(0.0, f32::max);
    let peaks: Vec<f32> = levels.iter().map(peak).collect();
    assert!(peaks.windows(2).all(|p| p[1] < p[0]), "{peaks:?}");
    assert!(peaks[5] < peaks[0] * 0.5, "{peaks:?}");
}

#[test]
fn the_flat_room_bakes_the_hemisphere_not_black() {
    let levels = baked(Room::None);
    let (w, _) = level_size(0);
    let up = levels[0][(20 * w + 61) as usize];
    let want = rooms::radiance(Room::None, texel_dir(0, 61, 20).into());
    assert!(close([up[0], up[1], up[2]], want, 0.02));
    assert!(levels.iter().all(|l| l.iter().all(|t| luma(*t) > 0.0)));
}

#[test]
fn half_floats_round_to_the_nearest_half() {
    assert_eq!(
        [1.0, 0.5, -2.0, 0.0, 65504.0, 1.0e6, 0.333_333, 1.0e-6, 3.75].map(half),
        [0x3c00, 0x3800, 0xc000, 0x0000, 0x7bff, 0x7bff, 0x3555, 0x0011, 0x4380]
    );
    assert_eq!(halves(&[[1.0, 0.5, 2.0, 1.0]]), vec![0x3c00, 0x3800, 0x4000, 0x3c00]);
}

#[test]
fn the_shader_reads_the_last_mip_as_roughness_one() {
    let line = format!("const ENV_LOD: f32 = {:.1};", (MIPS - 1) as f32);
    assert!(include_str!("studio.wgsl").contains(&line), "studio.wgsl lacks {line}");
}

/// The texel studio.wgsl's env_light reads for `d`, with the shader's own formula rather than `uv`.
fn shader_texel(d: Vec3) -> (u32, u32) {
    let d = d.normalize();
    let (u, v) = (d.y.atan2(d.x) / (2.0 * PI) + 0.5, d.z.clamp(-1.0, 1.0).acos() / PI);
    let (w, h) = SIZE;
    ((u * w as f32) as u32 % w, ((v * h as f32) as u32).min(h - 1))
}

#[test]
fn the_shaders_turn_goes_the_way_a_panorama_turns() {
    use crate::viewport::panorama;
    let turn = 70.0_f32;
    for d in [Vec3::new(1.0, 0.2, 0.1), Vec3::new(-0.4, -0.9, 0.3), Vec3::Y] {
        let a = d.y.atan2(d.x) + turn.to_radians();
        let read = Vec3::new(a.cos() * d.truncate().length(), a.sin() * d.truncate().length(), d.z);
        let (got, want) = (panorama::uv(read, 0.0), panorama::uv(d, turn));
        let gap = (got.0 - want.0 + 0.5).rem_euclid(1.0) - 0.5;
        assert!(gap.abs() < 1e-5 && (got.1 - want.1).abs() < 1e-5, "{d}: {got:?} {want:?}");
    }
}

#[test]
fn the_softbox_panels_land_where_the_shader_looks() {
    assert!(include_str!("studio.wgsl").contains(
        "let uv = vec2<f32>(atan2(d.y, d.x) / (2.0 * PI) + 0.5 + studio.lamp_count.z, acos(clamp(d.z, -1.0, 1.0)) / PI);"
    ));
    let top = &baked(Room::Softbox)[0];
    let at = |(col, row): (u32, u32)| top[(row * SIZE.0 + col) as usize];
    // Key panel at (-4, -3, 8) intensity 9, side panel at (6, 2, 1) intensity 1.1, floor panel under (1, -2, -8) 0.5.
    let key = Vec3::new(-4.0, -3.0, 8.0);
    let side = Vec3::new(6.0, 2.0, 1.0);
    let floor = Vec3::new(1.0, -2.0, -8.0);
    assert_eq!([shader_texel(key), shader_texel(side), shader_texel(floor)], [(52, 45), (282, 115), (165, 233)]);
    for d in [key, side, floor] {
        let [r, g, b, _] = at(shader_texel(d));
        let want = rooms::mirrored(Room::Softbox, d.normalize().into());
        assert!(close([r, g, b], want, 0.02), "{d}: {:?} vs {want:?}", [r, g, b]);
    }
    assert!(luma(at((52, 45))) > 4.0);
    // A u mirror, a seam half a turn off and swapped u and v each read a dark wall instead.
    let dark = [(459, 45), (308, 45), (466, 82), (228, 114)].map(|t| luma(at(t)));
    assert!(dark.iter().all(|l| *l < 1.0), "{dark:?}");
}

#[test]
fn a_room_bakes_off_the_calling_thread_once() {
    assert!(ready(Room::Dusk).is_none());
    let began = std::time::Instant::now();
    request(Room::Dusk);
    request(Room::Dusk);
    let landed = loop {
        if let Some(levels) = ready(Room::Dusk) {
            break levels;
        }
        assert!(began.elapsed() < std::time::Duration::from_secs(10), "the bake never landed");
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    let want: Vec<Vec<u16>> = baked(Room::Dusk).iter().map(|l| halves(l)).collect();
    assert_eq!(landed, want.as_slice());
    assert!(std::ptr::eq(landed, ready(Room::Dusk).unwrap()));
    assert!(ready(Room::Bright).is_none());
}

/// The split sum's prefiltered radiance: the n.l weighted mean of `radiance` over the GGX lobe with n, v and r made one.
fn ggx_reference(radiance: impl Fn(Vec3) -> [f32; 3], n: Vec3, alpha: f32) -> [f32; 3] {
    let t = if n.z.abs() < 0.999 { Vec3::Z.cross(n).normalize() } else { Vec3::X };
    let b = n.cross(t);
    let count = 16384;
    let (mut sum, mut weight) = ([0.0f64; 3], 0.0f64);
    for i in 0..count {
        let (a, e) = hammersley(i, count);
        let phi = 2.0 * PI * a;
        let cos = ((1.0 - e) / (1.0 + (alpha * alpha - 1.0) * e)).sqrt();
        let sin = (1.0 - cos * cos).max(0.0).sqrt();
        let l = 2.0 * cos * Vec3::new(sin * phi.cos(), sin * phi.sin(), cos) - Vec3::Z;
        if l.z <= 0.0 {
            continue;
        }
        let c = radiance(t * l.x + b * l.y + n * l.z);
        (0..3).for_each(|k| sum[k] += (c[k] * l.z) as f64);
        weight += l.z as f64;
    }
    sum.map(|v| (v / weight) as f32)
}

#[test]
fn prefiltered_levels_match_a_brute_force_ggx_integral() {
    let sun = Vec3::new(0.3, -0.4, 0.8).normalize();
    let radiance = move |d: Vec3| {
        let k = d.dot(sun).max(0.0).powi(6) * 3.0 + 0.2 + 0.1 * d.z;
        [k, k * 0.8, k * 0.6]
    };
    let levels = bake_with(radiance);
    let dirs = [sun, Vec3::new(-0.5, 0.2, 0.6).normalize(), Vec3::new(0.8, 0.1, -0.3).normalize()];
    for level in [1, 3, 6] {
        let alpha = (level as f32 / (MIPS - 1) as f32).powi(2);
        for n in dirs {
            let got = sample(&levels[level as usize], level_size(level), n);
            let want = ggx_reference(radiance, n, alpha);
            // The last mip is 8x4 texels, so reading it bilinearly costs a few percent on its own.
            let tol = if level == MIPS - 1 { 0.07 } else { 0.02 };
            assert!(close(got, want, tol), "level {level} at {n}: {got:?} against {want:?}");
        }
    }
}

#[test]
fn the_shader_adds_the_rooms_own_hemisphere_behind_the_model() {
    for (name, up) in [("GROUND", -1.0), ("SKY", 1.0)] {
        let [r, g, b] = rooms::hemi_at([0.0, up, 0.0]);
        let line = format!("const HEMI_{name}: vec3<f32> = vec3<f32>({r:.6}, {g:.6}, {b:.6});");
        assert!(include_str!("studio.wgsl").contains(&line), "studio.wgsl lacks {line}");
    }
}
