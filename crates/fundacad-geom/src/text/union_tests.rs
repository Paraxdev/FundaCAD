use super::union::joined;
use super::{faces_of, signed_area, Contour, Glyph, Seg, P};

/// Turned and moved off the origin, so no edge lies on an axis.
fn turned(contours: Vec<Contour>) -> Glyph {
    let (s, c) = 17f64.to_radians().sin_cos();
    super::place(&Glyph { contours }, &|p| [p[0] * c - p[1] * s + 31.0, p[0] * s + p[1] * c - 12.5])
}

fn poly(pts: &[P]) -> Contour {
    Contour { start: pts[0], segs: pts[1..].iter().chain(&pts[..1]).map(|p| Seg::Line(*p)).collect() }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn reversed(c: &Contour) -> Contour {
    let mut pts: Vec<P> = c.pieces().map(|(s, _)| s).collect();
    pts.reverse();
    poly(&pts)
}

fn blob(x: f64, y: f64, r: f64) -> Contour {
    let q = |cx, cy, ex, ey| Seg::Quad([x + cx * r, y + cy * r], [x + ex * r, y + ey * r]);
    let segs = vec![q(1.0, 1.0, 0.0, 1.0), q(-1.0, 1.0, -1.0, 0.0), q(-1.0, -1.0, 0.0, -1.0), q(1.0, -1.0, 1.0, 0.0)];
    Contour { start: [x + r, y], segs }
}

/// Per face its area and hole count, and the segments of its boundary.
fn faces(g: &Glyph) -> Vec<(f64, usize, usize)> {
    let area = |i: usize| signed_area(&g.contours[i].polygon(2000)).abs();
    faces_of(g)
        .iter()
        .map(|(o, holes)| {
            (area(*o) - holes.iter().map(|h| area(*h)).sum::<f64>(), holes.len(), g.contours[*o].segs.len())
        })
        .collect()
}

#[track_caller]
fn same(got: &[(f64, usize, usize)], want: &[(f64, usize, usize)]) {
    let ok = got.len() == want.len()
        && got.iter().zip(want).all(|(a, b)| (a.0 - b.0).abs() < 1e-4 && (a.1, a.2) == (b.1, b.2));
    assert!(ok, "got {got:?}, want {want:?}");
}

#[test]
fn a_cross_of_two_bars_is_one_outline() {
    let g = joined(turned(vec![rect(0.0, 4.0, 10.0, 6.0), rect(4.0, 0.0, 6.0, 10.0)]));
    same(&faces(&g), &[(36.0, 0, 12)]);
}

#[test]
fn four_overlapping_bars_leave_the_hole_between_them() {
    let bars = vec![
        rect(0.0, 0.0, 10.0, 2.0),
        rect(0.0, 8.0, 10.0, 10.0),
        rect(0.0, 0.0, 2.0, 10.0),
        rect(8.0, 0.0, 10.0, 10.0),
    ];
    same(&faces(&joined(turned(bars))), &[(64.0, 1, 4)]);
}

#[test]
fn parts_that_share_an_edge_or_run_along_one_line_become_one_plain_shape() {
    let side = joined(turned(vec![rect(0.0, 0.0, 4.0, 3.0), rect(4.0, 0.0, 9.0, 3.0)]));
    same(&faces(&side), &[(27.0, 0, 4)]);
    let over = joined(turned(vec![rect(0.0, 0.0, 5.0, 3.0), rect(3.0, 0.0, 9.0, 3.0)]));
    same(&faces(&over), &[(27.0, 0, 4)]);
}

#[test]
fn curves_that_cross_stay_curves() {
    let (a, b) = (blob(0.0, 0.0, 3.0), rect(-1.0, -8.0, 1.0, 0.0));
    let area = |c: &Contour| signed_area(&c.polygon(2000)).abs();
    // The bar leaves the blob at x = 1 and -1: there y = -3 (1 - t^2) with x = 3 (1 - t)^2 + 6 t (1 - t), mirrored.
    let g = joined(turned(vec![a.clone(), b.clone()]));
    let got = faces(&g);
    assert_eq!((got.len(), got[0].1), (1, 0));
    let inside: f64 = {
        let n = 20_000;
        (0..n)
            .map(|i| {
                let x = (f64::from(i) + 0.5) / f64::from(n);
                let t = 1.0 - (1.0 - x / 3.0).sqrt();
                2.0 * 3.0 * (1.0 - t * t) / f64::from(n)
            })
            .sum()
    };
    assert!((got[0].0 - (area(&a) + area(&b) - inside)).abs() < 1e-4, "{got:?}, lens {inside}");
    assert_eq!(g.contours[0].segs.iter().filter(|s| matches!(s, Seg::Quad(..))).count(), 4);
}

#[test]
fn a_hole_covered_in_part_keeps_the_rest_open() {
    let ring = vec![rect(0.0, 0.0, 10.0, 10.0), reversed(&rect(3.0, 3.0, 7.0, 7.0)), rect(-2.0, 4.0, 5.0, 6.0)];
    same(&faces(&joined(turned(ring))), &[(100.0 - 16.0 + 4.0 + 4.0, 1, 8)]);
}

#[test]
fn a_part_inside_another_disappears() {
    let g = joined(turned(vec![rect(0.0, 0.0, 10.0, 10.0), rect(2.0, 3.0, 5.0, 6.0)]));
    same(&faces(&g), &[(100.0, 0, 4)]);
}

#[test]
fn a_glyph_without_overlaps_is_handed_back_untouched() {
    for g in [
        turned(vec![rect(0.0, 0.0, 10.0, 10.0), reversed(&rect(3.0, 3.0, 7.0, 7.0))]),
        turned(vec![blob(0.0, 0.0, 3.0), blob(7.0, 1.0, 3.0)]),
        turned(vec![rect(0.0, 0.0, 3.0, 3.0), rect(3.0, 3.0, 5.0, 5.0)]),
    ] {
        assert_eq!(joined(g.clone()), g);
    }
}
