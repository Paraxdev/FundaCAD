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
    let Ok(p) = GraphPreview::new(None) else {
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
    let Ok(p) = GraphPreview::new(None) else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    let fresnel =
        vec![[2.0, 0.0, 0.0, 0.0], [7.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0], [20.0, 11.0, 0.0, 0.0], [1.0; 4]];
    let px = p.render(&fresnel, 16, 20.0).expect("renders");
    let (corner, middle) = (px[0], px[(8 * 16 + 8) * 4]);
    assert!(corner > middle + 20, "corner {corner}, middle {middle}");
}

/// A picture of four colors, its smaller copies one gray. Settings as shader_program.rs packs them.
fn quarters() -> std::sync::Arc<crate::pictures::Picture> {
    use crate::pictures::{Level, Picture};
    let rgb = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 0]];
    let data = (0..64).flat_map(|i| rgb[(i / 8 / 4) * 2 + i % 8 / 4]).collect();
    let mut levels = vec![Level { width: 8, height: 8, data }];
    for s in [4u32, 2, 1] {
        levels.push(Level { width: s, height: s, data: [90, 90, 90, 255].repeat((s * s) as usize) });
    }
    std::sync::Arc::new(Picture { levels })
}

/// The picture node over a square of `span` mm, `width` mm wide.
fn shown(id: f32, settings: f32, width: f32) -> Vec<[f32; 4]> {
    vec![
        [3.0, 0.0, 0.0, 0.0],
        [1.0, 1.0, 0.0, 0.0],
        [settings, 0.2, 1.0, 0.0],
        [14.0, 0.0, 1.0, id],
        [width, 0.0, 0.0, 0.0],
        [20.0, 11.0, 0.0, 0.0],
        [1.0, 2.0, 0.0, 0.0],
    ]
}

#[test]
fn a_picture_shows_upright_with_its_own_colors() {
    let Ok(p) = GraphPreview::new(None) else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    p.set_pictures(&crate::pictures::pack(&[(2, quarters())]));
    // Once and sharp: 1.1 times the width is shown, so the outermost pixels lie past the picture.
    let px = p.render(&shown(2.0, 32.0 + 64.0, 20.0), 64, 22.0).expect("renders");
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * 64 + x) * 4..][..4]).unwrap();
    assert_eq!(at(18, 18), [255, 0, 0, 255]);
    assert_eq!(at(46, 18), [0, 255, 0, 255]);
    assert_eq!(at(18, 46), [0, 0, 255, 255]);
    for clear in [at(46, 46), at(0, 30), at(63, 63)] {
        assert!(clear[0] > 180 && clear[0] == clear[1] && clear[1] == clear[2], "a see through part shows {clear:?}");
    }
    // A tiny picture reads its smaller copies, one gray whatever the pixel.
    let px = p.render(&shown(2.0, 0.0, 0.05), 32, 1.0).expect("renders");
    assert!(px.chunks(4).all(|c| c[..3].iter().all(|v| v.abs_diff(90) <= 1)));
}

#[test]
fn a_picture_that_is_not_there_shows_the_checker() {
    let Ok(p) = GraphPreview::new(None) else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    p.set_pictures(&crate::pictures::pack(&[(2, quarters())]));
    for id in [0.0, 1.0, 9.0] {
        let px = p.render(&shown(id, 0.0, 20.0), 32, 1.0).expect("renders");
        let mut grays: Vec<u8> = px.chunks(4).map(|c| c[0]).collect();
        assert!(px.chunks(4).all(|c| c[0] == c[1] && c[1] == c[2]));
        grays.sort();
        grays.dedup();
        assert_eq!(grays.len(), 2, "picture {id}");
    }
}

#[test]
fn the_preview_never_looks_on_gl() {
    assert!(!backends().contains(wgpu::Backends::GL));
    assert_eq!(backends(), crate::TracerOptions::default().backends);
}

/// Every call site is inlined into each graph_run of every kernel, and FXC took over ten minutes on the trace kernel
/// when the noise kinds had a loop each. Keep them to one loop.
#[test]
fn the_noise_kinds_inline_the_noise_in_few_places() {
    let src = crate::GRAPH_WGSL;
    assert!(src.matches("g_noise_d(").count() <= 3, "g_noise_d is defined once and called from two places");
}

#[test]
fn outer_and_inner_edges_take_turns_across_a_preview() {
    let Ok(p) = GraphPreview::new(None) else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    let show = |code: f32, inner: f32| {
        let k = [2.0, 0.5, inner, 0.0];
        let prog = [[2.0, 0.0, 0.0, 0.0], [code, 0.0, 11.0, 0.0], k, [20.0, 0.0, 0.0, 0.0], [1.0; 4]];
        let px = p.render(&prog, 16, 20.0).expect("renders");
        // A quarter, a half and three quarters across the middle row.
        [3, 7, 11].map(|x| px[(8 * 16 + x) * 4])
    };
    for (code, inner, lit) in [(40.0, 0.0, [true, false, true]), (40.0, 1.0, [false, true, false])] {
        let at = show(code, inner);
        assert_eq!(at.map(|v| v > 150), lit, "{code} {inner}: {at:?}");
    }
    let at = show(41.0, 0.0);
    assert_eq!(at.map(|v| v > 150), [false, true, false], "occlusion reads the inner ones: {at:?}");
}

#[test]
fn a_gradient_runs_through_the_middle_of_the_preview_and_a_body_has_a_number() {
    let Ok(p) = GraphPreview::new(None) else {
        eprintln!("no GPU, the preview render is not checked");
        return;
    };
    let shade = |steps: &[[f32; 4]]| {
        let last = steps.len() as f32 / 2.0 - 1.0;
        let out = [[20.0, 11.0, last, 0.0], [1.0, 1.0, 0.0, 0.0]];
        let px = p.render(&[&[[last + 2.0, 0.0, 0.0, 0.0]], steps, &out].concat(), 64, 20.0).expect("renders");
        [2, 32, 61].map(|y| px[(y * 64 + 20) * 4])
    };
    // From 10 mm below the middle over 20 mm along z.
    let [top, middle, foot] =
        shade(&[[31.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [66.0, 1.0, 0.0, 0.0], [2.0, 20.0, -10.0, 0.0]]);
    assert!((184..=191).contains(&middle), "half way in the middle: {middle}");
    assert!(top > 215 && foot < 145, "{top} {foot}");
    assert_eq!(shade(&[[64.0, 0.0, 0.0, 0.0], [0.0; 4]]), [188; 3]);
}
