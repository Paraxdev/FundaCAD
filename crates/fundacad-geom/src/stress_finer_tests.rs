use super::*;

const VOLUME: f64 = 8000.0;
const CEILING: usize = 30_000;

fn offer(wall: Option<f64>, ceiling: usize, memory: u64) -> Option<(usize, u64)> {
    let wall = wall.map(|thickness| ThinWall { thickness, at: [0.0; 3], face: 0 });
    Finer::within(VOLUME, ceiling, wall, None, memory).map(|f| (f.elements, f.seconds))
}

fn offer_graded(graded: usize, memory: u64) -> Option<(usize, u64)> {
    let wall = ThinWall { thickness: 1.3, at: [0.0; 3], face: 0 };
    Finer::within(VOLUME, CEILING, Some(wall), Some(graded), memory).map(|f| (f.elements, f.seconds))
}

fn thin(elements: usize) -> Option<(usize, u64)> {
    Some((elements, adapt::release_seconds(elements).ceil() as u64))
}

fn solid(elements: usize) -> Option<(usize, u64)> {
    Some((elements, adapt::release_compact_seconds(elements).ceil() as u64))
}

fn silent_ceiling() -> usize {
    let limits = StressLimits::default();
    limits.auto_elements.min(adapt::release_elements_within(limits.retry_seconds))
}

#[test]
fn a_lost_face_with_no_wall_is_priced_as_a_solid_part_up_to_about_twice_the_elements() {
    let twice = (TETS_PER_SIZE_CUBED * VOLUME / (size_floor(VOLUME, CEILING) * FINER_STEP).powi(3)).ceil() as usize;
    assert!((55_000..65_000).contains(&twice), "{twice}");
    assert_eq!(offer(None, CEILING, solve::FINER_MEMORY_CAP), solid(twice));
    assert_eq!(offer(None, CEILING, 2_400_000_000), solid(adapt::elements_in_compact_memory(2_400_000_000)));
    assert_eq!(offer(None, CEILING, 900_000_000), None);
}

#[test]
fn a_lost_face_with_no_wall_past_the_silent_retry_gets_no_button() {
    assert!(adapt::elements_in_compact_memory(solve::FINER_MEMORY_CAP) < silent_ceiling());
    assert_eq!(offer(None, silent_ceiling(), solve::FINER_MEMORY_CAP), None);
}

#[test]
fn a_lost_face_on_a_known_wall_is_priced_as_a_thin_walled_part() {
    let holds = adapt::elements_in_memory(solve::FINER_MEMORY_CAP);
    assert_eq!(offer(Some(50.0), silent_ceiling(), solve::FINER_MEMORY_CAP), thin(holds));
}

#[test]
fn a_wall_is_offered_its_own_elements_only_when_the_memory_holds_them() {
    let at = |t: f64| (TETS_PER_SIZE_CUBED * VOLUME / (t * WALL_SHARE * RETRY_SHRINK).powi(3)).ceil() as usize;
    assert_eq!(offer(Some(1.3), CEILING, solve::FINER_MEMORY_CAP), thin(at(1.3)));
    assert_eq!(offer(Some(1.3), CEILING, 500_000_000), None);
    assert_eq!(offer(Some(0.5), CEILING, solve::FINER_MEMORY_CAP), None);
}

#[test]
fn a_graded_mesh_is_offered_when_it_takes_less_than_the_even_one() {
    let even = offer(Some(1.3), CEILING, solve::FINER_MEMORY_CAP);
    assert!(even.unwrap().0 > 40_000);
    assert_eq!(offer_graded(40_000, solve::FINER_MEMORY_CAP), thin(40_000));
    assert_eq!(offer_graded(40_000, 500_000_000), None);
    assert_eq!(offer_graded(even.unwrap().0 + 1, solve::FINER_MEMORY_CAP), even);
    assert_eq!(offer_graded(CEILING, solve::FINER_MEMORY_CAP), even);
}

#[test]
fn the_finer_ceiling_sits_just_past_what_its_memory_holds_of_a_thin_part() {
    let holds = adapt::elements_in_memory(solve::FINER_MEMORY_CAP);
    assert!(holds < FINER_MAX_ELEMENTS && FINER_MAX_ELEMENTS < holds + holds / 5, "{holds}");
}

/// A slab of 20 x 12 x 6 mm whose end wall, 0.8 mm thick, goes on up to 12 mm.
fn slab_with_a_lip() -> SurfaceMesh {
    let outline = [[-10.0, 0.0], [10.0, 0.0], [10.0, 12.0], [9.2, 12.0], [9.2, 6.0], [-10.0, 6.0]];
    let mut m = SurfaceMesh::default();
    for y in [0.0, 12.0] {
        m.positions.extend(outline.iter().map(|p: &[f64; 2]| [p[0], y, p[1]]));
    }
    for i in 0..6 {
        let j = (i + 1) % 6;
        m.triangles.extend([[i, j + 6, j], [i, i + 6, j + 6]]);
        m.face_ids.extend([i, i]);
    }
    for t in [[0, 1, 4], [0, 4, 5], [1, 2, 3], [1, 3, 4]] {
        m.triangles.extend([t, [t[0] + 6, t[2] + 6, t[1] + 6]]);
        m.face_ids.extend([6, 7]);
    }
    m
}

#[test]
fn a_graded_mesh_without_a_held_face_leaves_the_even_retry_as_it_was() {
    let surface = slab_with_a_lip();
    let ceiling = 2 * CEILING;
    let volume = 20.0 * 12.0 * 6.0 + 0.8 * 12.0 * 6.0;
    let even = |size| tetmesh::tetrahedralize(&surface, &MeshOptions { size, max_tets: ceiling }, &mut || true);
    let retry = |held: u32| {
        let needed = NeededFaces { held: vec![held], loaded: vec![0] };
        let r = mesh_finer(&surface, volume, even(1.6), ceiling, &needed, &mut || true);
        let wall = r.wall.unwrap().thickness;
        assert!(r.again && (wall - 0.8).abs() < 1e-9);
        (r.mesh.unwrap(), wall)
    };
    assert!(even(1.6).is_err());
    let small_at_the_lip = retry(2).0 .0.tets.len();
    let ((whole, stats), wall) = retry(99);
    let by_hand = [1.0, RETRY_SHRINK].into_iter().find_map(|k| even(wall * WALL_SHARE * k).ok()).unwrap();
    assert!(small_at_the_lip * 2 < whole.tets.len(), "{small_at_the_lip} against {}", whole.tets.len());
    assert!(stats.size == by_hand.1.size && whole.nodes == by_hand.0.nodes, "{} {}", stats.size, by_hand.1.size);
}
