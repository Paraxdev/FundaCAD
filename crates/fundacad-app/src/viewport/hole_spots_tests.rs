use glam::DVec3;

use super::*;

const NORMAL: DVec3 = DVec3::new(0.0, -0.6, 0.8);
const ORIGIN: DVec3 = DVec3::new(10.0, -20.0, 30.0);

/// The face's directions for `NORMAL`: level X, then up the slope.
fn axes() -> (DVec3, DVec3) {
    (DVec3::X, DVec3::new(0.0, 0.8, 0.6))
}

fn ring(points: &[(f64, f64)]) -> Ring {
    let (x, y) = axes();
    Ring { points: points.iter().map(|(a, b)| ORIGIN + x * *a + y * *b).collect(), joints: Vec::new() }
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

#[test]
fn the_frame_stands_at_the_middle_of_the_outer_ring_whatever_is_cut_in_it() {
    let (x, y) = axes();
    let outer = [(2.0, 1.0), (22.0, 1.0), (22.0, 11.0), (2.0, 11.0)];
    let mut back = outer;
    back.reverse();
    let hole = [(3.0, 2.0), (3.0, 5.0), (6.0, 5.0), (6.0, 2.0)];
    for rings in [vec![ring(&outer)], vec![ring(&hole), ring(&outer)], vec![ring(&back), ring(&hole)]] {
        let f = frame_of(&rings, NORMAL.as_vec3()).unwrap();
        assert!(near(f.centre, ORIGIN + x * 12.0 + y * 6.0), "{f:?}");
        assert!(near(f.x, x) && near(f.y, y) && near(f.normal, NORMAL), "{f:?}");
    }
    assert_eq!(frame_of(&[], NORMAL.as_vec3()), None);
    assert_eq!(frame_of(&[ring(&[(1.0, 1.0), (5.0, 5.0)])], NORMAL.as_vec3()), None);
}

#[test]
fn an_l_shaped_face_is_centred_by_its_area() {
    let (x, y) = axes();
    // 10 x 4 below 4 x 6: areas 40 and 24 at (5, 2) and (2, 7).
    let l = ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (4.0, 4.0), (4.0, 10.0), (0.0, 10.0)]);
    let f = frame_of(&[l], NORMAL.as_vec3()).unwrap();
    assert!(near(f.centre, ORIGIN + x * (248.0 / 64.0) + y * (248.0 / 64.0)), "{f:?}");
}

#[test]
fn a_moved_spot_reads_back_its_offset_and_keeps_its_height() {
    let f = frame_of(&[ring(&[(2.0, 1.0), (22.0, 1.0), (22.0, 11.0), (2.0, 11.0)])], NORMAL.as_vec3()).unwrap();
    let p = f.centre + f.x * 3.0 - f.y * 2.0 + f.normal * 0.5;
    let q = f.moved(p, [-7.5, 4.25]);
    let [x, y] = f.offset(q);
    assert!((x + 7.5).abs() < 1e-9 && (y - 4.25).abs() < 1e-9);
    assert!(((q - f.centre).dot(f.normal) - 0.5).abs() < 1e-9);
}

#[test]
fn a_spot_is_written_with_four_decimals_and_no_negative_zero() {
    let at = DVec3::new(-0.00001, 1.234_56, -7.000_04);
    assert_eq!(entry(at).to_string(), "[0.0,1.2346,-7.0]");
    assert_eq!(spot(&entry(at)), Some(DVec3::new(0.0, 1.2346, -7.0)));
    assert_eq!((spot(&json!([1.0, 2.0])), spot(&json!("p"))), (None, None));
    assert_eq!((snap(7.4, 2.0), snap(-7.4, 0.0)), (8.0, -7.4));
}
