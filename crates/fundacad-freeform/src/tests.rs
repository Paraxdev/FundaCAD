mod edits;
mod makes;
mod profiles;
mod surfaces;

use crate::*;

fn cube() -> Cage {
    let p = |i: u32| [i & 1, i >> 1 & 1, i >> 2 & 1].map(|b| if b == 1 { 5.0 } else { -5.0 });
    Cage {
        points: (0..8).map(p).collect(),
        faces: vec![
            vec![0, 2, 3, 1],
            vec![4, 5, 7, 6],
            vec![0, 1, 5, 4],
            vec![2, 6, 7, 3],
            vec![0, 4, 6, 2],
            vec![1, 3, 7, 5],
        ],
        creases: vec![],
    }
}

fn close(a: P3, b: P3, off: f64) {
    assert!(vec3::distance(a, b) <= off, "{a:?} is not {b:?}");
}
