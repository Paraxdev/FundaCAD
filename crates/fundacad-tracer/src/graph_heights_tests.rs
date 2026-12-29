use super::*;

#[test]
fn the_displacement_shader_validates() {
    let module = naga::front::wgsl::parse_str(&shader_source()).expect("the displacement shader parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("the displacement shader validates");
}

/// A program of one source into the height sink, with its body's row after it.
fn program(op: [f32; 4], k: [f32; 4]) -> Vec<[f32; 4]> {
    let from = op[1];
    vec![[2.0, 0.0, 0.0, 0.0], op, k, [23.0, 11.0, from, 0.0], [1.0, 1.0, 0.0, 0.0], [10.0, 10.0, 10.0, 0.5]]
}

fn along_x(n: usize) -> Vec<([f32; 3], [f32; 3])> {
    (0..n).map(|i| ([i as f32 * 0.01, 1.0, 2.0], [0.0, 0.0, 1.0])).collect()
}

#[test]
fn heights_come_back_in_order_over_several_batches() {
    let Ok(g) = GraphHeights::new(None) else {
        eprintln!("no GPU, the heights are not checked");
        return;
    };
    let points = along_x(BATCH + 700);
    let flat = g.heights(&program([1.0, 0.0, 0.0, 0.0], [1.5; 4]), &[], &points, 0.01, &|| false).unwrap();
    assert_eq!(flat, vec![1.5; points.len()]);
    let noise = program([2.0, 0.0, 0.0, 0.0], [2.0, 2.0, 0.5, 0.0]);
    let h = g.heights(&noise, &[], &points, 0.01, &|| false).unwrap();
    assert_eq!(h.len(), points.len());
    assert!(h.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1), "noise is smooth along the points");
    let (lo, hi) = h.iter().fold((1.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(hi - lo > 0.3, "{lo} to {hi}");
    let tail = g.heights(&noise, &[], &points[BATCH..], 0.01, &|| false).unwrap();
    assert_eq!(h[BATCH..], tail);
    assert!(g.heights(&noise, &[], &points, 0.01, &|| true).unwrap().is_empty());
}
