use super::*;
use crate::prefs::render_mode::RenderMode;

fn cube(side: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let p =
        (0..8).map(|i| [(i & 1) as f32 * side, ((i >> 1) & 1) as f32 * side, ((i >> 2) & 1) as f32 * side]).collect();
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let idx = quads.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
    (p, idx)
}

#[test]
fn a_cube_is_a_third_of_its_edge_thick() {
    let (p, i) = cube(6.0);
    let t = mean_thickness(p.into_iter(), &i).unwrap();
    assert!((t - 2.0).abs() < 1e-4, "{t}");
}

#[test]
fn a_flat_mesh_has_no_mean_thickness() {
    let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    assert_eq!(mean_thickness(p.into_iter(), &[0, 1, 2]), None);
}

#[test]
fn the_chain_halves_down_to_a_few_texels() {
    assert_eq!(levels(1, 1), 1);
    assert_eq!(levels(16, 16), 2);
    assert_eq!(levels(2560, 1440), 8);
    let (w, h) = (2560u32, 1440u32);
    assert!((h >> (levels(w, h) - 1)) >= SMALLEST);
}

#[test]
fn the_cheap_copy_is_half_size() {
    assert_eq!(behind_size((1280, 800), Refraction::Full), (1280, 800));
    assert_eq!(behind_size((1280, 800), Refraction::Cheap), (640, 400));
    assert_eq!(behind_size((1, 1), Refraction::Cheap), (1, 1));
}

#[test]
fn performance_refracts_the_cheap_way() {
    use super::super::power;
    assert!(power::of(RenderMode::Normal).full_refraction);
    assert!(!power::of(RenderMode::Performance).full_refraction);
}

#[test]
fn refracting_glass_keeps_its_nearest_face_and_hides_nothing_behind() {
    let d = glass_depth(wgpu::TextureFormat::Depth32Float);
    assert_eq!(d.depth_write_enabled, Some(false), "edges and sketches drawn after the glass stay visible through it");
    assert_eq!(d.depth_compare, Some(wgpu::CompareFunction::LessEqual));
    let shader = include_str!("studio.wgsl");
    let glass = &shader[shader.find("fn fs_studio_glass(").expect("the refracting shader")..];
    let fold = glass.find("front > b.z").expect("a front face past its own back face is dropped");
    assert!(glass[fold..].find("discard").is_some_and(|d| d < 80), "and discarded");
}
