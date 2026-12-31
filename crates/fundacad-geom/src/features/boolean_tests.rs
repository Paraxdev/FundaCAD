use super::*;
use crate::kernel::KernelError;
use std::cell::Cell;

#[test]
fn a_sliced_retry_the_kernel_refuses_is_not_a_miss() {
    let body = kernel::make_box(10.0, 10.0, 10.0).unwrap();
    let halves = || vec![body.clone(), body.clone()];
    let refuse = |_: &Shape, _: &Shape| Err(KernelError("BOPAlgo_ImpossibleResult".into()));
    let untouched = |a: &Shape, _: &Shape| Ok(a.clone());
    let got = sliced(&body, [halves(), halves()], &|_| true, &refuse);
    assert_eq!(got.err().map(|e| e.0).as_deref(), Some("BOPAlgo_ImpossibleResult"));
    // A slicing that ran and changed nothing is the tool not reaching,
    // whatever an earlier one came to.
    let asked = Cell::new(0);
    let refused_once = |a: &Shape, b: &Shape| {
        asked.set(asked.get() + 1);
        if asked.get() == 1 {
            refuse(a, b)
        } else {
            untouched(a, b)
        }
    };
    assert!(matches!(sliced(&body, [halves(), halves()], &|_| false, &refused_once), Ok(None)));
    assert!(matches!(sliced(&body, [halves(), halves()], &|_| true, &untouched), Ok(Some(_))));
}

// A body of 7 x 9 x 11 whose slicing "removes" 100 mm3 for every mm a piece is wide: the fake boolean hands back
// a box that much lower, so the volume left is 693 minus the removal.
fn body() -> Shape {
    kernel::make_box(7.0, 9.0, 11.0).unwrap()
}

fn taking(removed: f64) -> Vec<Shape> {
    let piece = kernel::make_box(removed.max(1e-3) / 63.0, 1.0, 1.0).unwrap();
    vec![piece.clone(), piece]
}

fn lower(_: &Shape, piece: &Shape) -> KResult<Shape> {
    let width = kernel::bbox(piece).map(|b| b[3] - b[0]).unwrap();
    kernel::make_box(7.0, 9.0, 11.0 - width)
}

fn slicings<'a>(
    attempts: impl IntoIterator<Item = Vec<Shape>> + 'a,
    boolean: &'a dyn Fn(&Shape, &Shape) -> KResult<Shape>,
) -> impl Iterator<Item = Option<Slicing>> + 'a {
    attempts.into_iter().map(move |pieces| Slicing::made(&body(), &pieces, boolean, &vol))
}

fn run(attempts: Vec<Vec<Shape>>) -> (Option<SlicedCut>, usize) {
    let drawn = Cell::new(0);
    let lazily = attempts.into_iter().inspect(|_| drawn.set(drawn.get() + 1));
    let got = sliced_cut(vol(&body()), slicings(lazily, &lower)).unwrap();
    (got, drawn.get())
}

fn left(c: &SlicedCut) -> f64 {
    vol(&c.shape)
}

#[test]
fn a_cut_keeps_the_largest_slicing_once_another_agrees() {
    let (got, drawn) = run(vec![taking(21.0), taking(30.0), taking(30.0), taking(45.0)]);
    let c = got.unwrap();
    assert!(!c.doubtful);
    assert_eq!(c.pieces, 2);
    assert!((left(&c) - (693.0 - 30.0)).abs() < 1e-6, "{}", left(&c));
    assert_eq!(drawn, 3, "no slicing is run once one is confirmed");
}

#[test]
fn a_cut_no_slicing_confirms_is_doubtful_and_keeps_the_largest() {
    let (got, drawn) = run(vec![taking(21.0), taking(30.0), taking(39.0)]);
    let c = got.unwrap();
    assert!(c.doubtful);
    assert!((left(&c) - (693.0 - 39.0)).abs() < 1e-6, "{}", left(&c));
    assert_eq!(drawn, 3);
}

#[test]
fn two_slicings_agree_within_two_percent_and_no_closer() {
    let (got, _) = run(vec![taking(63.0), taking(63.0 * 0.98 + 0.5)]);
    assert!(!got.unwrap().doubtful);
    let (got, _) = run(vec![taking(63.0), taking(63.0 * 0.98 - 0.5)]);
    assert!(got.unwrap().doubtful);
}

#[test]
fn a_slicing_that_removes_nothing_disagrees_with_one_that_does() {
    let (got, _) = run(vec![taking(0.0), taking(42.0)]);
    let c = got.unwrap();
    assert!(c.doubtful);
    assert!((left(&c) - (693.0 - 42.0)).abs() < 1e-6);
}

#[test]
fn a_cut_only_one_slicing_could_make_has_nothing_to_doubt() {
    let (got, _) = run(vec![taking(42.0), vec![body()]]);
    assert!(!got.unwrap().doubtful);
    let (got, _) = run(vec![taking(0.0), taking(0.0)]);
    assert!(got.is_none());
}

#[test]
fn a_slicing_the_kernel_refuses_does_not_hide_one_that_ran() {
    let tried = Cell::new(0);
    let boolean = |a: &Shape, p: &Shape| {
        tried.set(tried.get() + 1);
        if tried.get() <= 1 {
            Err(KernelError("BOPAlgo_ImpossibleResult".into()))
        } else {
            lower(a, p)
        }
    };
    let got = sliced_cut(vol(&body()), slicings([taking(42.0), taking(42.0)], &boolean)).unwrap();
    assert!(got.is_some());
    let refuse = |_: &Shape, _: &Shape| Err(KernelError("BOPAlgo_ImpossibleResult".into()));
    assert!(sliced_cut(vol(&body()), slicings([taking(42.0)], &refuse)).is_err());
}

#[test]
fn only_a_cut_a_second_slicing_agreed_with_is_confirmed() {
    let confirmed = |attempts| run(attempts).0.map(|c| (c.doubtful, c.confirmed));
    assert_eq!(confirmed(vec![taking(30.0), taking(30.0)]), Some((false, true)));
    assert_eq!(confirmed(vec![vec![body()], taking(30.0), vec![body()]]), Some((false, false)));
    assert_eq!(confirmed(vec![taking(30.0), taking(45.0)]), Some((true, false)));
}

/// `body()` with one of its faces in it twice more, once facing each way: closed, and of the same volume.
fn skinned() -> Shape {
    let path = std::env::temp_dir().join(format!("fundacad-seam-skin-{}.brep", std::process::id()));
    body().write_brep_text(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    let shell = lines.iter().position(|l| *l == "Sh").unwrap();
    let faces = shell + lines[shell..].iter().position(|l| l.ends_with('*')).unwrap();
    let first = &lines[faces][1..lines[faces].find(' ').unwrap()];
    let doubled = format!("+{first} 0 -{first} 0 {}", lines[faces]);
    lines[faces] = &doubled;
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let out = Shape::read_brep_text(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    out
}

#[test]
fn a_cut_that_leaves_a_skin_of_no_volume_on_its_seam_is_not_confirmed() {
    let skin = skinned();
    assert!((vol(&skin) - 693.0).abs() < 1e-6, "{}", vol(&skin));
    let agreeing = |kept: &Shape| {
        let slicing = || Some(Slicing { pieces: 2, cut: Ok((kept.clone(), 693.0)) });
        let c = sliced_cut(700.0, [slicing(), slicing()]).unwrap().unwrap();
        (c.doubtful, c.confirmed)
    };
    assert_eq!(agreeing(&body()), (false, true));
    assert_eq!(agreeing(&skin), (false, false));
}

#[test]
fn a_tool_is_sliced_across_the_axis_asked_for() {
    let tool = kernel::make_box(5.0, 3.0, 9.0).unwrap();
    let across = |rank| {
        in_slices(&tool, 2, rank)
            .iter()
            .map(|p| kernel::bbox(p).map(|b| [b[3] - b[0], b[4] - b[1], b[5] - b[2]]).unwrap())
            .collect::<Vec<_>>()
    };
    let near = |got: Vec<[f64; 3]>, want: [f64; 3]| {
        got.len() == 2 && got.iter().all(|g| g.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6))
    };
    assert!(near(across(0), [5.0, 3.0, 4.5]));
    assert!(near(across(1), [2.5, 3.0, 9.0]));
    assert!(near(across(2), [5.0, 1.5, 9.0]));
}

fn kept(got: Option<SlicedCut>) -> Option<(f64, bool)> {
    got.map(|c| ((left(&c) * 1e6).round() / 1e6, c.doubtful))
}

#[test]
fn a_slicing_that_cannot_be_made_does_not_stop_the_next_axis() {
    let (got, drawn) = run(vec![vec![body()], taking(30.0), taking(30.0)]);
    assert_eq!((kept(got), drawn), (Some((663.0, false)), 3));
    let (got, drawn) = run(vec![taking(30.0), vec![body()], taking(45.0)]);
    assert_eq!((kept(got), drawn), (Some((648.0, true)), 3));
}

#[test]
fn a_lone_slicing_beside_one_the_kernel_refused_is_doubtful_until_another_agrees() {
    let tried = Cell::new(0);
    let refuse_first = |a: &Shape, p: &Shape| {
        tried.set(tried.get() + 1);
        if tried.get() <= 1 {
            Err(KernelError("BOPAlgo_ImpossibleResult".into()))
        } else {
            lower(a, p)
        }
    };
    let outcome = |attempts: Vec<Vec<Shape>>| {
        tried.set(0);
        kept(sliced_cut(vol(&body()), slicings(attempts, &refuse_first)).unwrap())
    };
    assert_eq!(outcome(vec![taking(42.0), taking(42.0)]), Some((651.0, true)));
    assert_eq!(outcome(vec![taking(42.0), taking(42.0), taking(42.0)]), Some((651.0, false)));
}

/// A slanted slab off the origin and a rod that goes through it askew.
fn slab_and_rod() -> (Shape, Shape) {
    let (slab, rod) = turned_slab_and_rod([21.0, -34.0, 12.0], [-15.0, 25.0, 30.0], 2.5);
    let away = [41.0, -13.0, 27.0];
    (kernel::translated(&slab, away).unwrap(), kernel::translated(&rod, away).unwrap())
}

fn turned_slab_and_rod(slab: [f64; 3], rod: [f64; 3], radius: f64) -> (Shape, Shape) {
    let centred = |s: Shape| {
        let b = kernel::bbox(&s).unwrap();
        kernel::translated(&s, [0, 1, 2].map(|k| -(b[k] + b[k + 3]) / 2.0)).unwrap()
    };
    let turned = |s: &Shape, by| kernel::rotated(s, by).unwrap();
    (
        turned(&centred(kernel::make_box(30.0, 22.0, 6.0).unwrap()), slab),
        turned(&centred(kernel::make_cylinder(radius, 40.0).unwrap()), rod),
    )
}

#[test]
fn slicings_run_side_by_side_cut_the_same_as_one_after_the_other() {
    let (slab, rod) = slab_and_rod();
    let boolean = |a: &Shape, b: &Shape| kernel::serial_bool(a, &[b], BoolKind::Cut);
    let slicing = |rank| Slicing::made(&slab, &in_slices(&rod, 2, rank), &boolean, &vol);
    let whole = vol(&slab) - vol(&boolean(&slab, &rod).unwrap());
    assert!(whole > 100.0, "the rod removes {whole}");
    let (first, second) = slicings_beside(&slab, &rod, &slicing);
    for (beside, alone) in [(first, slicing(0)), (second, slicing(1))] {
        let (beside, alone) = (beside.unwrap(), alone.unwrap());
        assert_eq!(beside.pieces, alone.pieces);
        let ((a, left), (b, want)) = (beside.cut.unwrap(), alone.cut.unwrap());
        assert!((left - want).abs() < 1e-9 * want && (vol(&slab) - left - whole).abs() < 1e-6 * whole);
        for kind in [Kind::Solid, Kind::Face, Kind::Edge] {
            assert_eq!(kernel::count(&a, kind), kernel::count(&b, kind), "{kind:?}");
        }
    }
}

#[test]
fn a_cancel_stops_the_slicings() {
    let (slab, rod) = slab_and_rod();
    let token = fundacad_protocol::CancelToken::new();
    let _installed = crate::cancel::install(Some(token.clone()));
    let boolean = |a: &Shape, b: &Shape| kernel::serial_bool(a, &[b], BoolKind::Cut);
    let slicing = |rank| {
        let pieces = in_slices(&rod, 2, rank);
        token.cancel();
        Slicing::made(&slab, &pieces, &boolean, &vol)
    };
    let (first, _) = slicings_beside(&slab, &rod, &slicing);
    assert!(first.unwrap().cut.is_err());
}

// The kernel's face merging walked these hole walls without end: they lie on two turns of the cylinder.
#[test]
fn a_slanted_slab_cut_in_slices_comes_back() {
    let cases = [
        ([-7.0, 1.0, 13.0], [-11.0, 27.0, 0.0], 3.2157414443790913, 2),
        ([-35.0, -16.0, 21.0], [-14.0, 11.0, -11.0], 3.0143415313214064, 1),
        ([27.0, -32.0, 29.0], [-17.0, -5.0, -22.0], 2.8129416164010763, 1),
        ([-29.0, 24.0, 44.0], [-24.0, -37.0, -43.0], 2.4101417884230614, 1),
    ];
    for (turned, rod_turned, radius, rank) in cases {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (slab, rod) = turned_slab_and_rod(turned, rod_turned, radius);
            let boolean = |a: &Shape, b: &Shape| kernel::serial_bool(a, &[b], BoolKind::Cut);
            let direct = vol(&boolean(&slab, &rod).unwrap());
            let got = Slicing::made(&slab, &in_slices(&rod, 2, rank), &boolean, &vol).unwrap();
            let _ = tx.send((got.cut.map(|(_, left)| left).map_err(|e| e.0), direct));
        });
        let (left, direct) = rx.recv_timeout(std::time::Duration::from_secs(60)).expect("the cut never came back");
        assert!((left.unwrap() - direct).abs() < 0.01);
    }
}
