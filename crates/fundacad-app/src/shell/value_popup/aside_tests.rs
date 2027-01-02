use super::*;
use crate::viewport::box_press::Handles;

fn stage(w: f32, h: f32) -> Stage {
    Stage { lo: Vec2::splat(8.), hi: Vec2::new(w, h) - 8., avoid: Vec::new() }
}

/// A handle anywhere in the view, pulled any way, leaves the box room off it and off its way.
#[test]
fn the_box_finds_room_by_a_handle_at_any_edge_or_corner() {
    for (w, h) in [(412., 760.), (760., 412.)] {
        let stage = stage(w, h);
        for size in [Vec2::new(256., 52.), Vec2::new(200., 104.)] {
            for (x, y) in (0..=4).flat_map(|i| (0..=4).map(move |j| (i as f32 / 4., j as f32 / 4.))) {
                for turn in 0..8 {
                    let root = Vec2::new(20. + x * (w - 40.), 20. + y * (h - 40.));
                    let lines = vec![vec![root, root + Vec2::from_angle(turn as f32 * 0.785) * 46.]];
                    let at = find(size, &lines, &stage).unwrap();
                    assert_eq!(at, stage.clamp(at, size), "{root} {turn}: {at}");
                    let (tip, d) = way(&lines[0]).unwrap();
                    let on = apart((at, at + size), root, tip);
                    assert!(on >= compact::TARGET, "{root} {turn}: {on} px off the handle, at {at}");
                    let on = apart((at, at + size), tip, tip + d * 120.);
                    assert!(on >= KEEP, "{root} {turn}: {on} px off the way it is pulled, at {at}");
                }
            }
        }
    }
}

#[test]
fn the_box_stays_while_the_handle_is_held_and_after_it_as_long_as_it_covers_nothing() {
    let (stage, size) = (stage(412., 760.), Some(Vec2::new(256., 52.)));
    let by = |x: f32, y: f32, held| Handles { lines: vec![vec![Vec2::new(x, y), Vec2::new(x, y + 46.)]], held };
    let first = settle(None, size, &by(200., 400., false), &stage).unwrap();
    let held = settle(Some(first), size, &by(200., 520., true), &stage).unwrap();
    assert_eq!(held.at, first.at);
    let after = settle(Some(held), size, &by(200., 520., false), &stage).unwrap();
    assert_eq!(after.at, first.at);
    let turned = settle(Some(after), size, &by(206., 510., false), &stage).unwrap();
    assert_eq!(turned.at, stage.clamp(first.at + Vec2::new(6., -10.), size.unwrap()));
}
