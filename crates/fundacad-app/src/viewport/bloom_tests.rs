use super::*;
use gpui_wgpu::wgpu::naga;

fn validated(source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("validates");
    module
}

#[test]
fn the_bloom_and_its_bright_pass_validate() {
    validated(concat!(include_str!("bloom.wgsl"), include_str!("srgb.wgsl")));
    let lit = validated(&crate::viewport::renderer::studio_source());
    assert!(lit.entry_points.iter().any(|e| e.name == "fs_studio_bright"));
}

#[test]
fn the_params_match_the_shader_field_for_field() {
    use std::mem::offset_of;
    let module = validated(concat!(include_str!("bloom.wgsl"), include_str!("srgb.wgsl")));
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "P" => Some((members.clone(), *span)),
            _ => None,
        })
        .expect("bloom.wgsl has P");
    let wgsl: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize)).collect();
    let rust = [
        ("head", offset_of!(Params, head)),
        ("offsets", offset_of!(Params, offsets)),
        ("weights", offset_of!(Params, weights)),
    ];
    assert_eq!(wgsl, rust.map(|(n, o)| (n.to_string(), o)).to_vec());
    assert_eq!(span as usize, std::mem::size_of::<Params>());
    assert!(std::mem::size_of::<Params>() as u64 <= SLOT);
}

#[test]
fn the_mips_halve_from_half_the_css_view_rounding_up_as_javascript_does() {
    assert_eq!(mip_sizes(1001, 600), [(501, 300), (251, 150), (126, 75), (63, 38), (32, 19)]);
    assert_eq!(mip_sizes(1, 1), [(1, 1); MIPS]);
    assert_eq!(css_size((2000, 1200), 2.0), (1000, 600));
    assert_eq!(css_size((800, 600), 0.5), (800, 600));
}

#[test]
fn each_kernel_is_threes_merged_taps_and_fits_the_shader() {
    for (i, k) in KERNELS.into_iter().enumerate() {
        let (centre, pairs) = kernel(k);
        assert_eq!(pairs.len(), k as usize / 2);
        assert!(pairs.len() <= MAX_PAIRS);
        let total = centre + 2.0 * pairs.iter().map(|p| p.1).sum::<f32>();
        assert!((total - 1.0).abs() < 0.01, "mip {i} sums to {total}");
        assert!(pairs.windows(2).all(|w| w[0].0 < w[1].0));
    }
    let (centre, pairs) = kernel(6);
    assert!((centre - 0.39894 / 2.0).abs() < 1e-6);
    let p = blur_params(0, (100, 50), true);
    assert_eq!(p.head, [0.0, 1.0 / 50.0, centre, pairs.len() as f32]);
    assert_eq!(p.offsets[0][0], pairs[0].0);
}

#[test]
fn the_studio_look_carries_the_saved_bloom() {
    use crate::viewport::display::Display;
    let mut d = Display::default();
    d.workspace = crate::viewport::studio::Workspace::Render;
    d.trace.bloom = 0.9;
    assert_eq!(crate::viewport::look::Look::of(&d).studio.map(|s| s.bloom), Some(0.9));
}
