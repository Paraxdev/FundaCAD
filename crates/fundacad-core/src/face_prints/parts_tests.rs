use super::super::tests::{boxy, Boxy, LO, ORDER, SIZE};
use super::*;

const TOP: usize = 5;
const LEFT: usize = 0;
const RIGHT: usize = 1;

fn piece(id: &str, etag: &str, from: f32, to: f32) -> Boxy {
    let mut b = boxy(etag, [LO[0] + from, LO[1], LO[2]], [to - from, SIZE[1], SIZE[2]], &ORDER);
    b.id = id.into();
    b
}

/// The box cut in two at `x`.
fn halves(x: f32) -> [Boxy; 2] {
    [piece("body1", &format!("a{x}"), 0.0, x), piece("body2", &format!("b{x}"), x, SIZE[0])]
}

fn parts() -> Vec<(String, String)> {
    vec![("body2".into(), "body1".into())]
}

fn map(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn next(f: &Followed, old: &[Boxy], new: &[Boxy], back: &[&str]) -> Followed {
    let back = back.iter().map(|b| b.to_string()).collect();
    let parting = Parting { old, parts: &parts(), back: &back };
    follow_parted(&f.materials, &f.prints, &f.held, new, Some(&f.track), &parting)
}

#[test]
fn both_halves_keep_the_faces_the_whole_body_wore() {
    let whole = [piece("body1", "whole", 0.0, SIZE[0])];
    let dressed = map(json!({"body1#5": "red", "body1#1": "blue"}));
    let f = follow(&dressed, &Map::new(), &whole, None);
    let cut = halves(10.0);
    let split = next(&f, &whole, &cut, &[]);
    assert_eq!(split.materials, map(json!({"body1#5": "red", "body2#5": "red", "body2#1": "blue"})));
    assert!(split.lost.is_empty(), "{:?}", split.lost);

    // The cut moves, then the split goes and its body with it.
    let moved = halves(25.0);
    let later = next(&split, &cut, &moved, &[]);
    assert_eq!(later.materials, split.materials);
    let back = next(&later, &moved, &whole, &[]);
    assert_eq!(back.worn().get("body1"), Some(&vec![(RIGHT as u32, "blue"), (TOP as u32, "red")]));
    assert_eq!(back.lost.len(), back.elsewhere.len(), "nothing reads as lost: {:?}", back.lost);
}

#[test]
fn a_half_painted_after_the_split_keeps_its_own_look() {
    let cut = halves(10.0);
    let f = follow(&map(json!({"body1#5": "red", "body2#0": "blue"})), &Map::new(), &cut, None);
    let moved = halves(25.0);
    let later = next(&f, &cut, &moved, &[]);
    let worn = later.worn();
    assert_eq!(worn.get("body1"), Some(&vec![(TOP as u32, "red")]));
    assert_eq!(worn.get("body2"), Some(&vec![(LEFT as u32, "blue")]));

    // Rolled back and forward again, the bare top stays bare.
    let whole = [piece("body1", "whole", 0.0, SIZE[0])];
    let rolled = next(&later, &moved, &whole, &[]);
    let forward = next(&rolled, &whole, &moved, &["body2"]);
    assert_eq!(forward.worn().get("body2"), Some(&vec![(LEFT as u32, "blue")]));
}

#[test]
fn a_body_split_into_many_pieces_is_followed_in_time() {
    const N: usize = 1500;
    let cut = |at: f32| -> Vec<Boxy> {
        (0..N)
            .map(|i| {
                let mut b = piece(&format!("body{}", i + 1), &format!("{at}-{i}"), 0.0, 10.0);
                b.slide(at + 20.0 * i as f32);
                b
            })
            .collect()
    };
    let parts: Vec<(String, String)> = (2..=N).map(|i| (format!("body{i}"), "body1".into())).collect();
    let (old, new) = (cut(0.0), cut(1.0));
    let red: Map<String, Value> = (1..=N).map(|i| (format!("body{i}#5"), json!("red"))).collect();
    let f = follow(&red, &Map::new(), &old, None);
    let back = HashSet::new();
    let parting = Parting { old: &old, parts: &parts, back: &back };
    let began = std::time::Instant::now();
    let later = follow_parted(&f.materials, &f.prints, &f.held, &new, Some(&f.track), &parting);
    assert_eq!(later.materials, red);
    assert!(began.elapsed().as_secs() < 10, "{:?}", began.elapsed());
}
