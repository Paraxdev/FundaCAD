use std::sync::Arc;

use glam::Vec3;
use gpui::{px, size, DevicePixels, TestAppContext};

use super::{fitted, frame, held, shape_of, shaped, store, uncovered, whole, widened, Workspace, SHAPES, SIDE};
use crate::viewport::scene::tests::block;
use crate::viewport::Projection;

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

#[gpui::test]
fn a_saved_picture_is_the_middle_of_the_whole_view_pixel_for_pixel(app: &mut TestAppContext) {
    const WANT: (u32, u32) = (320, 400);
    let Some((_files, vp, cx)) = crate::shell::test_app::open(app, None) else { return };
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.run_until_parked();
    for projection in [Projection::Persp, Projection::Ortho] {
        cx.update(|_, cx| {
            vp.update(cx, |v, cx| {
                let mut d = v.display().clone();
                d.enter(Workspace::Render);
                d.projection = projection;
                v.set_display(d, cx);
                v.scene.set(&[Arc::new(block(Vec3::new(-21., -14., -3.), Vec3::new(33., 9., 27.), "a"))]);
                store(Some(WANT));
                let view = v.win.bounds.size;
                let all = whole((view.width.as_f32(), view.height.as_f32()), WANT);
                assert!(all.0 > WANT.0, "the view {all:?} is wider than its picture");
                let overlay = v.overlay(0).for_render(true, false);
                if v.renderer().is_none() {
                    eprintln!("skipped: no GPU");
                    return;
                }
                let mut read = || {
                    let part = v.render_still(1., 0, true, false).expect("a picture");
                    assert_eq!((part.width, part.height), WANT);
                    let r = v.win.renderer.as_mut().unwrap();
                    let px = size(DevicePixels(all.0 as i32), DevicePixels(all.1 as i32));
                    let of_all = r.picture(&v.scene, &v.win.camera, &overlay, px);
                    let ready = !r.env_pending() && !r.uploading();
                    (part.read().unwrap(), of_all.read().unwrap(), ready)
                };
                let (part, of_all, _) = (0..500)
                    .map(|_| {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        read()
                    })
                    .find(|got| got.2)
                    .expect("the room is baked");
                let (x0, y0) = (((all.0 - WANT.0) / 2) as usize, ((all.1 - WANT.1) / 2) as usize);
                let (w, row) = (WANT.0 as usize * 4, all.0 as usize * 4);
                for (y, line) in part.chunks_exact(w).enumerate() {
                    let at = (y0 + y) * row + x0 * 4;
                    assert!(line == &of_all[at..at + w], "row {y} in {projection:?}");
                }
                assert!(part.chunks_exact(4).any(|p| p != &part[..4]), "the block is in it");
            })
        });
    }
}

#[test]
fn the_lines_of_the_frame_stop_at_the_panels() {
    assert_eq!(uncovered(10., 90., vec![]), [(10., 90.)]);
    assert_eq!(uncovered(10., 90., vec![(60., 70.), (0., 30.)]), [(30., 60.), (70., 90.)]);
    assert_eq!(uncovered(10., 90., vec![(20., 50.), (30., 40.), (80., 200.)]), [(10., 20.), (50., 80.)]);
    assert_eq!(uncovered(10., 90., vec![(95., 200.), (-20., 5.)]), [(10., 90.)]);
    assert!(uncovered(10., 90., vec![(0., 100.)]).is_empty());
}
