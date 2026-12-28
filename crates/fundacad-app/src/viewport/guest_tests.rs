use glam::{Vec2, Vec3};

use super::{frame, picture, MOST};
use crate::plugins::shapes::tests::boxed;
use crate::plugins::shapes::Shape;
use crate::viewport::camera::Camera;
use crate::viewport::placing::Placement;

const AREA: Vec2 = Vec2::new(900.0, 600.0);

fn shape(lo: Vec3, hi: Vec3) -> Shape {
    Shape::new(boxed(lo, hi), vec![])
}

#[test]
fn a_part_turns_about_its_axis_as_the_engine_will_place_it() {
    for (z, x) in [
        (Vec3::Z, Vec3::X),
        (-Vec3::Z, -Vec3::X),
        (Vec3::X, Vec3::Z),
        (-Vec3::X, -Vec3::Z),
        (Vec3::Y, Vec3::Z),
        (-Vec3::Y, -Vec3::Z),
    ] {
        let m = frame(z);
        assert!(m.x_axis.distance(x) < 1e-6, "along {z} its X is {}", m.x_axis);
    }
    for z in [Vec3::new(1.0, 2.0, 3.0), Vec3::new(-3.0, 1.0, -2.0), Vec3::new(2.0, -3.0, 1.0)] {
        let z = z.normalize();
        let m = frame(z);
        assert!((m.determinant() - 1.0).abs() < 1e-5 && m.z_axis == z);
        assert!((m.transpose() * m).abs_diff_eq(glam::Mat3::IDENTITY, 1e-5));
    }
}

#[test]
fn the_part_is_drawn_where_the_camera_sees_it_stand() {
    let camera = Camera::default();
    let s = shape(Vec3::new(-6.0, -4.0, -9.0), Vec3::new(6.0, 4.0, 5.0));
    let place = Placement { origin: Vec3::new(12.0, -7.0, 3.0), z: Vec3::Y };
    let (at, size, w, h, rgba) = picture(&s, place, false, &camera, AREA, 1.0).unwrap();
    assert_eq!(rgba.len(), w * h * 4);
    let turn = frame(place.z);
    let seen: Vec<Vec2> =
        s.mesh.positions.iter().map(|p| camera.pixel(place.origin + turn * *p, AREA).unwrap()).collect();
    let (lo, hi) = seen.iter().fold((AREA, Vec2::ZERO), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    assert!((at - lo).abs().max_element() < 4.0 && (at + size - hi).abs().max_element() < 4.0, "{at} {size}");
    let middle = camera.pixel(place.origin + turn * Vec3::new(0.0, 0.0, -2.0), AREA).unwrap();
    let q = (middle - at) * Vec2::new(w as f32, h as f32) / size;
    assert_eq!(rgba[(q.y as usize * w + q.x as usize) * 4 + 3], 255, "its middle is solid");
}

#[test]
fn what_goes_into_the_face_is_faint_and_only_on_a_face() {
    let camera = Camera::default();
    let s = shape(Vec3::new(-5.0, -5.0, -20.0), Vec3::new(5.0, 5.0, 6.0));
    let place = Placement { origin: Vec3::ZERO, z: Vec3::Z };
    let look = |sunk| {
        let (at, size, w, h, rgba) = picture(&s, place, sunk, &camera, AREA, 1.0).unwrap();
        let camera = camera.clone();
        move |p: Vec3| {
            let q = (camera.pixel(p, AREA).unwrap() - at) * Vec2::new(w as f32, h as f32) / size;
            rgba[(q.y as usize * w + q.x as usize) * 4 + 3]
        }
    };
    let (above, below) = (Vec3::new(0.0, 0.0, 6.0), Vec3::new(0.0, 0.0, -12.0));
    let on_a_face = look(true);
    assert_eq!(on_a_face(above), 255);
    assert!((60..100).contains(&on_a_face(below)), "{}", on_a_face(below));
    assert_eq!(look(false)(below), 255, "on the floor all of it shows");
}

#[test]
fn a_part_out_of_sight_draws_nothing_and_a_close_one_stays_small() {
    let camera = Camera::default();
    let s = shape(Vec3::splat(-5.0), Vec3::splat(5.0));
    let toward = (camera.eye() - camera.target).normalize();
    let at = |origin| picture(&s, Placement { origin, z: Vec3::Z }, false, &camera, AREA, 2.0);
    assert!(at(camera.eye() + toward * 50.0).is_none(), "behind the eye");
    assert!(at(Vec3::Z * 1e5).is_none(), "above the view");
    let (.., w, h, _) = at(camera.eye() - toward * 25.0).unwrap();
    assert!(w.max(h) as f32 <= MOST + 1.0, "{w} by {h}");
}
