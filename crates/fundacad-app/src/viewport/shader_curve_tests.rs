use super::{add, at, grab, points, remove, segments, shift, text, MAX_POINTS};

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn a_text_reads_sorted_and_clamped_and_falls_back_to_the_line() {
    assert_eq!(points(Some("0.8:2;0.3:-1; nonsense;0.5:0.25")), [(0.3, 0.0), (0.5, 0.25), (0.8, 1.0)]);
    for bad in [None, Some(""), Some("0.4:0.4"), Some("NaN:1;inf:0")] {
        assert_eq!(points(bad), [(0.0, 0.0), (1.0, 1.0)], "{bad:?}");
    }
    let many: String = (0..20).map(|k| format!("{}:0.5;", k as f32 / 20.0)).collect();
    assert_eq!(points(Some(&many)).len(), MAX_POINTS);
    assert_eq!(text(&[(0.123456, 0.5), (1.0, 0.875)]), "0.123:0.5;1:0.875");
}

#[test]
fn the_line_passes_its_points_holds_past_them_and_never_overshoots() {
    let p = points(Some("0.1:0.2;0.4:0.9;0.5:0.95;0.9:0.1"));
    for (x, y) in &p {
        assert!(near(at(&p, *x), *y), "{x}");
    }
    assert!(near(at(&p, 0.0), 0.2) && near(at(&p, 1.0), 0.1));
    assert_eq!(segments(&p).len(), 3);
    for i in 0..3 {
        let ((x0, y0), (x1, y1)) = (p[i], p[i + 1]);
        let mut last = y0;
        for k in 0..=40 {
            let v = at(&p, x0 + (x1 - x0) * k as f32 / 40.0);
            assert!(v >= y0.min(y1) - 1e-4 && v <= y0.max(y1) + 1e-4, "{i} {v}");
            assert!((v - last) * (y1 - y0) >= -1e-4, "{i} turns back");
            last = v;
        }
    }
    let line = points(None);
    for x in [0.0, 0.3, 0.77, 1.0] {
        assert!(near(at(&line, x), x));
    }
}

#[test]
fn two_points_at_one_x_and_wild_inputs_stay_finite() {
    let p = points(Some("0.5:0;0.5:1;0.5:0.3"));
    for x in [-1e30, 0.0, 0.5, 0.500001, 1e30, f32::MAX] {
        assert!(at(&p, x).is_finite(), "{x}");
    }
}

#[test]
fn points_are_added_moved_removed_and_taken_within_reach() {
    let line = points(None);
    let (three, k) = add(&line, 0.3).unwrap();
    assert!(k == 1 && near(three[1].1, 0.3));
    let (moved, k) = shift(&three, 1, (2.0, -3.0)).unwrap();
    assert_eq!((moved, k), (vec![(0.0, 0.0), (1.0, 1.0), (1.0, 0.0)], 2));
    assert_eq!(shift(&line, 2, (0.5, 0.5)), None);
    assert_eq!(remove(&three, 1), Some(line.clone()));
    assert_eq!(remove(&line, 0), None);
    assert_eq!(remove(&three, 3), None);
    let mut full = line;
    while full.len() < MAX_POINTS {
        full = add(&full, 0.6).unwrap().0;
    }
    assert_eq!(add(&full, 0.2), None);
    assert_eq!(grab(&three, (0.32, 0.33), 0.1), Some(1));
    assert_eq!(grab(&three, (0.6, 0.3), 0.1), None);
    assert_eq!(grab(&[(0.4, 0.4), (0.46, 0.4)], (0.45, 0.4), 0.1), Some(1));
}
