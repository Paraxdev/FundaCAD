use fundacad_client::Body;
use glam::{Vec2, Vec3};

use super::*;

fn body(points: &[[f32; 3]], counts: &[u32]) -> Body {
    let mut b = Body::default();
    b.edges.points = points.iter().flatten().copied().collect();
    b.edges.counts = counts.to_vec();
    b
}

#[test]
fn splits_the_flat_array_by_count() {
    let b = body(&[[1., 2., 3.], [4., 2., 3.], [7., -1., 0.5], [7., 5., 0.5], [9., 5., 0.5]], &[2, 3]);
    assert_eq!(
        polylines(&b),
        vec![
            vec![Vec3::new(1., 2., 3.), Vec3::new(4., 2., 3.)],
            vec![Vec3::new(7., -1., 0.5), Vec3::new(7., 5., 0.5), Vec3::new(9., 5., 0.5)],
        ]
    );
    assert!(polylines(&body(&[], &[])).is_empty());
}

#[test]
fn a_count_past_the_points_stops_there() {
    let b = body(&[[1., 2., 3.], [4., 2., 3.]], &[2, 4]);
    assert_eq!(polylines(&b).len(), 1);
}

#[test]
fn the_midpoint_is_halfway_by_length() {
    let bent = [Vec3::new(3., 1., 2.), Vec3::new(3., 7., 2.), Vec3::new(5., 7., 2.)];
    assert!(midpoint(&bent).unwrap().abs_diff_eq(Vec3::new(3., 5., 2.), 1e-5));
    assert_eq!(midpoint(&[Vec3::new(2., -1., 4.)]), Some(Vec3::new(2., -1., 4.)));
    assert_eq!(midpoint(&[]), None);
}

#[test]
fn takes_the_nearest_edge_within_reach() {
    // Screen is the world's x and y, z behind the camera when negative.
    let project = |p: Vec3| (p.z >= 0.0).then(|| Vec2::new(p.x, p.y));
    let lines = vec![
        vec![Vec3::new(10., 10., 1.), Vec3::new(30., 10., 1.)],
        vec![Vec3::new(10., 14., 1.), Vec3::new(30., 14., 1.)],
        vec![Vec3::new(20., 12., -1.), Vec3::new(21., 12., -1.)],
    ];
    let near = |x: f32, y: f32| nearest(&lines, project, Vec2::new(x, y), 6.);
    let at = |x: f32, y: f32, edge: usize, p: Vec3| {
        let n = near(x, y).unwrap();
        assert_eq!((n.edge, n.distance), (edge, 1.0));
        assert!(n.point.abs_diff_eq(p, 1e-4), "{:?}", n.point);
    };
    at(17., 13., 1, Vec3::new(17., 14., 1.));
    at(17., 11., 0, Vec3::new(17., 10., 1.));
    assert_eq!(nearest(&lines, project, Vec2::new(17., 30.), 6.), None);
    assert_eq!(nearest(&[], project, Vec2::new(17., 13.), 6.), None);
}

#[test]
fn a_straight_edge_gives_its_direction_and_a_bent_one_none() {
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    assert_eq!(straight(&[v(2.0, -1.0, 5.0), v(2.0, 3.0, 8.0)]), Some(v(0.0, 0.8, 0.6)));
    assert_eq!(straight(&[v(3.0, 1.0, -2.0), v(5.0, 1.0, -2.0), v(9.0, 1.0, -2.0)]), Some(v(1.0, 0.0, 0.0)));
    assert_eq!(straight(&[v(3.0, 1.0, -2.0), v(5.0, 1.5, -2.0), v(9.0, 1.0, -2.0)]), None);
    assert_eq!(straight(&[v(3.0, 1.0, -2.0), v(3.0, 1.0, -2.0)]), None);
    assert_eq!(straight(&[v(3.0, 1.0, -2.0)]), None);
    assert_eq!(straight(&[]), None);
}

#[test]
fn a_smooth_edge_ranks_six_pixels_further_than_it_is() {
    let near = |edge: usize, distance: f32| Near { edge, distance, point: Vec3::ZERO };
    assert_eq!(rank(&near(0, 2.0), &[1]), 2.0);
    assert_eq!(rank(&near(1, 2.0), &[1]), 8.0);
    assert!(rank(&near(0, 7.0), &[1]) < rank(&near(1, 2.0), &[1]), "a sharp edge up to six pixels further wins");
}

#[test]
fn the_point_found_on_an_edge_seen_in_perspective_lies_under_the_cursor() {
    // A pinhole looking down -Z from the origin, the edge running away from it.
    let project = |p: Vec3| (p.z < -1e-3).then(|| Vec2::new(p.x / -p.z, p.y / -p.z) * 500.0);
    let line = vec![Vec3::new(1.0, -1.0, -2.0), Vec3::new(1.0, -1.0, -40.0)];
    let cursor = project(Vec3::new(1.0, -1.0, -6.0)).unwrap();
    let near = within(&[line], project, cursor, 6.0);
    assert_eq!(near.len(), 1);
    assert!((near[0].point.z + 6.0).abs() < 1e-3, "{:?}", near[0].point);
}

fn perspective() -> impl Fn(Vec3) -> Option<Vec2> {
    let eye = Vec3::new(14.0, -31.0, 22.0);
    let m = glam::Mat4::perspective_rh(0.9, 1.6, 0.1, 500.0)
        * glam::Mat4::look_at_rh(eye, Vec3::new(3.0, 2.0, 1.0), Vec3::Z);
    move |p: Vec3| {
        let c = m * p.extend(1.0);
        (c.w > 1e-6).then(|| Vec2::new((c.x / c.w + 1.0) * 800.0, (1.0 - c.y / c.w) * 500.0))
    }
}

#[test]
fn a_box_far_from_the_cursor_is_culled_and_one_within_reach_is_not() {
    let project = perspective();
    let lines = vec![
        vec![Vec3::new(1.5, -2.0, 0.7), Vec3::new(6.0, 1.0, 3.2), Vec3::new(4.5, 5.5, 2.0)],
        vec![Vec3::new(-3.0, 4.0, 1.0), Vec3::new(-1.0, 4.5, 6.0)],
    ];
    let (lo, hi) = span_of(&lines).unwrap();
    assert_eq!((lo, hi), (Vec3::new(-3.0, -2.0, 0.7), Vec3::new(6.0, 5.5, 6.0)));
    let corners: Vec<Vec2> = (0..8)
        .map(|k| project(Vec3::new([lo.x, hi.x][k & 1], [lo.y, hi.y][k >> 1 & 1], [lo.z, hi.z][k >> 2])).unwrap())
        .collect();
    let right = corners.iter().map(|p| p.x).fold(f32::MIN, f32::max);
    let y = corners.iter().map(|p| p.y).sum::<f32>() / 8.0;
    assert!(box_near(lo, hi, &project, Vec2::new(right - 20.0, y), 8.0));
    assert!(box_near(lo, hi, &project, Vec2::new(right + 8.0, y), 8.0));
    assert!(!box_near(lo, hi, &project, Vec2::new(right + 9.0, y), 8.0));
    assert!(!box_near(lo, hi, &project, Vec2::new(right + 300.0, y + 40.0), 8.0));
    assert_eq!(span_of(&[]), None);
}

#[test]
fn a_box_reaching_behind_the_camera_is_never_culled() {
    let project = perspective();
    assert!(box_near(
        Vec3::new(10.0, -40.0, 20.0),
        Vec3::new(18.0, -20.0, 25.0),
        &project,
        Vec2::new(-900.0, 4000.0),
        8.0
    ));
}

#[test]
fn the_cull_never_drops_an_edge_within_reaches() {
    let project = perspective();
    let lines = vec![
        vec![Vec3::new(1.5, -2.0, 0.7), Vec3::new(6.0, 1.0, 3.2), Vec3::new(4.5, 5.5, 2.0)],
        vec![Vec3::new(-3.0, 4.0, 1.0), Vec3::new(-1.0, 4.5, 6.0)],
    ];
    let (lo, hi) = span_of(&lines).unwrap();
    let mut found = 0;
    for i in 0..80 {
        for j in 0..50 {
            let cursor = Vec2::new(i as f32 * 20.3, j as f32 * 20.7);
            if !within(&lines, &project, cursor, 8.0).is_empty() {
                found += 1;
                assert!(box_near(lo, hi, &project, cursor, 8.0), "{cursor}");
            }
        }
    }
    assert!(found > 5, "{found}");
}

#[test]
fn the_band_is_fc1s_three_px_narrowed_on_a_small_face() {
    let got: Vec<f32> =
        [None, Some(f32::NAN), Some(400.0), Some(15.0), Some(14.0), Some(7.5), Some(3.75), Some(2.0), Some(0.0)]
            .into_iter()
            .map(band_px)
            .collect();
    assert_eq!(got, vec![3.0, 3.0, 3.0, 3.0, 2.8, 1.5, 0.75, 0.75, 0.75]);
}

#[test]
fn a_foreshortened_edge_gets_up_to_six_px_more_and_a_smooth_one_at_most_one() {
    let boost: Vec<f32> = [None, Some(40.0), Some(15.0), Some(12.0), Some(7.5), Some(0.0), Some(-3.0)]
        .into_iter()
        .map(short_boost_px)
        .collect();
    assert_eq!(boost, vec![0.0, 0.0, 0.0, 1.1999999, 3.0, 6.0, 6.0]);
    assert_eq!(
        [band_for(3.0, 1.2, false), band_for(3.0, 1.2, true), band_for(0.75, 6.0, true), band_for(2.2, 0.0, false)],
        [4.2, 1.0, 0.75, 2.2]
    );
}

#[test]
fn an_edge_is_occluded_past_two_thousandths_of_the_diagonal_behind_the_surface() {
    let d = 860.0;
    let cases = [
        occluded(101.7, Some(100.0), d),
        occluded(101.73, Some(100.0), d),
        occluded(108.0, Some(100.0), d),
        occluded(108.0, None, d),
        occluded(f32::INFINITY, Some(100.0), d),
        occluded(100.5, Some(100.0), 0.0),
        occluded(42.0, Some(57.0), d),
    ];
    assert_eq!(cases, [false, true, true, false, false, true, false]);
}

#[test]
fn samples_spread_over_the_whole_range() {
    assert_eq!(sample_indices(0, 4), Vec::<usize>::new());
    assert_eq!(sample_indices(3, 4), vec![0, 1, 2]);
    assert_eq!(sample_indices(10, 4), vec![0, 2, 5, 7]);
    assert_eq!(screen_extent([]), None);
    assert_eq!(
        screen_extent([Vec2::new(3.0, 7.0), Vec2::new(11.0, 4.5), Vec2::new(f32::NAN, 0.0), Vec2::new(5.0, 9.5)]),
        Some((5.0, 8.0))
    );
}

#[test]
fn edges_found_group_by_group_match_the_whole_scan() {
    let project = perspective();
    let lines: Vec<Vec<Vec3>> = (0..100)
        .map(|i| {
            let a = Vec3::new((i % 10) as f32 * 1.3 - 6.0, (i / 10) as f32 * 1.1 - 5.0, (i % 7) as f32 * 0.4);
            vec![a, a + Vec3::new(0.9, 0.3, 0.5), a + Vec3::new(1.2, 1.0, 0.2)]
        })
        .collect();
    let groups = groups(&lines);
    assert_eq!(groups.len(), 4);
    let mut found = 0;
    for i in 0..80 {
        for j in 0..50 {
            let cursor = Vec2::new(i as f32 * 20.3, j as f32 * 20.7);
            let whole = within(&lines, &project, cursor, 8.0);
            let mut grouped = Vec::new();
            for g in &groups {
                if !near_box(box_on_screen(g.lo, g.hi, &project), cursor, 8.0) {
                    continue;
                }
                let part = &lines[g.lines.clone()];
                let shot = on_screen(part, &project);
                let near = within_on_screen(part, &shot, &project, cursor, 8.0);
                grouped.extend(near.into_iter().map(|n| Near { edge: n.edge + g.lines.start, ..n }));
            }
            assert_eq!(grouped, whole, "{cursor}");
            found += whole.len();
        }
    }
    assert!(found > 50, "{found}");
}
