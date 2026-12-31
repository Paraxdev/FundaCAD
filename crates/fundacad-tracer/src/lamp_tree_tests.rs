use super::*;

fn room() -> Vec<Lamp> {
    let mut v: Vec<Lamp> = (0..37)
        .map(|i| {
            let a = i as f32;
            Lamp {
                kind: [LampKind::Point, LampKind::Spot, LampKind::Area][i % 3],
                position: [(a * 1.7).sin() * 900.0, (a * 2.9).cos() * 400.0, 200.0 + (a * 0.7).sin() * 90.0],
                direction: [(a * 0.9).sin(), (a * 1.3).cos(), -1.0],
                power: 1.0 + a,
                radius: if i % 2 == 0 { 0.0 } else { 4.0 },
                ..Default::default()
            }
        })
        .collect();
    v.insert(5, Lamp { kind: LampKind::Sun, power: 1.0, ..Default::default() });
    v.push(Lamp { kind: LampKind::Sun, power: 3.0, ..Default::default() });
    v
}

/// Calls `see` with a node's rows and its lights' places, for the whole tree under it.
fn walk(t: &Table, at: usize, see: &mut impl FnMut([[f32; 4]; 3], std::ops::Range<usize>)) {
    let r = [t.nodes[at * 3], t.nodes[at * 3 + 1], t.nodes[at * 3 + 2]];
    let n = r[2][2].to_bits() as usize;
    let first = (r[2][3].to_bits() & !POINTS_ONLY) as usize;
    see(r, first..first + n);
    if n > 1 {
        walk(t, at + 1, see);
        walk(t, at + 2 * (n / 2), see);
    }
}

#[test]
fn every_light_is_in_the_tree_once_and_the_suns_come_first() {
    let t = table(&room());
    assert_eq!((t.suns, t.lamps.len() / LAMP_VEC4S, t.nodes.len() / NODE_VEC4S), (2, 39, 2 * 37 - 1));
    let mut seen = vec![];
    walk(&t, 0, &mut |_, r| {
        if r.len() == 1 {
            seen.push(r.start);
        }
    });
    assert_eq!(seen, (0..37).collect::<Vec<_>>());
    assert_eq!((t.lamps[0][3], t.lamps[LAMP_VEC4S][3]), (3.0, 3.0));
    assert_eq!((t.lamps[2][3], t.lamps[LAMP_VEC4S + 2][3]), (0.25, 0.75));
    assert_eq!(table(&[]), Table::default());
}

#[test]
fn a_node_holds_its_lights_and_every_way_they_shine() {
    let t = table(&room());
    walk(&t, 0, &mut |r, places| {
        let blind = r[2][3].to_bits() & POINTS_ONLY != 0;
        let mut power = 0.0;
        for k in places {
            let l = &t.lamps[(t.suns + k) * LAMP_VEC4S..][..LAMP_VEC4S];
            let kind = l[0][3];
            let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
            let reach =
                if kind == 2.0 { (dot(xyz(l[3]), xyz(l[3])) + dot(xyz(l[4]), xyz(l[4]))).sqrt() } else { l[1][3] };
            let off = sub(xyz(l[0]), xyz(r[0]));
            assert!(dot(off, off).sqrt() + reach <= r[0][3] + 1e-2);
            assert!(!blind || reach == 0.0);
            if kind != 0.0 {
                let turn = dot(xyz(l[1]), xyz(r[1])).clamp(-1.0, 1.0).acos();
                assert!(turn <= r[1][3], "a light faces {turn} from its node's axis, past {}", r[1][3]);
            } else {
                assert!(r[1][3] >= PI);
            }
            let i = lum(xyz(l[2]));
            power += match kind {
                2.0 => i * 4.0 * dot(xyz(l[3]), xyz(l[3])).sqrt() * dot(xyz(l[4]), xyz(l[4])).sqrt(),
                _ if reach > 0.0 => i * PI * reach * reach,
                _ => i,
            };
        }
        assert!((power / r[2][0] - 1.0).abs() < 1e-3, "{power} {}", r[2][0]);
    });
}
