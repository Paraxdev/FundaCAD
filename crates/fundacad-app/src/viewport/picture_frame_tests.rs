use super::{fitted, frame, held, shape_of, shaped, whole, widened, SHAPES, SIDE};

const VIEWS: [(f32, f32); 3] = [(1600., 900.), (500., 1100.), (733., 733.)];

#[test]
fn the_frame_is_the_largest_of_its_shape_in_the_middle_of_the_view() {
    for view in VIEWS {
        for shape in SHAPES {
            let size = shaped(shape, None);
            let (at, share) = frame(view, size);
            let (w, h) = (at.size.width, at.size.height);
            assert!((w / h - size.0 as f32 / size.1 as f32).abs() < 1e-3, "{shape:?} in {view:?}: {w} x {h}");
            assert!((w - view.0).abs() < 0.01 || (h - view.1).abs() < 0.01, "{shape:?} in {view:?} touches no side");
            assert!(w <= view.0 + 0.01 && h <= view.1 + 0.01);
            assert!((at.origin.x * 2. + w - view.0).abs() < 0.01 && (at.origin.y * 2. + h - view.1).abs() < 0.01);
            assert!((share - h / view.1).abs() < 1e-5);
        }
    }
}

#[test]
fn a_size_that_does_not_fit_comes_down_in_its_shape() {
    let fits = |w: u32, h: u32| u64::from(w) * u64::from(h) <= 1_000_000 && w <= 1200;
    assert_eq!(fitted((1000, 1000), fits), Some((1000, 1000)));
    for want in [(1080, 1920), (8192, 16), (3000, 2000)] {
        let (w, h) = fitted(want, fits).unwrap();
        assert!(fits(w, h) && !fits(w + 12, h + 12), "{want:?} came down to {w} x {h}");
        let wide = f64::from(h) * f64::from(want.0) / f64::from(want.1);
        assert!((wide - f64::from(w)).abs() <= f64::from(want.0) / f64::from(want.1) + 1., "{want:?}: {w} x {h}");
    }
    assert_eq!(fitted((100, 100), |_, _| false), None);
}

#[test]
fn the_picture_lies_on_whole_pixels_in_the_middle_of_the_whole() {
    for view in VIEWS {
        for size in [(1080, 1350), (1081, 1351), (1920, 1080), (37, 8192)] {
            let (w, h) = whole(view, size);
            assert!(w >= size.0 && h >= size.1, "{size:?} in {view:?} is cut from {w} x {h}");
            assert_eq!(((w - size.0) % 2, (h - size.1) % 2), (0, 0), "{size:?} in {view:?}");
            assert!((w as f32 / h as f32 - view.0 / view.1).abs() < 0.08 * view.0 / view.1, "{w} x {h} for {view:?}");
        }
    }
}

#[test]
fn a_shape_keeps_the_short_side_and_a_width_keeps_the_shape() {
    assert_eq!(shaped((16, 9), None), (1920, 1080));
    assert_eq!(shaped((9, 16), Some((1920, 1080))), (1080, 1920));
    assert_eq!(shaped((4, 5), Some((1080, 1920))), (1080, 1350));
    for shape in SHAPES {
        assert_eq!(shape_of(shaped(shape, None)), Some(shape));
        assert_eq!(shape_of(widened(shaped(shape, None), 777)), Some(shape));
    }
    assert_eq!(shape_of((1000, 700)), None);
    assert_eq!(widened((1000, 700), 900), (900, 700));
    let tall = widened(shaped((9, 16), None), SIDE.1);
    assert_eq!(tall, (SIDE.1, SIDE.1));
    assert_eq!(held(Some((0, 100))), None);
    assert_eq!(held(Some((1080, 1350))), Some((1080, 1350)));
}
