use super::*;

#[test]
fn a_named_file_stays_in_the_folder_of_the_import() {
    let root = std::env::temp_dir().join(format!("fundacad-beside-{}", std::process::id()));
    let dir = root.join("model");
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    std::fs::write(root.join("secret.png"), b"x").unwrap();
    std::fs::write(dir.join("tex/a b.png"), b"x").unwrap();
    let here = |name: &str| beside_uri(&dir, name).ok().map(|p| p.file_name().unwrap().to_owned());
    for good in ["tex/a%20b.png", r"tex\a b.png", "./tex/../tex/a b.png"] {
        assert_eq!(here(good).unwrap(), "a b.png", "{good}");
    }
    let secret = root.join("secret.png").to_string_lossy().into_owned();
    for bad in ["../secret.png", "tex/../../secret.png", "..%2fsecret.png", &secret, "/secret.png", "//host/a.png"] {
        assert!(matches!(beside_uri(&dir, bad), Err(Astray::Outside)), "{bad}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// Two walls of a slanted ridge, 90 degrees apart, and one more that bends off by 10 degrees.
#[test]
fn normals_are_smooth_over_a_bend_and_break_at_a_ridge() {
    let (s, c) = 10f64.to_radians().sin_cos();
    let pos = vec![7.0, 3.0, 1.0, 7.0, 9.0, 1.0, 8.0, 3.0, 1.0, 7.0, 3.0, 0.0, 7.0 - c, 3.0, 1.0 - s];
    let idx = vec![0, 2, 1, 0, 1, 3, 0, 1, 4];
    let mesh = Mesh { pos, worn: vec![BARE; 3], idx, ..Mesh::default() };
    let n = mesh.creased();
    assert!((n[0][2] - 5f32.to_radians().cos()).abs() < 1e-3, "{:?}", n[0]);
    assert_eq!(n[0], n[6]);
    assert!(n[3][0].abs() > 0.999, "{:?}", n[3]);
}

#[test]
fn a_mesh_with_a_stray_index_is_refused() {
    let mesh = Mesh { pos: vec![0.0; 9], idx: vec![0, 1, 2], uv: vec![0.0; 6], worn: vec![0], ..Mesh::default() };
    assert!(mesh.whole());
    assert!(!Mesh { uv_idx: Some(vec![0, 1, 3]), ..mesh }.whole());
}

#[test]
fn an_object_scaled_to_nothing_does_not_keep_the_others_out() {
    let object = |name: &str, x: f64, size: f64| {
        let pos: Vec<f64> = [[0.0, 0.0, 0.0], [3.0, 0.0, 1.0], [0.0, 2.0, 0.5], [0.4, 0.6, 5.0]]
            .iter()
            .flat_map(|p| [x + p[0] * size, p[1] * size, p[2] * size])
            .collect();
        let idx = vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3];
        (name.to_string(), Mesh { pos, worn: vec![0; 4], idx, uv: vec![0.0; 8], ..Mesh::default() })
    };
    let mut look = Material { name: "Oak".into(), ..Material::default() };
    for pictures in [Vec::new(), vec![Picture::new("baseColor", "0".repeat(32), "oak".into())]] {
        look.pictures = pictures;
        let all = vec![object("A", 0.0, 1.0), object("Gone", 9.0, 0.0), object("B", 20.0, 1.0)];
        let r = imported_objects(all, vec![look.clone()], Vec::new()).unwrap();
        assert_eq!(kernel::children(&r.shape).len(), 2);
        let names: Vec<_> = r.fields["nodes"].as_array().unwrap().iter().map(|n| n["name"].clone()).collect();
        assert_eq!(names, ["A", "B"]);
        assert!(r.fields["notes"].to_string().contains("left out: Gone"), "{:?}", r.fields["notes"]);
    }
}
