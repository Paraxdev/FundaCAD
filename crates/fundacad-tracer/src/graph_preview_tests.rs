use super::*;

#[test]
fn the_preview_shader_validates() {
    let module = naga::front::wgsl::parse_str(&shader_source()).expect("the preview shader parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("the preview shader validates");
}

/// A constant colour into the base colour sink, as the app compiles a node's preview.
fn constant(rgb: [f32; 3]) -> Vec<[f32; 4]> {
    vec![[2.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [rgb[0], rgb[1], rgb[2], 1.0], [20.0, 11.0, 0.0, 0.0], [1.0; 4]]
}

#[test]
fn a_program_renders_on_the_gpu_when_there_is_one() {
    let Ok(p) = GraphPreview::new() else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    let px = p.render(&constant([1.0, 0.0, 0.2140]), 16, 20.0).expect("renders");
    assert_eq!(px.len(), 16 * 16 * 4);
    assert_eq!((px[0], px[1], px[3]), (255, 0, 255));
    assert!(px[2].abs_diff(128) <= 1, "linear to sRGB, got {}", px[2]);
    // Fractal noise varies over the square.
    let noise =
        vec![[2.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0], [2.0, 2.0, 0.5, 0.0], [20.0, 11.0, 0.0, 0.0], [1.0; 4]];
    let px = p.render(&noise, 16, 20.0).expect("renders");
    let first = px[0];
    assert!(px.chunks(4).any(|c| c[0].abs_diff(first) > 20), "noise is not flat");
}

#[test]
fn the_span_widens_to_show_ten_of_the_largest_pattern() {
    let noise = |scale: f32| vec![[1.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0], [scale, 2.0, 0.5, 0.0]];
    assert_eq!(span(&noise(2.0), 20.0), 20.0);
    assert_eq!(span(&noise(40.0), 20.0), 400.0);
    // A Fresnel's k.x is its power, not a scale.
    assert_eq!(span(&[[1.0, 0.0, 0.0, 0.0], [7.0, 0.0, 0.0, 0.0], [40.0, 0.0, 0.0, 0.0]], 20.0), 20.0);
    assert_eq!(span(&[], 20.0), 20.0);
}

#[test]
fn a_fresnel_rises_toward_the_edge_of_the_preview() {
    let Ok(p) = GraphPreview::new() else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    let fresnel =
        vec![[2.0, 0.0, 0.0, 0.0], [7.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0], [20.0, 11.0, 0.0, 0.0], [1.0; 4]];
    let px = p.render(&fresnel, 16, 20.0).expect("renders");
    let (corner, middle) = (px[0], px[(8 * 16 + 8) * 4]);
    assert!(corner > middle + 20, "corner {corner}, middle {middle}");
}
