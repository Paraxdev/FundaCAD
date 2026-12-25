use std::f32::consts::{FRAC_PI_2, TAU};

use glam::Vec3;

use super::standard_view;

fn eye(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin()) * 73.5
}

#[test]
fn a_view_square_to_a_side_or_isometric_has_a_name_and_one_a_few_degrees_off_has_none() {
    use crate::viewport::views::View;
    let named = [
        (View::Front, "front"),
        (View::Back, "back"),
        (View::Left, "left"),
        (View::Right, "right"),
        (View::Top, "top"),
        (View::Bottom, "bottom"),
        (View::Iso, "iso"),
    ];
    for (view, name) in named {
        let (yaw, pitch) = view.angles();
        assert_eq!(standard_view(eye(yaw, pitch)), Some(name));
        assert_eq!(standard_view(eye(yaw + TAU, pitch)), Some(name), "{name} a turn on");
        let off = if pitch.abs() > 1.5 { pitch - pitch.signum() * 0.09 } else { pitch + 0.09 };
        assert_eq!(standard_view(eye(yaw, off)), None, "{name} five degrees off");
    }
    assert_eq!(standard_view(eye(0.4, FRAC_PI_2 - 0.6)), None);
    assert_eq!(standard_view(Vec3::ZERO), None);
}
