use opencascade::mesh_access::FaceTriangulation;

use super::*;

/// A wavy sheet far from the origin, on a slant, in two shells, the second with coordinates and hard normals.
fn sheets(n: usize) -> Shape {
    let (s, c) = 0.7f64.sin_cos();
    let mut nodes = Vec::new();
    let mut uvs = Vec::new();
    let mut normals = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            let (x, y) = (i as f64 * 0.731, j as f64 * 0.417);
            let z = (x * 0.9).sin() + (y * 1.3).cos();
            nodes.extend([1250.3 + x * c - z * s, y - 480.7, 33.1 + x * s + z * c]);
            uvs.extend([i as f32 / 7.0 - 3.0, j as f32 * 0.1]);
            let turn = (i * 31 + j * 17) as f32;
            normals.extend([turn.sin() * 0.6, turn.cos() * 0.6, if i % 2 == 0 { 0.8 } else { -0.8 }]);
        }
    }
    let at = |i: usize, j: usize| (i * (n + 1) + j) as u32;
    let quad = |i, j| [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j), at(i + 1, j + 1), at(i, j + 1)];
    let idx: Vec<u32> = (0..n).flat_map(|i| (0..n).flat_map(move |j| quad(i, j))).collect();
    let plain = occ::triangulation_face(&nodes, &idx).unwrap();
    let dressed = occ::triangulation_face_with(&nodes, &idx, &uvs, &normals).unwrap();
    kernel::compound(&[plain, kernel::compound(&[dressed])])
}

fn faces(shape: &Shape) -> Vec<FaceTriangulation> {
    let mesh = MeshAccess::new(shape);
    (0..mesh.face_count()).map(|i| mesh.face_triangulation(i, true).unwrap()).collect()
}

#[test]
fn a_mesh_comes_back_with_its_places_coordinates_and_normals() {
    let shape = sheets(60);
    let data = pack(&shape).unwrap();
    let back = unpack(&data).unwrap();
    let (was, now) = (faces(&shape), faces(&back));
    assert_eq!((was.len(), now.len(), kernel::children(&back).len()), (2, 2, 2));
    for (a, b) in was.iter().zip(&now) {
        assert_eq!((&a.triangles, &a.uvs), (&b.triangles, &b.uvs));
        assert_eq!((a.nodes.len(), a.normals.len()), (b.nodes.len(), b.normals.len()));
        assert!(a.nodes.iter().zip(&b.nodes).all(|(a, b)| (a - b).abs() <= COARSEST / 2.0));
        assert!(a.normals.iter().zip(&b.normals).all(|(a, b)| (a - b).abs() < 1e-3));
    }
    assert_eq!(pack(&back).unwrap(), data, "a mesh packed again is the same blob");
    let plain = opencascade::xcaf::to_bin_v3(&shape).unwrap();
    assert!(data.len() * 3 < plain.len(), "{} of {}", data.len(), plain.len());
}

#[test]
fn a_solid_stays_with_the_other_form() {
    let solid = kernel::make_box(5.0, 6.0, 7.0).unwrap();
    assert!(pack(&solid).is_none());
}

#[test]
fn damaged_data_is_refused() {
    let data = pack(&sheets(9)).unwrap();
    for cut in (0..data.len()).step_by(37) {
        assert!(unpack(&data[..cut]).is_err(), "{cut}");
    }
    let mut longer = data.clone();
    longer.push(0);
    assert!(unpack(&longer).is_err());
    let raw = inflated(&data).unwrap();
    let wrap = |raw: &[u8]| {
        let body = deflate(raw);
        let mut out = MAGIC.to_vec();
        out.extend((raw.len() as u64).to_le_bytes());
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    };
    assert!(unpack(&wrap(&raw)).is_ok());
    // Every byte in turn far too big, the counts, the steps, the widths and the indices among them.
    for at in 0..raw.len().min(400) {
        for v in [0, 0x7f, 0xff] {
            let mut bad = raw.clone();
            bad[at] = v;
            let _ = unpack(&wrap(&bad));
        }
    }
    let mut huge = MAGIC.to_vec();
    huge.extend(u64::MAX.to_le_bytes());
    assert!(unpack(&huge).is_err());
    let mut nested = vec![];
    for _ in 0..5000 {
        nested.extend([COMPOUND, 1, 0, 0, 0]);
    }
    assert!(unpack(&wrap(&nested)).is_err());
}
