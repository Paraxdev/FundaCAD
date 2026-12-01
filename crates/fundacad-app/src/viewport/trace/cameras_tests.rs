use std::collections::VecDeque;

use super::trim_cameras;

#[test]
fn trimming_keeps_the_camera_of_the_frame_on_screen() {
    let mut cameras: VecDeque<(u64, u64)> = (1..=5).map(|m| (m, m * 10)).collect();
    trim_cameras(&mut cameras, 2, Some(1));
    assert_eq!(cameras, VecDeque::from([(1, 10), (5, 50)]));
}

#[test]
fn trimming_drops_the_oldest_with_no_frame_shown() {
    let mut cameras: VecDeque<(u64, u64)> = (1..=5).map(|m| (m, m)).collect();
    trim_cameras(&mut cameras, 3, None);
    assert_eq!(cameras, VecDeque::from([(3, 3), (4, 4), (5, 5)]));
}
