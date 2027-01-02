use std::io::Write;
use std::path::PathBuf;

use serde_json::json;

use super::*;
use crate::kernel;

const BENCH: [[f64; 4]; 3] =
    [[0.444554, -1.756068, 0.08864, 20.0], [0.873443, 0.762027, -0.151597, -10.0], [0.198669, 0.579259, 0.468147, 5.0]];
const KNOB: [[f64; 4]; 3] = [
    [-0.177544, -1.76216, 0.39055, 15.018508],
    [0.782481, 0.286085, -0.820029, -5.544343],
    [0.613036, 0.460019, 0.082103, 11.658217],
];
const TWIN: [[f64; 4]; 3] =
    [[0.7243, 0.49552, 0.479426, -30.0], [-0.365982, 0.865602, -0.341747, 0.0], [-0.584334, 0.072066, 0.808307, 0.0]];

fn fixture() -> Vec<u8> {
    std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/blend/workshop.blend")).unwrap()
}

fn plain() -> Vec<u8> {
    table::unpacked(fixture()).unwrap()
}

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("fundacad-blend-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        Place(dir)
    }

    fn store(&self) -> BlobStore {
        BlobStore::open(&self.0.join("blobs")).unwrap()
    }

    fn import(&self, bytes: &[u8]) -> Result<Imported, String> {
        let path = self.0.join("in/scene.blend");
        std::fs::write(&path, bytes).unwrap();
        read_blend(&path, &self.store())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn objects(bytes: Vec<u8>) -> Vec<(String, Mesh)> {
    let place = Place::new("objects");
    let store = place.store();
    let file = File::read(bytes).unwrap();
    let mut read = Reader { file: &file, left: Left::default(), slots: HashMap::new(), looks: Vec::new() };
    let held = read.objects();
    read.meshes(&held, &mut Pictures::new(&store, &place.0.join("in/scene.blend"))).unwrap()
}

#[test]
fn every_packing_of_a_file_places_its_objects_alike() {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&plain()).unwrap();
    for (how, bytes) in [("zstd", fixture()), ("gzip", gz.finish().unwrap()), ("plain", plain())] {
        let got = objects(bytes);
        let names: Vec<&str> = got.iter().map(|o| o.0.as_str()).collect();
        assert_eq!(names, ["Bench", "Knob", "Twin"], "{how}");
        let cube: Vec<[f64; 3]> =
            (0..8).map(|i| [f64::from(i & 1) * 10.0, f64::from(i >> 1 & 1) * 6.0, f64::from(i >> 2) * 4.0]).collect();
        let ring = |i: usize| (i % 5) as f64 * std::f64::consts::TAU / 5.0;
        let wedge: Vec<[f64; 3]> =
            (0..10).map(|i| [5.0 * ring(i).cos(), 5.0 * ring(i).sin(), if i < 5 { 0.0 } else { 3.0 }]).collect();
        for ((name, mesh), (at, points)) in got.iter().zip([(BENCH, &cube), (KNOB, &wedge), (TWIN, &wedge)]) {
            assert_eq!(mesh.pos.len(), points.len() * 3, "{how} {name}");
            for (got, p) in mesh.pos.chunks_exact(3).zip(points) {
                for (k, row) in at.iter().enumerate() {
                    let want = row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3];
                    assert!((got[k] - want).abs() < 2e-5, "{how} {name} {got:?} {want}");
                }
            }
            assert_eq!(mesh.idx.len() / 3, if *name == "Bench" { 12 } else { 16 });
        }
        // Its second side wears the second slot, and v counts from the top.
        let bench = &got[0].1;
        assert_eq!(bench.worn.iter().map(|&m| m as usize).collect::<Vec<_>>(), [0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        let at = bench.uv_idx.as_ref().unwrap();
        let first: Vec<[f32; 2]> =
            at[..3].iter().map(|&i| [bench.uv[2 * i as usize], bench.uv[2 * i as usize + 1]]).collect();
        assert_eq!(first, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
    }
}

#[test]
fn a_large_metric_object_keeps_its_size_in_metres() {
    let mut bytes = plain();
    let (system, scale) = {
        let file = File::read(bytes.clone()).unwrap();
        let unit = file.all(b"SC\0\0").next().unwrap().inner("unit").unwrap();
        (unit.spot("system"), unit.spot("scale_length"))
    };
    bytes[scale].copy_from_slice(&1.0f32.to_le_bytes());
    let meshes = objects(bytes.clone());
    assert!(super::super::gltf::max_extent(&meshes[0].1.pos) > 10.0);
    for (kind, mm) in [(0, 1.0), (1, 1000.0), (2, 1000.0)] {
        bytes[system.clone()].fill(0);
        bytes[system.start] = kind;
        let file = File::read(bytes.clone()).unwrap();
        let read = Reader { file: &file, left: Left::default(), slots: HashMap::new(), looks: Vec::new() };
        assert_eq!(read.unit(&meshes), mm);
    }
}

#[test]
fn an_import_brings_names_materials_pictures_and_says_what_stayed_behind() {
    let place = Place::new("whole");
    let r = place.import(&fixture()).unwrap();
    assert_eq!(kernel::children(&r.shape).len(), 3);
    assert_eq!(r.fields["scan"], json!(true));
    let names: Vec<_> = r.fields["nodes"].as_array().unwrap().iter().map(|n| n["name"].clone()).collect();
    assert_eq!(names, ["Bench", "Knob", "Twin"]);
    assert_eq!(r.fields["worn"], json!([[0, 1], [1], [1]]));
    let mut looks = r.fields["materials"].clone();
    let mut kept = Vec::new();
    for p in looks[0]["pictures"].as_array_mut().unwrap() {
        kept.push(place.store().get_bytes(p["image"].as_str().unwrap()).unwrap().starts_with(b"\x89PNG"));
        p.as_object_mut().unwrap().remove("image");
        for key in ["offset", "scale", "turn", "strength"] {
            let near = |v: &mut serde_json::Value| *v = json!((v.as_f64().unwrap() * 1e4).round() / 1e4);
            match p[key].as_array_mut() {
                Some(list) => list.iter_mut().for_each(near),
                None => near(&mut p[key]),
            }
        }
    }
    assert_eq!(kept, [true, true]);
    // A picture's own frame has its corner at the top: sin 0.5 * 2 and cos 0.5 * 2 move the corner.
    assert_eq!(
        looks[0]["pictures"],
        json!([
            {"slot": "baseColor", "name": "grain", "offset": [-0.7089, -0.2552], "scale": [3.0, 2.0], "turn": 0.5,
                "repeat": "tile", "strength": 1.0},
            {"slot": "normal", "name": "bumps", "offset": [0.0, 0.0], "scale": [1.0, 1.0], "turn": 0.0,
                "repeat": "tile", "strength": 0.7},
        ])
    );
    let near = |m: usize, key: &str, want: f64| {
        let got = looks[m][key].as_f64().unwrap_or(f64::NAN);
        assert!((got - want).abs() < 1e-4, "{m} {key} {got}");
    };
    near(0, "roughness", 0.35);
    near(0, "metalness", 0.0);
    near(0, "clearcoat", 0.5);
    near(1, "roughness", 0.2);
    near(1, "metalness", 1.0);
    assert_eq!(
        (&looks[0]["name"], &looks[1]["name"], &looks[1]["color"]),
        (&json!("Oak"), &json!("Brass"), &json!("#e7bc59"))
    );
    let notes = r.fields["notes"].to_string();
    for part in [
        "modifiers, which are not applied, only the mesh under them came in: Twin",
        "stayed behind: Wire",
        "uses its own value instead: Noise Texture",
    ] {
        assert!(notes.contains(part), "{part}: {notes}");
    }
}

#[test]
fn a_cut_off_or_damaged_file_is_refused_or_read_and_never_breaks() {
    let place = Place::new("damaged");
    for bytes in [fixture(), plain()] {
        for part in 0..24 {
            let cut = &bytes[..bytes.len() * part / 24];
            let e = place.import(cut).err().unwrap_or_else(|| panic!("{part} of 24 was read"));
            assert!(e.contains(".blend file"), "{e}");
        }
    }
    let good = plain();
    let mut seed = 0x2545_f491u32;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below
    };
    for _ in 0..60 {
        let mut bytes = good.clone();
        for _ in 0..200 {
            let at = 17 + next(bytes.len() - 17);
            bytes[at] = [0, 0xff, 0x7f, 1][next(4)];
        }
        let _ = place.import(&bytes);
    }
}

#[test]
fn a_circular_list_of_objects_visits_each_object_once() {
    let mut bytes = plain();
    fn root(file: &File) -> Rec<'_> {
        file.all(b"SC\0\0").next().unwrap().to("master_collection", "Collection").unwrap()
    }
    let (first, next) = {
        let file = File::read(bytes.clone()).unwrap();
        let collection = root(&file);
        let first = collection.inner("gobject").unwrap().spot("first");
        let next = collection.list("gobject", "CollectionObject")[1].spot("next");
        (first, next)
    };
    bytes.copy_within(first, next.start);
    let file = File::read(bytes).unwrap();
    assert_eq!(root(&file).list("gobject", "CollectionObject").len(), 2);
}

#[test]
fn a_table_of_structs_with_endless_names_is_refused() {
    let file = |name: usize| {
        let mut dna = b"SDNANAME\x01\0\0\0".to_vec();
        dna.extend(vec![b'x'; name]);
        dna.resize((dna.len() + 1).next_multiple_of(4), 0);
        dna.extend(b"TYPE\x01\0\0\0int\0TLEN\x04\0\0\0STRC\x01\0\0\0\0\0\x01\0\0\0\0\0");
        let block = |code: &[u8], len: usize| [code, &(len as u32).to_le_bytes(), &[0; 16]].concat();
        File::read([b"BLENDER-v405", &block(b"DNA1", dna.len())[..], &dna, &block(b"ENDB", 0)].concat()).is_ok()
    };
    assert!(file(60) && !file(5000) && !file(5 << 20));
}

#[test]
fn a_picture_outside_the_folder_of_the_file_is_not_followed() {
    let place = Place::new("outside");
    let png = b"\x89PNG\r\n\x1a\nnot much of one".to_vec();
    std::fs::write(place.0.join("secret.png"), &png).unwrap();
    std::fs::write(place.0.join("in/near.png"), &png).unwrap();
    let mut bytes = plain();
    let spots = {
        let file = File::read(bytes.clone()).unwrap();
        let of = |r: Rec<'_>| ["packedfiles", "packedfile", "name"].map(|k| r.spot(k));
        file.all(b"IM\0\0").filter(|i| ["grain", "bumps"].contains(&i.title().as_str())).map(of).collect::<Vec<_>>()
    };
    assert_eq!(spots.len(), 2);
    for ([list, one, name], path) in spots.into_iter().zip(["//near.png", "//../secret.png"]) {
        bytes[list].fill(0);
        bytes[one].fill(0);
        bytes[name.start..name.start + path.len() + 1].copy_from_slice(format!("{path}\0").as_bytes());
    }
    let r = place.import(&bytes).unwrap();
    let looks = r.fields["materials"].to_string();
    assert!(looks.contains(&place.store().put_bytes(&png).unwrap()), "{looks}");
    let shown: usize =
        r.fields["materials"].as_array().unwrap().iter().map(|m| m["pictures"].as_array().map_or(0, Vec::len)).sum();
    let notes = r.fields["notes"].to_string();
    assert!(shown == 1 && notes.contains("did not come along") && notes.contains("secret.png"), "{shown} {notes}");
    assert!(!notes.contains("Image Texture"), "one note is enough for it: {notes}");
}

#[test]
fn a_file_that_is_something_else_says_so() {
    let place = Place::new("else");
    let e = place.import(b"PK\x03\x04 not that at all, a zip of something").err().unwrap();
    assert_eq!(e, "this is not a .blend file");
    let mut newer = plain();
    newer[10..12].copy_from_slice(b"02");
    assert!(place.import(&newer).err().unwrap().contains("newer layout"));
}

#[test]
fn a_hollow_outline_keeps_its_hollow() {
    // An arrow head on a slant, its third corner bent inwards.
    let tilt = DQuat::from_euler(glam::EulerRot::XYZ, 0.4, -0.7, 1.2);
    let flat = [[0.0, 0.0], [6.0, 0.0], [2.0, 2.0], [0.0, 6.0]];
    let ring: Vec<DVec3> =
        flat.iter().map(|p| tilt * DVec3::new(p[0], p[1], 0.0) + DVec3::new(9.0, -4.0, 30.0)).collect();
    let cut = ears(&ring, &mut 1_000_000);
    let up = tilt * DVec3::Z;
    let areas: Vec<f64> =
        cut.iter().map(|t| (ring[t[1]] - ring[t[0]]).cross(ring[t[2]] - ring[t[0]]).dot(up) / 2.0).collect();
    assert!(cut.len() == 2 && areas.iter().all(|&a| a > 0.0), "{areas:?}");
    assert!((areas.iter().sum::<f64>() - 12.0).abs() < 1e-9, "{areas:?}");
}
