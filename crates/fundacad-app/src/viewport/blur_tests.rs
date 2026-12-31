const FROST: &str = include_str!("blur.wgsl");
const QUADS: &str = include_str!("../../../../third_party/gpui/gpui-pre-wgpu/src/shaders.wgsl");

fn corner(shader: &str) -> String {
    let from = &shader[shader.find("fn g3_radius(").expect("the corner's radius")..];
    from[..from.find("\n}").unwrap()].split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_frost_spreads_its_corner_as_the_card_over_it_does() {
    assert_eq!(corner(FROST), corner(QUADS));
    assert!(FROST.contains("let r = g3_radius("));
}
