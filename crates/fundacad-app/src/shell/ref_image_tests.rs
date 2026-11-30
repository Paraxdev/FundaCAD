use super::opacity_at;
use crate::refimage::MIN_OPACITY;

#[test]
fn the_slider_maps_its_track_to_the_opacity_range() {
    assert_eq!(opacity_at(10., 10., 100.), MIN_OPACITY);
    assert_eq!(opacity_at(110., 10., 100.), 1.);
    assert_eq!(opacity_at(-50., 10., 100.), MIN_OPACITY);
    assert_eq!(opacity_at(500., 10., 100.), 1.);
    let mid = opacity_at(60., 10., 100.);
    assert!((mid - (MIN_OPACITY + 1.) / 2.).abs() < 1e-6);
}
