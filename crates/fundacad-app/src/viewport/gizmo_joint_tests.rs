use glam::DVec3;

use super::*;

#[test]
fn the_handles_stand_the_offset_along_the_axis_with_a_square_zero() {
    let (origin, dir) = (DVec3::new(3.0, -2.0, 5.0), DVec3::new(1.0, 2.0, 2.0) / 3.0);
    let f = frame_of((origin, dir), [-4.5, 725.0]);
    let zero = DVec3::new(-2.0, 1.0, 0.0).normalize();
    assert!((f.zero - zero).length() < 1e-12, "{}", f.zero);
    assert_eq!(f, Frame { at: origin - dir * 4.5, dir, zero: f.zero, offset: -4.5, angle: 725.0, only: None });
    let steep = DVec3::new(0.1, -0.2, 0.97).normalize();
    let f = frame_of((origin, steep), [0.0, 0.0]);
    assert!(f.zero.dot(steep).abs() < 1e-12 && (f.zero.length() - 1.0).abs() < 1e-12);
}

#[test]
fn a_slide_snaps_to_its_step_and_a_turn_by_fifteen_unless_free() {
    assert_eq!(dragged(Part::Arrow, 1.3, 4.0, 0.5, false), 5.5);
    assert_eq!(dragged(Part::Arrow, 1.3, 4.0, 0.05, true), 5.3);
    assert_eq!(dragged(Part::Arrow, 2.0, -2.1, 0.5, false), 0.0);
    assert_eq!(dragged(Part::Arc, 340.0, 63.0, 15.0, false), 405.0);
    assert_eq!(dragged(Part::Arc, -20.0, -7.12345678, 15.0, true), -27.123457);
    assert_eq!(dragged(Part::Arc, 10.0, -7.0, 15.0, false), 0.0);
}

/// What the shell's window tests press and read, see shell/joint_tool_tests.rs.
impl Viewport {
    pub(crate) fn joint_said(&self) -> Option<String> {
        self.said.clone()
    }

    pub(crate) fn joint_shown(&self) -> Option<(DVec3, DVec3)> {
        self.joint_frame().map(|f| (f.at, f.dir))
    }

    /// A press on the arrow and where it goes to slide `by` mm.
    pub(crate) fn joint_slide(&self, by: f64) -> (Point<Pixels>, Point<Pixels>) {
        let f = self.joint_frame().expect("handles");
        let on = |along: f64| self.to_screen((f.at + f.dir * along).as_vec3()).expect("on screen");
        let px = self.mm_per_px(f.at.as_vec3());
        let grip = (5..80).map(|i| i as f64 * px).find(|s| self.joint_part(&f, on(*s)) == Some(Part::Arrow));
        let grip = grip.expect("the arrow is under the cursor");
        (on(grip), on(grip + by))
    }

    /// A press on the dial's crest and the spots that turn it from there, in degrees.
    pub(crate) fn joint_turn(&self, stops: &[f64]) -> (Point<Pixels>, Vec<Point<Pixels>>) {
        let f = self.joint_frame().expect("handles");
        let (up, r) = (f.dir.cross(f.zero), 21.0 * self.mm_per_px(f.at.as_vec3()));
        let on = |deg: f64| {
            let (s, c) = deg.to_radians().sin_cos();
            self.to_screen((f.at + (f.zero * c + up * s) * r).as_vec3()).expect("on screen")
        };
        let crest = (30..150).map(f64::from).find(|d| self.joint_part(&f, on(*d)) == Some(Part::Arc));
        let crest = crest.expect("the dial is under the cursor");
        (on(crest), stops.iter().map(|d| on(crest + d)).collect())
    }

    /// Turns the view until the dial is edge on and gives the spot of its zero side.
    pub(crate) fn joint_edge_on(&mut self) -> Point<Pixels> {
        let f = self.joint_frame().expect("handles");
        let level = |yaw: f32| {
            let c = super::super::camera::Camera { yaw, pitch: 0.2, ..self.win.camera };
            (c.eye().as_dvec3() - f.at).normalize().dot(f.dir).abs()
        };
        let yaw = (0..63_000).map(|i| i as f32 * 1e-4).min_by(|a, b| level(*a).total_cmp(&level(*b))).unwrap();
        assert!(level(yaw) < 1e-3);
        (self.win.camera.yaw, self.win.camera.pitch) = (yaw, 0.2);
        let r = 21.0 * self.mm_per_px(f.at.as_vec3());
        self.to_screen((f.at + f.zero * r).as_vec3()).expect("on screen")
    }

    pub(crate) fn joint_grabbed(&self) -> bool {
        self.joint.grab.is_some()
    }
}
