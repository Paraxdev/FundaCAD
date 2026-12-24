use super::*;

fn picture(width: u32, height: u32, tint: u8) -> Arc<Picture> {
    let mut levels = vec![];
    let (mut w, mut h) = (width, height);
    loop {
        levels.push(Level { width: w, height: h, data: vec![tint; (w * h * 4) as usize] });
        if w == 1 && h == 1 {
            return Arc::new(Picture { levels });
        }
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
}

fn blocks(a: &Atlas) -> Vec<([u32; 3], [u32; 2])> {
    a.parts.iter().map(|p| (p.at, [p.picture.levels[p.level].width, p.picture.levels[p.level].height])).collect()
}

fn u16s(t: [u8; 4]) -> [u32; 2] {
    [u32::from(t[0]) + 256 * u32::from(t[1]), u32::from(t[2]) + 256 * u32::from(t[3])]
}

#[test]
fn no_part_overlaps_another_or_the_table() {
    let set = [(1, picture(37, 90, 1)), (2, picture(256, 5, 2)), (5, picture(1, 1, 3)), (3, picture(64, 64, 4))];
    let a = pack(&set);
    let mut all = blocks(&a);
    assert_eq!(all.len(), set.iter().map(|p| p.1.levels.len()).sum::<usize>());
    all.push(([0; 3], [a.width, a.table.len() as u32 / a.width]));
    for (i, (p, s)) in all.iter().enumerate() {
        assert!(p[0] + s[0] <= a.width && p[1] + s[1] <= a.height && p[2] < a.layers, "{p:?} {s:?} is outside");
        for (q, t) in &all[..i] {
            let apart = p[2] != q[2]
                || p[0] + s[0] <= q[0]
                || q[0] + t[0] <= p[0]
                || p[1] + s[1] <= q[1]
                || q[1] + t[1] <= p[1];
            assert!(apart, "{p:?} {s:?} overlaps {q:?} {t:?}");
        }
    }
    assert!(a.shrunk.is_empty());
}

#[test]
fn the_table_names_each_picture_by_its_number() {
    let a = pack(&[(3, picture(40, 24, 9)), (1, picture(8, 16, 7))]);
    assert_eq!(u16s(a.table[0]), [3, 0]);
    // Number 2 has no picture, so no copies, and the shader shows its checker.
    assert_eq!(a.table[8..12], [[0; 4]; 4]);
    for (id, size, tint) in [(3, [40, 24], 9), (1, [8, 16], 7)] {
        let row: Vec<[u32; 2]> = a.table[id * 4..id * 4 + 4].iter().map(|t| u16s(*t)).collect();
        assert_eq!(row[1], size);
        let first = a.parts.iter().find(|p| p.picture.levels[0].data[0] == tint && p.level == 0).unwrap();
        assert_eq!([row[0][0], row[0][1], row[3][0] % 256], first.at);
        assert_eq!(row[3][1] as usize, first.picture.levels.len());
        let second = a.parts.iter().find(|p| p.picture.levels[0].data[0] == tint && p.level == 1).unwrap();
        assert_eq!([row[2][0], row[2][1], row[3][0] / 256], second.at);
    }
}

#[test]
fn pictures_past_the_budget_go_in_smaller_and_are_named() {
    let big = picture(4096, 4096, 1);
    let set: Vec<_> = (1..=4).map(|id| (id, big.clone())).chain([(5, picture(100, 60, 2))]).collect();
    let a = pack(&set);
    assert!(a.width * a.height * a.layers <= 64 << 20, "{}x{}x{}", a.width, a.height, a.layers);
    assert!((1..4).contains(&a.shrunk.len()), "{:?}", a.shrunk);
    assert!(!a.shrunk.contains(&5));
    for id in 1..=5usize {
        assert_ne!(u16s(a.table[id * 4 + 3])[1], 0, "picture {id} is left out");
    }
}

#[test]
fn a_set_keeps_its_key_and_another_gets_its_own() {
    let (p, q) = (picture(8, 8, 1), picture(8, 8, 1));
    let key = pack(&[(1, p.clone())]).key;
    assert_eq!(pack(&[(1, p.clone())]).key, key);
    assert_ne!(pack(&[(1, q)]).key, key);
    assert_ne!(pack(&[(2, p)]).key, key);
    assert_eq!(pack(&[]).parts.len(), 0);
}
