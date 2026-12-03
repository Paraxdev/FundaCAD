use glam::{DVec2, DVec3};
use serde_json::json;

use super::*;

const CENTRE: DVec2 = DVec2::new(400.0, 300.0);

/// A parallel view at one world unit a pixel toward `to_eye`, Z up unless looking along Z, the origin at `CENTRE`.
fn parallel(to_eye: DVec3) -> (Vec<PlaneOnScreen>, [Option<DVec2>; 3]) {
    let d = to_eye.normalize();
    let up0 = if d.z.abs() > 0.999 { DVec3::Y } else { DVec3::Z };
    let right = up0.cross(d).normalize();
    let up = d.cross(right);
    let tiles = tiles_on_screen(1.0, d, true, |p| Some(CENTRE + DVec2::new(p.dot(right), -p.dot(up)))).unwrap();
    let labels = place_labels(&tiles, LABEL_BOX_PX);
    (tiles, labels)
}

fn pick(tiles: &[PlaneOnScreen], labels: &[Option<DVec2>; 3], x: f64, y: f64) -> Option<PlaneHit> {
    pick_plane_on_screen(tiles, labels, CENTRE + DVec2::new(x, y), HIT_MIN_PX, LABEL_BOX_PX)
}

#[test]
fn each_tile_sits_in_the_positive_quadrant_of_its_axes_a_gap_off_both_arrows() {
    let poses = [0, 1, 2].map(tile_pose);
    assert_eq!(
        poses,
        [
            TilePose { centre: DVec3::new(42.0, 42.0, 0.0), u: DVec3::X, v: DVec3::Y, normal: DVec3::Z },
            TilePose { centre: DVec3::new(42.0, 0.0, 42.0), u: DVec3::X, v: DVec3::Z, normal: -DVec3::Y },
            TilePose { centre: DVec3::new(0.0, 42.0, 42.0), u: DVec3::Y, v: DVec3::Z, normal: DVec3::X },
        ]
    );
}

#[test]
fn a_tile_takes_the_colour_of_its_normal_axis_and_its_rim_mixes_in_the_ink() {
    assert_eq!([0, 1, 2].map(tile_colour), [0x4d8dff, 0x46d97a, 0xff5a5a]);
    assert_eq!(rim_colour(0, NOIR_TEXT), 0x91b5f4);
    assert_eq!(mix_hex(0x102030, 0xf0e0d0, 0.25), 0x485058);
}

#[test]
fn the_name_ink_is_whichever_of_text_and_ground_reads_on_the_ground_drawn() {
    assert_eq!(label_ink(0x0b0912, NOIR_TEXT, NOIR_GROUND), NOIR_TEXT);
    assert_eq!(label_ink(0xeeeeee, 0x1a1a1a, 0xfafafa), 0x1a1a1a);
    assert_eq!(label_ink(0xeeeeee, 0xfafafa, 0x1a1a1a), 0x1a1a1a);
}

#[test]
fn hovering_one_tile_lights_it_and_dims_the_other_two() {
    use TileState::*;
    assert_eq!(tile_states(None), [Idle, Idle, Idle]);
    assert_eq!(tile_states(Some(0)), [Hot, Dim, Dim]);
    assert_eq!(tile_states(Some(2)), [Dim, Dim, Hot]);
    assert_eq!(
        [Idle, Dim, Hot].map(TileState::look),
        [
            Look { fill: 0.16, rim: 0.65, label: 0.8 },
            Look { fill: 0.12, rim: 0.45, label: 0.6 },
            Look { fill: 0.32, rim: 1.0, label: 1.0 },
        ]
    );
}

#[test]
fn the_triad_shares_the_tile_floor_only_while_the_tiles_show() {
    assert_eq!([triad_min_scale(true), triad_min_scale(false)], [0.65, 0.3]);
}

#[test]
fn the_outline_is_a_64_px_squircle_with_27_px_corners_and_the_rim_insets_it() {
    let o = tile_outline(CORNER_SEGMENTS, 0.0);
    assert_eq!(o.len(), 4 * (CORNER_SEGMENTS + 1));
    assert_eq!([o[0], o[CORNER_SEGMENTS]], [DVec2::new(5.0, -32.0), DVec2::new(32.0, -5.0)]);
    assert!(o.iter().all(|p| p.x.abs() <= 32.0 + 1e-12 && p.y.abs() <= 32.0 + 1e-12));
    // A squircle corner bulges past a circle's: its middle sits 0.8409 of the leg from the corner centre, not 0.7071.
    let k = 5.0 + 27.0 * 0.5f64.powf(-0.25) * std::f64::consts::FRAC_1_SQRT_2;
    assert!(o[CORNER_SEGMENTS / 2].distance(DVec2::new(k, -k)) < 1e-9, "{:?}", o[CORNER_SEGMENTS / 2]);
    let rim = tile_outline(CORNER_SEGMENTS, RIM_PX);
    assert_eq!(rim[0], DVec2::new(5.0, -30.5));
    // At a half size leg two corners share their tangent point, so it is not listed twice.
    assert_eq!(rounded_square(10.0, 5.0, SQUIRCLE_EXPONENT, 2).len(), 8);
    assert_eq!(rounded_square(10.0, 0.0, SQUIRCLE_EXPONENT, 2).len(), 4);
}

#[test]
fn seen_from_the_front_the_edge_on_xy_tile_is_still_taken_by_its_pad_and_its_name() {
    let (tiles, labels) = parallel(-DVec3::Y);
    // XZ is in front and named at its centre, the thin XY and YZ have theirs beside their lines away from it.
    assert_eq!(
        labels,
        [
            Some(CENTRE + DVec2::new(42.0, 13.0)),
            Some(CENTRE + DVec2::new(42.0, -42.0)),
            Some(CENTRE + DVec2::new(-21.0, -42.0))
        ]
    );
    assert_eq!(pick(&tiles, &labels, 42.0, 10.0), Some(PlaneHit { plane: 0, distance: 0.0, part: HitPart::Label }));
    let hit = pick(&tiles, &labels, 70.0, 30.0).unwrap();
    assert_eq!((hit.plane, hit.part), (0, HitPart::Pad));
    assert!((hit.distance - 117f64.sqrt()).abs() < 1e-9, "{}", hit.distance);
    assert_eq!(pick(&tiles, &labels, 66.0, -60.0), Some(PlaneHit { plane: 1, distance: 0.0, part: HitPart::Tile }));
    assert_eq!(pick(&tiles, &labels, -21.0, -60.0).map(|h| h.plane), Some(2));
    assert_eq!(pick(&tiles, &labels, 300.0, 250.0), None);
}

#[test]
fn from_the_top_only_xy_shows_its_face_and_the_others_keep_a_finger_sized_pad() {
    let (tiles, labels) = parallel(DVec3::Z);
    assert_eq!(pick(&tiles, &labels, 66.0, -60.0).map(|h| (h.plane, h.part)), Some((0, HitPart::Tile)));
    let facing: Vec<f64> = tiles.iter().map(|t| t.facing).collect();
    assert_eq!(facing, vec![1.0, 0.0, 0.0]);
    assert_eq!(tiles.iter().map(|t| t.front).collect::<Vec<_>>(), vec![false, false, false]);
}

#[test]
fn a_name_box_takes_its_plane_ahead_of_a_tile_drawn_under_it() {
    let square = |plane, c: DVec2, front| PlaneOnScreen {
        plane,
        centre: c,
        outline: tile_outline(PICK_SEGMENTS, 0.0).iter().map(|q| c + *q).collect(),
        su: DVec2::new(32.0, 0.0),
        sv: DVec2::new(0.0, 32.0),
        facing: 0.7,
        front,
    };
    let tiles = vec![square(0, DVec2::new(130.0, 95.0), true), square(1, DVec2::new(150.0, 105.0), false)];
    let labels = [Some(DVec2::new(130.0, 95.0)), Some(DVec2::new(160.0, 110.0)), None];
    let on = |x, y| pick_plane_on_screen(&tiles, &labels, DVec2::new(x, y), HIT_MIN_PX, LABEL_BOX_PX);
    assert_eq!(on(161.0, 112.0), Some(PlaneHit { plane: 1, distance: 0.0, part: HitPart::Label }));
    assert_eq!(on(140.0, 120.0).map(|h| (h.plane, h.part)), Some((1, HitPart::Tile)));
    // Inside both tiles and no name: the one in front is taken.
    assert_eq!(on(125.0, 122.0).map(|h| (h.plane, h.part)), Some((0, HitPart::Tile)));
    assert_eq!(polygon_distance(DVec2::new(0.0, 0.0), &[]), f64::INFINITY);
}

fn tilted(axis: DVec3, deg: f64) -> DVec3 {
    let p = if axis.z.abs() > 0.5 { DVec3::new(0.6, 0.8, 0.0) } else { DVec3::new(0.0, 0.0, 1.0) };
    let p = (p - axis * p.dot(axis)).normalize();
    axis * deg.to_radians().cos() + p * deg.to_radians().sin()
}

#[test]
fn a_view_square_to_a_side_snaps_to_that_plane_facing_the_eye_within_half_a_degree() {
    let sides = [DVec3::Z, -DVec3::Z, -DVec3::Y, DVec3::Y, DVec3::X, -DVec3::X];
    for s in sides {
        assert_eq!(snapped_normal(s * 7.5), Some(s), "{s}");
        assert_eq!(snapped_normal(tilted(s, 0.49)), Some(s), "{s}");
        assert_eq!(snapped_normal(tilted(s, SNAP_DEG)), Some(s), "{s} at the boundary");
        assert_eq!(snapped_normal(tilted(s, 0.51)), None, "{s}");
    }
}

#[test]
fn a_slanted_view_does_not_snap() {
    assert_eq!(snapped_normal(DVec3::new(1.0, -1.0, 1.0)), None);
    let (yaw, pitch) = (30f64.to_radians(), 20f64.to_radians());
    assert_eq!(snapped_normal(DVec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin())), None);
    assert_eq!(snapped_normal(DVec3::ZERO), None);
}

#[test]
fn a_snapped_plane_keeps_its_name_or_faces_the_eye_with_x_to_the_right() {
    assert_eq!(snapped_spec(DVec3::Z, DVec3::X), json!("XY"));
    assert_eq!(snapped_spec(-DVec3::Y, DVec3::X), json!("XZ"));
    assert_eq!(snapped_spec(DVec3::X, DVec3::Y), json!("YZ"));
    let spec = |n: [f64; 3], x: [f64; 3]| json!({"origin": [0.0, 0.0, 0.0], "normal": n, "xdir": x});
    assert_eq!(snapped_spec(-DVec3::Z, DVec3::new(0.9, 0.1, 0.0)), spec([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]));
    assert_eq!(snapped_spec(DVec3::Y, -DVec3::X), spec([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]));
    assert_eq!(snapped_spec(-DVec3::X, -DVec3::Y), spec([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]));
}
