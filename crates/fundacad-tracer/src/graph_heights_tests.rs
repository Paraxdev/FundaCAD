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
    let flat = g.heights(&program([1.0, 0.0, 0.0, 0.0], [1.5; 4]), &[], &points, &[], 0.01, &|| false).unwrap();
    assert_eq!(flat, vec![1.5; points.len()]);
    let noise = program([2.0, 0.0, 0.0, 0.0], [2.0, 2.0, 0.5, 0.0]);
    let h = g.heights(&noise, &[], &points, &[], 0.01, &|| false).unwrap();
    assert_eq!(h.len(), points.len());
    assert!(h.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1), "noise is smooth along the points");
    let (lo, hi) = h.iter().fold((1.0f32, 0.0f32), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(hi - lo > 0.3, "{lo} to {hi}");
    let tail = g.heights(&noise, &[], &points[BATCH..], &[], 0.01, &|| false).unwrap();
    assert_eq!(h[BATCH..], tail);
    assert!(g.heights(&noise, &[], &points, &[], 0.01, &|| true).unwrap().is_empty());
}

#[test]
fn a_picture_lies_by_the_coordinates_of_the_points_and_from_the_box_where_there_are_none() {
    let Ok(g) = GraphHeights::new(None) else {
        eprintln!("no GPU, the coordinates are not checked");
        return;
    };
    // Picture 0 is not there, a checkerboard of eight fields a picture stands in for it.
    let with = |settings: [f32; 4], k: [f32; 4]| {
        let ops =
            [[1.0, 1.0, 0.0, 0.0], settings, [14.0, 0.0, 1.0, 0.0], k, [23.0, 11.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]];
        let mut rows = vec![[3.0, 0.0, 0.0, 0.0]];
        rows.extend(ops);
        rows.push([10.0, 10.0, 10.0, 0.5]);
        rows
    };
    let points = along_x(400);
    let (s, c) = 0.5f32.sin_cos();
    let mut uvs: Vec<[f32; 2]> = (0..400).map(|i| [(i % 20) as f32 * 0.0731 - 0.4, (i / 20) as f32 * 0.0517]).collect();
    uvs[7] = [1e30; 2];
    let own =
        g.heights(&with([0.0, 3.0, 1.0, 2.0], [-20.0, 0.5, 0.25, -0.1]), &[], &points, &uvs, 0.01, &|| false).unwrap();
    let boxed =
        g.heights(&with([0.0, 0.2, 1.0, 0.0], [20.0, 0.5, 0.0, 0.0]), &[], &points, &[], 0.01, &|| false).unwrap();
    assert_eq!(own[7], boxed[7]);
    let mut seen = [0; 2];
    for (i, (h, [u, v])) in own.iter().zip(&uvs).enumerate().filter(|(i, _)| *i != 7) {
        let (x, y) = (u * 2.0, v * 3.0);
        let at = [(c * x + s * y + 0.25) * 8.0, (c * y - s * x - 0.1) * 8.0];
        if at.iter().any(|a| (a - a.round()).abs() < 1e-3) {
            continue;
        }
        let dark = (at[0].floor() + at[1].floor()).rem_euclid(2.0) == 0.0;
        seen[usize::from(dark)] += 1;
        assert!((h - if dark { 0.42 } else { 0.18 }).abs() < 1e-5, "{i}: {h}");
    }
    assert!(seen[0] > 100 && seen[1] > 100, "{seen:?}");
}
