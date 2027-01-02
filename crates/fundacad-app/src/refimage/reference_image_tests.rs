use std::path::PathBuf;

use fundacad_client::Doc;
use glam::DVec2;
use serde_json::{json, Value};

use super::decode::{self, fit, MAX_TEXTURE};
use super::*;
use crate::selection::Pick;

const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_HEAD: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0, 0x10];

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-refimage-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8 * 40, y as u8 * 40, 7, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 100, 50]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

fn doc() -> Doc {
    let mut d = crate::files::new_document();
    d.insert("features".into(), json!([{"id": "s1", "type": "sketch", "plane": "XY"}]));
    d
}

fn placed(width: f64, px: [f64; 2], angle: f64, flip_x: bool, flip_y: bool) -> RefImage {
    let mut e = entry("ri1", "a.png", &"0".repeat(32), "image/png", [1, 1], &Anchor::Named("XY".into()));
    e.insert("px".into(), json!(px));
    e.insert("width".into(), json!(width));
    e.insert("angle".into(), json!(angle));
    e.insert("flipX".into(), json!(flip_x));
    e.insert("flipY".into(), json!(flip_y));
    read(&Value::Object(e)).unwrap()
}

fn near(a: DVec2, b: [f64; 2]) -> bool {
    (a - DVec2::from(b)).length() < 1e-9
}

#[test]
fn the_magic_bytes_decide_the_kind() {
    assert_eq!(check(PNG_HEAD), Ok("image/png"));
    assert_eq!(check(JPEG_HEAD), Ok("image/jpeg"));
    assert_eq!(check(b"GIF89a......"), Err(Refusal::Type));
    assert_eq!(check(b"\x89PN"), Err(Refusal::Type));
    assert_eq!(check(&[]), Err(Refusal::Type));
    assert_eq!(check(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), Err(Refusal::Type));
    let mut big = vec![0u8; MAX_BYTES as usize + 1];
    big[..PNG_HEAD.len()].copy_from_slice(PNG_HEAD);
    assert_eq!(check(&big), Err(Refusal::TooLarge));
    big.truncate(MAX_BYTES as usize);
    assert_eq!(check(&big), Ok("image/png"));
}

#[test]
fn a_png_and_a_jpeg_decode_and_a_fake_does_not() {
    assert_eq!(decode::size(&png(3, 2)), Ok([3, 2]));
    let rgba = decode::pixels(&png(3, 2)).unwrap();
    assert_eq!((rgba.width, rgba.height, rgba.data.len()), (3, 2, 24));
    assert_eq!(&rgba.data[4..8], &[40, 0, 7, 255]);
    assert_eq!(decode::size(&jpeg(16, 8)), Ok([16, 8]));
    assert_eq!(decode::pixels(&jpeg(16, 8)).map(|p| (p.width, p.height)), Ok((16, 8)));
    let mut fake = PNG_HEAD.to_vec();
    fake.extend_from_slice(b"not really a png");
    assert_eq!(decode::size(&fake), Err(Refusal::Unreadable));
    assert_eq!(decode::pixels(b"plain text"), Err(Refusal::Type));
}

#[test]
fn a_large_picture_fits_the_texture_cap_at_its_aspect() {
    assert_eq!(fit(400, 300), (400, 300));
    assert_eq!(fit(8192, 4096), (MAX_TEXTURE, 2048));
    assert_eq!(fit(1000, 9000), (455, MAX_TEXTURE));
    assert_eq!(fit(100_000, 1), (MAX_TEXTURE, 1));
}

#[test]
fn the_quad_corners_follow_width_aspect_angle_and_flips() {
    let r = placed(100.0, [200.0, 100.0], 0.0, false, false);
    assert_eq!(height_of(&r), 50.0);
    let c = corners(&r);
    assert!(
        near(c[0], [-50.0, 25.0])
            && near(c[1], [50.0, 25.0])
            && near(c[2], [50.0, -25.0])
            && near(c[3], [-50.0, -25.0])
    );

    let turned = corners(&placed(100.0, [200.0, 100.0], 90.0, false, false));
    assert!(near(turned[0], [-25.0, -50.0]) && near(turned[1], [-25.0, 50.0]), "{turned:?}");

    let fx = corners(&placed(100.0, [200.0, 100.0], 0.0, true, false));
    assert!(near(fx[0], [50.0, 25.0]) && near(fx[1], [-50.0, 25.0]));
    let fy = corners(&placed(100.0, [200.0, 100.0], 0.0, false, true));
    assert!(near(fy[0], [-50.0, -25.0]) && near(fy[2], [50.0, 25.0]));

    let mut moved = placed(10.0, [1.0, 1.0], 0.0, false, false);
    moved.at = [5.0, -5.0];
    assert!(near(corners(&moved)[0], [0.0, 0.0]));
}

#[test]
fn the_world_corners_sit_on_the_plane_or_follow_the_datum() {
    let mut r = placed(100.0, [100.0, 100.0], 0.0, false, false);
    r.plane = json!("XZ");
    let c = world_corners(&r, &Default::default());
    assert_eq!(c[0], glam::Vec3::new(-50.0, 0.0, 50.0));
    assert_eq!(c[2], glam::Vec3::new(50.0, 0.0, -50.0));

    r.plane_id = Some("d1".into());
    let result = json!({"datumPlanes": {"d1": {"origin": [0, 0, 10], "normal": [0, 0, 1], "xdir": [1, 0, 0]}}});
    let c = world_corners(&r, result.as_object().unwrap());
    assert_eq!(c[0], glam::Vec3::new(-50.0, 50.0, 10.0));
}

#[test]
fn reading_fills_fc1_defaults_and_skips_entries_without_an_image() {
    let d: Doc = serde_json::from_value(json!({
        "referenceImages": [
            {"id": "ri1", "image": "0123456789abcdef0123456789abcdef", "opacity": 7, "width": -3, "plane": "nope"},
            {"id": "ri2", "image": "not a hash"},
            {"image": "0123456789abcdef0123456789abcdef"}
        ]
    }))
    .unwrap();
    let l = list(&d);
    assert_eq!(l.len(), 1);
    let r = &l[0];
    assert_eq!((r.name.as_str(), r.mime.as_str()), ("ri1", "image/png"));
    assert_eq!((r.width, r.opacity, r.px), (START_WIDTH, 1.0, [1.0, 1.0]));
    assert_eq!(r.plane, json!("XY"));
    assert!(!r.hidden && !r.locked && !r.flip_x && !r.flip_y);
}

/// 40 by 20, red left of the middle and blue right of it, marked as held the `held` way.
pub(crate) fn photo(held: u8) -> Vec<u8> {
    let half = |x| if x < 20 { image::Rgb([250, 0, 0]) } else { image::Rgb([0, 0, 250]) };
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(40, 20, |x, _| half(x)).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    let mut mark = b"\xff\xe1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    mark.extend([held, 0, 0, 0, 0, 0, 0, 0]);
    let mut bytes = out.into_inner();
    bytes.splice(2..2, mark);
    bytes
}

#[test]
fn a_photo_stands_the_way_its_camera_was_held() {
    let red = |p: &decode::Rgba, x: u32, y: u32| p.data[((y * p.width + x) * 4) as usize] > 128;
    let [plain, upside_down, on_its_side] = [1, 3, 6].map(photo);
    assert_eq!(
        [&plain, &upside_down, &on_its_side].map(|b| decode::photo_size(b)),
        [Ok([40, 20]), Ok([40, 20]), Ok([20, 40])]
    );
    let p = decode::photo(&on_its_side, true, [20, 40]).unwrap();
    assert_eq!((p.width, p.height, red(&p, 10, 5), red(&p, 10, 35)), (20, 40, true, false));
    let p = decode::photo(&upside_down, true, [40, 20]).unwrap();
    assert!(!red(&p, 5, 10) && red(&p, 35, 10));
    let p = decode::photo(&plain, true, [40, 20]).unwrap();
    assert!(red(&p, 5, 10) && !red(&p, 35, 10));

    // Entries without the mark: this app's old ones hold the stored size, FundaCAD 1's the turned one.
    let old = decode::photo(&on_its_side, false, [40, 20]).unwrap();
    assert_eq!((old.width, old.height, red(&old, 5, 10)), (40, 20, true));
    let one = decode::photo(&on_its_side, false, [20, 40]).unwrap();
    assert_eq!((one.width, one.height, red(&one, 10, 5)), (20, 40, true));
}

#[test]
fn a_patch_keeps_fields_this_build_does_not_know_and_a_removal_drops_the_empty_list() {
    let mut d = doc();
    insert(&mut d, entry("ri1", "a.png", &"a".repeat(32), "image/png", [4, 2], &Anchor::Named("XZ".into())));
    d[KEY][0]["calibratedFrom"] = json!([1, 2]);
    assert_eq!(fresh_id(&d), "ri2");
    let change = json!({"width": 40.0, "hidden": true});
    patch(&mut d, "ri1", change.as_object().unwrap()).unwrap();
    assert_eq!(d[KEY][0]["calibratedFrom"], json!([1, 2]));
    let r = &list(&d)[0];
    assert_eq!((r.width, r.hidden, r.px), (40.0, true, [4.0, 2.0]));
    assert!(patch(&mut d, "nope", change.as_object().unwrap()).is_err());
    remove(&mut d, "ri1").unwrap();
    assert!(!d.contains_key(KEY));
    assert_eq!(d, doc());
}

#[test]
fn the_selection_picks_the_anchor() {
    let datum = |id: &str| (id == "d1").then(|| Plane::named("YZ").unwrap());
    let flat = |_: &Pick| true;
    assert_eq!(anchor_of(&[], datum, flat), Anchor::Named("XY".into()));
    assert_eq!(anchor_of(&[Pick::Plane { id: "XZ".into() }], datum, flat), Anchor::Named("XZ".into()));
    let a = anchor_of(&[Pick::Body { body: "b".into() }, Pick::Plane { id: "d1".into() }], datum, flat);
    assert!(matches!(a, Anchor::Datum { ref id, .. } if id == "d1"));
    let face = Pick::Face { body: "b".into(), face: 3, point: [0.0, 0.0, 5.0], normal: [0.0, 0.0, 1.0] };
    let Anchor::Face(spec) = anchor_of(std::slice::from_ref(&face), datum, flat) else { panic!("a flat face") };
    assert_eq!(Plane::from_spec(&spec).unwrap().origin, glam::DVec3::new(0.0, 0.0, 5.0));
    assert_eq!(anchor_of(&[face], datum, |_| false), Anchor::Named("XY".into()));
}

#[test]
fn an_image_survives_save_and_reopen_with_its_bytes() {
    let dir = scratch("roundtrip");
    let (blobs, reopened) = (dir.join("blobs"), dir.join("reopened"));
    let bytes = png(5, 3);
    let hash = store_blob(&blobs, &bytes).unwrap();
    assert_eq!(store_blob(&blobs, &bytes), Ok(hash.clone()));
    let mut d = doc();
    let anchor = Anchor::Datum { id: "d1".into(), plane: Plane::named("XZ").unwrap().spec() };
    insert(&mut d, entry("ri1", "bracket.png", &hash, "image/png", [5, 3], &anchor));
    let change = json!({"angle": 30.0, "flipY": true, "opacity": 0.8, "locked": true});
    patch(&mut d, "ri1", change.as_object().unwrap()).unwrap();
    for name in ["part.funda", "part.funda.json", "part.fundab"] {
        let path = dir.join(name);
        crate::files::write(&path, &d, Some(&blobs)).unwrap();
        let _ = std::fs::remove_dir_all(&reopened);
        let text = fundacad_format::read_document(&path, &reopened).unwrap();
        let back: Doc = serde_json::from_str(&text).unwrap();
        assert_eq!(list(&back), list(&d), "{name}");
        assert_eq!(back[KEY], d[KEY], "{name}");
        assert_eq!(std::fs::read(blob_path(&reopened, &hash)).unwrap(), bytes, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_without_images_opens_and_saves_without_them() {
    let dir = scratch("old");
    let path = dir.join("old.funda");
    let old = json!({"version": 1, "parameters": {}, "features": [{"id": "s1", "type": "sketch", "plane": "XY"}]});
    std::fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    let text = fundacad_format::read_document(&path, &dir.join("blobs")).unwrap();
    let back: Doc = serde_json::from_str(&text).unwrap();
    assert!(list(&back).is_empty());
    crate::files::write(&path, &back, Some(&dir.join("blobs"))).unwrap();
    let again: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(again.get(KEY).is_none() && again.get("geometry").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_truncated_or_corrupted_picture_is_refused_without_a_panic() {
    for (whole, w, h) in [(png(6, 4), 6, 4), (jpeg(64, 48), 64, 48)] {
        for cut in [whole.len() / 4, whole.len() / 2, whole.len() - 3] {
            let r = decode::pixels(&whole[..cut]);
            assert!(r.is_err() || r.as_ref().is_ok_and(|p| (p.width, p.height) == (w, h)), "cut at {cut}");
        }
        let mut noisy = whole.clone();
        for b in noisy.iter_mut().skip(40).step_by(7) {
            *b ^= 0x5a;
        }
        let _ = decode::pixels(&noisy);
    }
    let mut huge = png(1, 1);
    huge[16..24].copy_from_slice(&[0, 0x01, 0, 0, 0, 0x01, 0, 0]);
    assert_eq!(decode::size(&huge), Err(Refusal::Unreadable), "a 65536 square header is over the pixel cap");
}

#[test]
fn a_repeated_id_reads_as_its_first_entry() {
    let mut d = doc();
    let hash = "a".repeat(32);
    d.insert(KEY.into(), json!([{"id": "ri1", "image": hash, "width": 10}, {"id": "ri1", "image": hash, "width": 20}]));
    let l = list(&d);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].width, 10.0);
}

#[test]
fn plane_to_image_undoes_image_to_plane_and_tells_on_from_off() {
    let mut r = placed(80., [400., 200.], 30., true, false);
    r.at = [5., -7.];
    for uv in [[0.001, 0.002], [0.999, 0.001], [0.25, 0.75], [0.5, 0.5]] {
        let p = image_to_plane(&r, DVec2::from(uv));
        assert!(near(plane_to_image(&r, p), uv));
        assert!(on_image(&r, p));
    }
    assert!(!on_image(&r, image_to_plane(&r, DVec2::new(1.1, 0.5))));
    assert!(!on_image(&r, image_to_plane(&r, DVec2::new(0.5, -0.01))));
}

#[test]
fn calibrating_scales_about_the_first_point() {
    let mut r = placed(100., [200., 100.], 0., false, false);
    r.at = [10., 0.];
    let (a, b) = (DVec2::new(0., 0.), DVec2::new(20., 0.));
    let (at, width) = calibrate(&r, a, b, 50.).unwrap();
    assert!((width - 250.).abs() < 1e-9);
    assert!(near(DVec2::from(at), [25., 0.]));
    let mut after = r.clone();
    after.at = at;
    after.width = width;
    let ua = plane_to_image(&r, a);
    let ub = plane_to_image(&r, b);
    assert!(near(image_to_plane(&after, ua), [0., 0.]), "the first point stays put");
    assert!(((image_to_plane(&after, ub) - image_to_plane(&after, ua)).length() - 50.).abs() < 1e-9);
}

#[test]
fn calibrating_refuses_coincident_points_and_a_distance_that_is_not_a_length() {
    let r = placed(100., [1., 1.], 0., false, false);
    let a = DVec2::new(3., 4.);
    assert_eq!(calibrate(&r, a, a, 10.), None);
    for d in [0., -5., f64::NAN, f64::INFINITY] {
        assert_eq!(calibrate(&r, a, DVec2::ZERO, d), None);
    }
}

#[test]
fn a_drag_moves_the_centre_by_the_cursor_travel_on_the_plane() {
    assert_eq!(dragged([10., 20.], DVec2::new(1., 1.), DVec2::new(4., -3.)), [13., 16.]);
}

#[test]
fn a_cursor_ray_meets_a_tilted_plane_in_its_own_frame() {
    use glam::Vec3;
    let xz = Plane::named("XZ").unwrap();
    let hit = ray_on_plane(&xz, Vec3::new(3., 50., 4.), Vec3::new(0., -1., 0.)).unwrap();
    assert!((xz.to_3d(hit) - glam::DVec3::new(3., 0., 4.)).length() < 1e-9);
    assert_eq!(ray_on_plane(&xz, Vec3::new(0., 50., 0.), Vec3::new(1., 0., 0.)), None, "along the plane");
    assert_eq!(ray_on_plane(&xz, Vec3::new(0., 50., 0.), Vec3::new(0., 1., 0.)), None, "away from it");
}

#[test]
fn the_mip_chain_halves_down_to_one_pixel_and_averages_in_linear_light() {
    use super::mips::{chain, half};
    let checker: Vec<u8> =
        (0..4 * 6).flat_map(|i| if (i % 4 + i / 4) % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }).collect();
    let base = decode::Rgba { width: 4, height: 6, data: checker, mips: Vec::new() };
    let sizes: Vec<(u32, u32)> = chain(&base).iter().map(|l| (l.width, l.height)).collect();
    assert_eq!(sizes, [(2, 3), (1, 1)]);
    let grey = half(&base);
    assert_eq!(&grey.data[..4], &[188, 188, 188, 255], "half white in linear light is sRGB 188, not 128");
    let alone = decode::Rgba { width: 1, height: 1, data: vec![9; 4], mips: Vec::new() };
    assert!(chain(&alone).is_empty());
}

#[test]
fn a_transparent_pixel_does_not_bleed_its_colour_into_the_level_below() {
    let data = [[255, 0, 0, 255], [0, 255, 0, 0], [255, 0, 0, 255], [0, 255, 0, 0]].concat();
    let l = super::mips::half(&decode::Rgba { width: 2, height: 2, data, mips: Vec::new() });
    assert_eq!(l.data, [255, 0, 0, 128]);
}

#[test]
fn a_decoded_picture_carries_its_levels() {
    let p = decode::pixels(&png(5, 3)).unwrap();
    let sizes: Vec<(u32, u32)> = p.mips.iter().map(|l| (l.width, l.height)).collect();
    assert_eq!(sizes, [(2, 1), (1, 1)]);
}

#[test]
fn calibrating_a_turned_and_flipped_image_keeps_the_first_point_and_sets_the_distance() {
    for (angle, fx, fy) in [(37., false, false), (-120., true, false), (90., true, true), (200., false, true)] {
        let mut r = placed(60., [300., 200.], angle, fx, fy);
        r.at = [12., -4.];
        let (ua, ub) = (DVec2::new(0.2, 0.3), DVec2::new(0.9, 0.7));
        let (a, b) = (image_to_plane(&r, ua), image_to_plane(&r, ub));
        let (at, width) = calibrate(&r, a, b, 75.).unwrap();
        let mut after = r.clone();
        after.at = at;
        after.width = width;
        assert!(near(image_to_plane(&after, ua), a.into()), "{angle} {fx} {fy}");
        assert!((image_to_plane(&after, ub).distance(image_to_plane(&after, ua)) - 75.).abs() < 1e-9);
    }
}
