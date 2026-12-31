use super::*;

const ON: fn() -> bool = || false;

fn block(lo: Vec3, hi: Vec3) -> Surface {
    let p: Vec<[f32; 3]> = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] })).collect();
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let i: Vec<u32> = quads.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
    Surface::new(&p, &i).unwrap()
}

/// How far `p` is from the surface of the box, seen from outside.
fn outside(lo: Vec3, hi: Vec3, p: Vec3) -> f32 {
    (lo - p).max(p - hi).max(Vec3::ZERO).length()
}

fn spread(i: u32) -> Vec3 {
    let f = |by: f32| (i as f32 * by).fract();
    Vec3::new(f(0.754_877_7), f(0.569_840_3), f(0.438_579))
}

#[test]
fn the_distance_to_a_triangle_is_exact_beside_each_part_of_it() {
    let t = [Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.0, 4.0, 0.0)];
    let cases = [
        (Vec3::new(1.0, 1.0, 3.0), 3.0),
        (Vec3::new(-3.0, -4.0, 0.0), 5.0),
        (Vec3::new(7.0, 0.0, 4.0), 5.0),
        (Vec3::new(0.0, 6.0, 0.0), 2.0),
        (Vec3::new(2.0, -2.0, 0.0), 2.0),
        (Vec3::new(-1.0, 2.0, 0.0), 1.0),
        (Vec3::new(4.0, 4.0, 0.0), 8f32.sqrt()),
    ];
    for (p, want) in cases {
        assert!((p.distance(closest(p, &t)) - want).abs() < 1e-5, "{p}");
    }
    let flat = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
    assert!(closest(Vec3::new(0.5, 1.0, 0.0), &flat).is_finite(), "a triangle without area");
}

#[test]
fn a_surface_finds_what_going_through_each_triangle_finds() {
    let mut corners = vec![];
    for i in 0..300u32 {
        let c = spread(i) * 40.0;
        corners.extend([c, c + spread(i + 900) * 3.0, c + spread(i + 1800) * 3.0]);
    }
    let p: Vec<[f32; 3]> = corners.iter().map(|c| c.to_array()).collect();
    let i: Vec<u32> = (0..900).collect();
    let s = Surface::new(&p, &i).unwrap();
    for k in 0..200u32 {
        let at = spread(k + 77) * 60.0 - 10.0;
        let all = corners.chunks_exact(3).map(|t| at.distance(closest(at, &[t[0], t[1], t[2]])));
        let want = all.fold(f32::INFINITY, f32::min);
        assert!((s.distance(at, 1e6) - want).abs() < 1e-4, "{at}");
        assert_eq!(s.distance(at, 0.5 * want), 0.5 * want, "none within that far");
    }
}

#[test]
fn a_plate_reads_how_far_the_pin_on_it_is() {
    let plate = block(Vec3::ZERO, Vec3::new(200.0, 150.0, 10.0));
    let (lo, hi) = (Vec3::new(90.0, 70.0, 10.0), Vec3::new(98.0, 78.0, 40.0));
    let pin = block(lo, hi);
    let rows = field(&plate, &[&pin], 5.0, 8192, &ON).unwrap();
    assert!(rows.len() <= 8192 && rows.len() > 100, "{}", rows.len());
    let step = rows[0][3];
    assert!(step < 1.5, "a step of {step} mm");
    for i in 0..4000 {
        let p = (spread(i) * Vec3::new(30.0, 30.0, 0.0) + Vec3::new(80.0, 60.0, 10.0)).min(plate.hi);
        let (got, want) = (read(&rows, p).min(5.0), outside(lo, hi, p).min(5.0));
        assert!((got - want).abs() < 0.6 * step, "{p}: {got} for {want}");
    }
    assert_eq!(read(&rows, Vec3::new(3.0, 3.0, 10.0)), 5.0, "nothing near there");
}

#[test]
fn a_body_with_nothing_near_takes_no_grid() {
    let a = block(Vec3::ZERO, Vec3::splat(10.0));
    let far = block(Vec3::splat(40.0), Vec3::splat(50.0));
    assert_eq!(field(&a, &[&far], 5.0, 8192, &ON).unwrap(), NONE);
    assert_eq!(field(&a, &[], 5.0, 8192, &ON).unwrap(), NONE);
    assert_eq!(field(&a, &[&far], 100.0, 8192, &|| true), None, "stopped");
}

#[test]
fn a_grid_stays_within_its_rows_however_much_is_close() {
    let a = block(Vec3::ZERO, Vec3::new(300.0, 300.0, 5.0));
    let on = block(Vec3::new(-10.0, -10.0, 5.0), Vec3::new(310.0, 310.0, 9.0));
    for (reach, most) in [(0.5, 8192), (3.0, 2048), (400.0, 8192), (50.0, 300)] {
        let rows = field(&a, &[&on], reach, most, &ON).unwrap();
        assert!(rows.len() <= most, "{reach}: {}", rows.len());
        let last = rows[2..2 + (rows[1][0] * rows[1][1] * rows[1][2]) as usize / 4].iter().flatten();
        let last = last.fold(0.0f32, |m, v| m.max(*v));
        assert!(last > 0.0 && last as usize + BRICK <= rows.len(), "{reach}");
    }
}

#[test]
fn a_program_tells_how_far_it_looks() {
    let row = |op: f32, by: f32| [[op, 0.0, 0.0, 0.0], [by, 0.0, 0.0, 0.0]];
    let program = |steps: &[[[f32; 4]; 2]]| {
        let mut all = vec![[steps.len() as f32, 0.0, 0.0, 0.0]];
        all.extend(steps.iter().flatten());
        all
    };
    assert_eq!(reach(&[]), 0.0);
    assert_eq!(reach(&program(&[row(2.0, 30.0)])), 0.0);
    assert_eq!(reach(&program(&[row(OP_NEAR, 4.0), row(2.0, 30.0), row(OP_NEAR, 7.0)])), 7.0);
}
