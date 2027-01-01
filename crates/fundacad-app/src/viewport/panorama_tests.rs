use super::*;

fn gradient(width: u32, height: u32) -> Pano {
    let rgb = (0..height)
        .flat_map(|y| (0..width).map(move |x| [x as f32 / width as f32 * 4.0, y as f32 / height as f32, 0.25]))
        .collect();
    Pano { width, height, rgb }
}

fn close(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= tol * b[i].abs().max(1.0))
}

#[test]
fn a_radiance_file_round_trips_within_rgbe_precision() {
    let p = gradient(64, 32);
    let back = decode(&encode(&p).unwrap()).unwrap();
    assert_eq!((back.width, back.height), (64, 32));
    assert!(p.rgb.iter().zip(&back.rgb).all(|(a, b)| close(*a, *b, 0.01)));
}

#[test]
fn an_openexr_file_decodes() {
    let p = gradient(16, 8);
    let img = image::Rgb32FImage::from_fn(16, 8, |x, y| image::Rgb(p.rgb[(y * 16 + x) as usize]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb32F(img).write_to(&mut out, image::ImageFormat::OpenExr).unwrap();
    let back = decode(out.get_ref()).unwrap();
    assert_eq!(back.rgb, p.rgb);
}

#[test]
fn a_png_or_a_tall_picture_is_refused() {
    assert_eq!(decode(b"\x89PNG\r\n\x1a\nrest"), Err(Refusal::Type));
    assert_eq!(decode(&encode(&gradient(8, 16)).unwrap()), Err(Refusal::Unreadable));
    assert_eq!(decode(b"#?RADIANCE\nbroken"), Err(Refusal::Unreadable));
}

#[test]
fn fitting_keeps_the_mean_light_and_makes_it_two_to_one() {
    let p = gradient(300, 120);
    let small = fit(&p, 64);
    assert_eq!((small.width, small.height), (64, 32));
    let mean = |p: &Pano| p.rgb.iter().map(|c| c[0] + c[1] + c[2]).sum::<f32>() / p.rgb.len() as f32;
    assert!((mean(&p) - mean(&small)).abs() < 1e-3, "{} vs {}", mean(&p), mean(&small));
    assert_eq!(fit(&small, 64), small);
}

#[test]
fn an_import_keeps_its_own_size_up_to_what_the_graphics_card_takes() {
    let dir = std::env::temp_dir().join(format!("fc2-pano-{}", std::process::id()));
    let big = Pano { width: 4096, height: 2048, rgb: vec![[0.5, 1.0, 2.0]; 4096 * 2048] };
    let file = encode(&big).unwrap();
    let got = import_bytes(&file, &dir, MAX_WIDTH).unwrap();
    assert_eq!((got.pano.width, got.pano.height, got.shrunk_from), (4096, 2048, None));
    let kept = decode(&std::fs::read(crate::refimage::blob_path(&dir, &got.hash)).unwrap()).unwrap();
    assert_eq!((kept.width, kept.height), (4096, 2048));
    let small = import_bytes(&file, &dir, 1024).unwrap();
    assert_eq!((small.pano.width, small.pano.height, small.shrunk_from), (1024, 512, Some((4096, 2048))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_picture_is_seen_from_inside_and_turns_about_up() {
    assert_eq!(uv(Vec3::X, 0.0), (0.5, 0.5));
    let (left, _) = uv(Vec3::Y, 0.0);
    assert!((left - 0.25).abs() < 1e-6, "looking along +X, +Y is to the left of the picture's middle");
    assert!((uv(Vec3::Z, 0.0).1).abs() < 1e-6);
    let (u, _) = uv(Vec3::X, 90.0);
    assert!((u - 0.25).abs() < 1e-6);
}

#[test]
fn sampling_reads_a_texel_centre_exactly_and_wraps() {
    let p = gradient(8, 4);
    assert_eq!(sample(&p, (2.5 / 8.0, 1.5 / 4.0)), p.rgb[8 + 2]);
    let seam = sample(&p, (0.0, 1.5 / 4.0));
    let (a, b) = (p.rgb[8], p.rgb[8 + 7]);
    assert!(close(seam, [(a[0] + b[0]) / 2.0, a[1], a[2]], 1e-5));
    let look = PanoLook { id: 1, turn: 0.0, exposure: 1.0 };
    assert_eq!(radiance(&p, look, Vec3::X)[2], 0.5);
}

#[test]
fn the_document_round_trips_its_panorama_and_keeps_unknown_fields() {
    let mut doc = Doc::new();
    let env = DocEnv {
        hash: "0123456789abcdef0123456789abcdef".into(),
        name: "sky.hdr".into(),
        turn: 45.0,
        exposure: -1.5,
        saved: None,
        behind: None,
    };
    write(&mut doc, Some(&env), Some((2048, 1024)));
    doc.get_mut(KEY).unwrap()["settings"]["bloom"] = json!(0.3);
    assert_eq!(read(&doc), Some(env.clone()));
    let text = serde_json::to_string(&doc).unwrap();
    let back: Doc = serde_json::from_str(&text).unwrap();
    assert_eq!(read(&back), Some(env.clone()));
    let turned = DocEnv { turn: 90.0, saved: Some("Sky".into()), behind: Some(true), ..env.clone() };
    write(&mut doc, Some(&turned), None);
    assert_eq!(read(&doc), Some(turned));
    assert_eq!(doc[KEY]["settings"]["bloom"], json!(0.3));
    assert_eq!(doc[KEY]["hdr"]["width"], json!(2048));
    write(&mut doc, None, None);
    assert_eq!(read(&doc), None);
    assert!(doc.get(KEY).is_none());
}

#[test]
fn a_turn_keeps_both_ends_and_wraps_past_them() {
    assert_eq!([0.0, 45.0, 360.0, 365.0, -90.0, -360.0].map(turn_of), [0.0, 45.0, 360.0, 5.0, 270.0, 0.0]);
}

#[test]
fn a_fundacad_1_inline_panorama_is_read() {
    use base64::Engine;
    use std::io::Write;
    let rgbe = encode(&gradient(16, 8)).unwrap();
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&rgbe).unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(z.finish().unwrap());
    let sha = "ab".repeat(32);
    let mut doc = Doc::new();
    doc.insert(
        KEY.into(),
        json!({"settings": {"environment": format!("hdr:{sha}"), "envRotation": 400, "envBackground": true}, "hdr": {
            "name": "old.hdr", "width": 16, "height": 8, "encoding": "rgbe-deflate-base64", "sha256": sha, "data": data}}),
    );
    let env = read(&doc).unwrap();
    assert_eq!((env.name.as_str(), env.turn, env.behind), ("old.hdr", 40.0, Some(true)));
    assert_eq!(bytes_of(&doc, None, &env.hash), Some(rgbe));
}

#[test]
fn held_panoramas_are_few_and_tinted() {
    let sky = Pano {
        width: 4,
        height: 2,
        rgb: vec![[0.0, 0.0, 1.0]; 4].into_iter().chain(vec![[1.0, 0.0, 0.0]; 4]).collect(),
    };
    let h = hold(u64::MAX - 7, sky);
    assert_eq!(h.tint, (0x0000ff, 0xff0000));
    assert_eq!((h.light.width, h.light.height), (LIGHT_WIDTH, LIGHT_WIDTH / 2));
    assert!(held(u64::MAX - 7).is_some());
    assert_eq!(id_of("0123456789abcdef0000"), 0x0123_4567_89ab_cdef);
}

#[test]
fn an_inline_panorama_inflating_past_its_cap_is_refused() {
    use base64::Engine;
    use std::io::Write;
    let pack = |n: usize| {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&vec![0u8; n]).unwrap();
        base64::engine::general_purpose::STANDARD.encode(z.finish().unwrap())
    };
    assert_eq!(inflate_base64(&pack(1024)).map(|b| b.len()), Some(1024));
    assert_eq!(inflate_base64(&pack(MAX_INLINE as usize + 1)), None);
}

#[test]
fn a_blob_name_that_is_not_a_hash_is_not_read() {
    let mut doc = Doc::new();
    let sha = "cd".repeat(32);
    doc.insert(
        KEY.into(),
        json!({"settings": {"environment": format!("hdr:{sha}")}, "hdr": {"image": "../../secret"}}),
    );
    assert_eq!(bytes_of(&doc, Some(std::path::Path::new(".")), &sha), None);
    doc.insert(KEY.into(), json!({"settings": {"environment": "hdr:0123456789abcdef"}}));
    assert_eq!(read(&doc), None, "16 hex is neither a blob hash nor a sha256");
}

#[test]
fn each_built_in_room_has_a_picture_of_its_own() {
    let mean = |i: &image::RgbaImage| i.pixels().map(|p| u32::from(p.0[1])).sum::<u32>() / (i.width() * i.height());
    let all = Room::ALL.map(room_thumbnail);
    for (i, a) in all.iter().enumerate() {
        assert_eq!(a.dimensions(), (THUMB_WIDTH, THUMB_WIDTH / 2));
        assert!(all[i + 1..].iter().all(|b| a != b), "{:?} looks like another room", Room::ALL[i]);
    }
    let of = |r: Room| mean(&all[Room::ALL.iter().position(|a| *a == r).unwrap()]);
    assert!(of(Room::Bright) > of(Room::Dusk) + 60, "{} and {}", of(Room::Bright), of(Room::Dusk));
}

#[test]
fn a_thumbnail_shows_the_picture_and_not_one_colour() {
    let t = thumbnail(&gradient(1024, 512));
    assert_eq!(t.dimensions(), (THUMB_WIDTH, THUMB_WIDTH / 2));
    let (left, right) = (t.get_pixel(10, 60).0, t.get_pixel(THUMB_WIDTH - 10, 60).0);
    assert!(right[2] > left[2] + 60, "red grows to the right: {left:?} {right:?}");
    assert_eq!((left[3], right[3]), (255, 255));
}
