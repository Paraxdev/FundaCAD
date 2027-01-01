use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::{atlas, decoded, load_now, number, revision, status, store, take_files, with_files, Status, Use, TURN};
use crate::refimage::{decode, Refusal};
use crate::viewport::shader_graph::Graph;
use crate::viewport::shader_program::compile;

/// A folder of its own, gone with the test.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Scratch {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-pictures-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file(name: &str, w: u32, h: u32, seed: u8, format: ImageFormat) -> (Scratch, std::path::PathBuf) {
    let dir = Scratch::new();
    let img = RgbaImage::from_fn(w, h, |x, y| Rgba([x as u8, y as u8, seed, 255]));
    let mut out = Cursor::new(vec![]);
    let img = DynamicImage::ImageRgba8(img);
    let img = if format == ImageFormat::Jpeg { DynamicImage::ImageRgb8(img.to_rgb8()) } else { img };
    img.write_to(&mut out, format).unwrap();
    let path = dir.0.join(name);
    std::fs::write(&path, out.into_inner()).unwrap();
    (dir, path)
}

fn program(hash: &str) -> crate::viewport::shader_program::Program {
    let g = serde_json::json!({"nodes": [
        {"id": "p", "type": "picture", "params": {"image": hash}},
        {"id": "bsdf", "type": "principled", "in": {"baseColor": "p"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"});
    compile(&Graph::of_json(&g).unwrap())
}

#[test]
fn each_format_is_stored_by_hash_and_packed_for_the_program_that_names_it() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    for (k, (name, format)) in
        [("a.png", ImageFormat::Png), ("b.JPG", ImageFormat::Jpeg), ("c.webp", ImageFormat::WebP)]
            .into_iter()
            .enumerate()
    {
        let (dir, path) = file(name, 37, 21, 101 + k as u8, format);
        let hash = store(&path, &dir.0).unwrap().hash;
        assert_eq!(number(&hash, Use::Color), 0, "nothing is drawn before it is decoded");
        assert!(
            atlas([program(&hash).used()].into_iter()).key == 0
                || atlas([program(&hash).used()].into_iter()).layers <= 1
        );
        let before = revision();
        load_now(&dir.0);
        assert!(revision() > before);
        assert_eq!(status(&hash, Use::Color), Status::Ready { size: [37, 21], smaller: false }, "{name}");
        let id = number(&hash, Use::Color);
        assert!(id > 0);
        let p = program(&hash);
        assert_eq!(super::shader_program::pictures_in(p.used()).collect::<Vec<_>>(), [id]);
        assert!(atlas([p.used()].into_iter()).width >= 37);
    }
}

#[test]
fn a_body_takes_its_picture_on_when_it_lands() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (dir, path) = file("worn.png", 23, 17, 64, ImageFormat::Png);
    let hash = store(&path, &dir.0).unwrap().hash;
    let doc = serde_json::json!({
        "materials": [{"id": "m-worn", "name": "Worn", "color": "#808080", "surfaceGraph": {"nodes": [
            {"id": "p", "type": "picture", "params": {"image": hash}},
            {"id": "bsdf", "type": "principled", "in": {"baseColor": "p"}},
            {"id": "out", "type": "output", "in": {"surface": "bsdf"}}], "output": "out"}}],
        "bodyMaterial": {"body1": "m-worn"}
    });
    let shown = || {
        let worn = crate::viewport::material::per_body(doc.as_object(), ["body1"].into_iter());
        super::shader_program::pictures_in(worn[0].as_ref().unwrap().graph.used()).collect::<Vec<_>>()
    };
    assert!(shown().is_empty());
    load_now(&dir.0);
    assert_eq!(shown(), [number(&hash, Use::Color)]);
}

#[test]
fn a_missing_and_a_broken_file_say_so_and_draw_the_checker() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let dir = Scratch::new();
    let missing = "0123456789abcdef0123456789abcd01";
    let broken = "0123456789abcdef0123456789abcd02";
    let at = crate::refimage::blob_path(&dir.0, broken);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, b"\x89PNG\r\n\x1a\nnothing").unwrap();
    for hash in [missing, broken] {
        assert_eq!(number(hash, Use::Color), 0);
    }
    load_now(&dir.0);
    assert_eq!(status(missing, Use::Color), Status::Missing);
    assert_eq!(status(broken, Use::Color), Status::Broken);
    for hash in [missing, broken, "not a hash", "../../x"] {
        let p = program(hash);
        assert!(!p.is_empty(), "the node still draws");
        assert_eq!(super::shader_program::pictures_in(p.used()).count(), 0);
    }
    assert_eq!(status("not a hash", Use::Color), Status::Broken);
}

#[test]
fn a_file_that_is_no_picture_is_refused() {
    let dir = Scratch::new();
    let text = dir.0.join("a.png");
    std::fs::write(&text, "not a picture").unwrap();
    assert!(matches!(store(&text, &dir.0), Err(Refusal::Type)));
    assert!(matches!(store(&dir.0.join("none.png"), &dir.0), Err(Refusal::Unreadable)));
}

#[test]
fn data_keeps_its_numbers_and_averages_them_plainly_while_a_color_averages_light() {
    let img = RgbaImage::from_fn(2, 2, |x, _| if x == 0 { Rgba([0, 0, 0, 255]) } else { Rgba([255, 255, 255, 255]) });
    let mut out = Cursor::new(vec![]);
    DynamicImage::ImageRgba8(img).write_to(&mut out, ImageFormat::Png).unwrap();
    let last = |how| decoded(out.get_ref(), how).unwrap().0.levels.last().unwrap().data[0];
    assert!((127..=128).contains(&last(Use::Data)), "{}", last(Use::Data));
    assert!((186..=190).contains(&last(Use::Color)), "half the light is a brighter sRGB: {}", last(Use::Color));
}

#[test]
fn a_huge_picture_is_cut_to_the_largest_texture_and_keeps_its_shape() {
    let img = RgbaImage::from_pixel(5000, 40, Rgba([9, 8, 7, 255]));
    let mut out = Cursor::new(vec![]);
    DynamicImage::ImageRgba8(img).write_to(&mut out, ImageFormat::Png).unwrap();
    let (p, size) = decoded(out.get_ref(), Use::Color).unwrap();
    assert_eq!(size, [5000, 40]);
    let l = &p.levels[0];
    assert!(l.width <= 4096 && l.width > 2000, "{}", l.width);
    assert!((l.width as f32 / l.height as f32 / 125.0 - 1.0).abs() < 0.05, "{} x {}", l.width, l.height);
}

#[test]
fn a_library_file_carries_its_pictures_to_another_store() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (dir, path) = file("logo.png", 9, 5, 222, ImageFormat::Png);
    let hash = store(&path, &dir.0).unwrap().hash;
    let gone = "0123456789abcdef0123456789abcdf3";
    let with = |id: &str, image: &str| {
        serde_json::json!({"id": id, "name": id, "color": "#808080", "surfaceGraph": {"nodes": [
            {"id": "p", "type": "picture", "params": {"image": image}}, {"id": "o", "type": "output"}], "output": "o"}})
    };
    let plain = crate::viewport::material::serialize_library(&[serde_json::json!({"id": "a", "color": "#808080"})]);
    assert_eq!(with_files(plain.clone(), &dir.0), plain, "a library without pictures is written as before");
    let text = crate::viewport::material::serialize_library(&[with("a", &hash), with("b", gone)]);
    let text = with_files(text, &dir.0);
    let carried: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(carried["pictures"].as_object().unwrap().keys().collect::<Vec<_>>(), [&hash]);
    let (materials, problem) = crate::viewport::material::parse_library(&text, &[]);
    assert_eq!((materials.len(), problem), (2, None));
    let other = Scratch::new();
    take_files(&text, &other.0);
    let at = |d: &Scratch, h: &str| std::fs::read(crate::refimage::blob_path(&d.0, h)).ok();
    assert_eq!(at(&other, &hash), at(&dir, &hash));
    let wrong = text.replace(&hash, gone);
    take_files(&wrong, &other.0);
    assert_eq!(at(&other, gone), None, "a file that is not what its name says is not kept");
}

fn material_of(hash: &str) -> fundacad_tracer::PageMaterial {
    let mut f = crate::viewport::material::Finish::plain(0x3060c0);
    f.graph = program(hash);
    crate::viewport::trace::feed::page_material(Some(&f))
}

#[test]
#[ignore = "needs a GPU"]
fn a_material_swatch_shows_its_picture() {
    use crate::viewport::trace::studio_ball::{stage, SIDE};
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let dir = Scratch::new();
    let path = dir.0.join("red.png");
    RgbaImage::from_pixel(61, 43, Rgba([230, 20, 20, 255])).save(&path).unwrap();
    let hash = store(&path, &dir.0).unwrap().hash;
    program(&hash);
    load_now(&dir.0);
    let mut t = fundacad_tracer::Tracer::new(Default::default()).expect("a tracer");
    let middle = |t: &mut fundacad_tracer::Tracer, m| {
        stage(t, m, (SIDE, SIDE));
        t.render_samples(16);
        let at = ((SIDE / 2 * SIDE + SIDE / 2) * 4) as usize;
        let px = t.resolve();
        [px[at], px[at + 1], px[at + 2]].map(i32::from)
    };
    let red = middle(&mut t, material_of(&hash));
    assert!(red[0] > 2 * red[1] && red[0] > 2 * red[2], "the ball wears the red picture: {red:?}");
    let gray = middle(&mut t, material_of("0123456789abcdef0123456789abcd77"));
    assert!((gray[0] - gray[1]).abs() < 25, "a picture that is not there leaves the checker: {gray:?}");
}

#[test]
fn asking_how_a_picture_stands_has_it_loaded() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (dir, path) = file("unwired.png", 13, 6, 153, ImageFormat::Png);
    let hash = store(&path, &dir.0).unwrap().hash;
    let gone = "0123456789abcdef0123456789abcd79";
    assert_eq!([status(&hash, Use::Data), status(gone, Use::Data)], [Status::Loading; 2]);
    load_now(&dir.0);
    assert_eq!(status(&hash, Use::Data), Status::Ready { size: [13, 6], smaller: false });
    assert_eq!(status(gone, Use::Data), Status::Missing);
}

#[test]
fn storing_a_picture_past_the_largest_texture_says_it_is_drawn_smaller() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    for (w, smaller) in [(4096, false), (4097, true)] {
        let (dir, path) = file("wide.png", w, 3, 154, ImageFormat::Png);
        assert_eq!(store(&path, &dir.0).unwrap().smaller, smaller, "{w}");
    }
}

#[test]
fn a_body_wears_its_picture_once_it_has_loaded() {
    let _turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    let (dir, path) = file("worn.png", 9, 9, 177, ImageFormat::Png);
    let hash = store(&path, &dir.0).unwrap().hash;
    let doc = serde_json::json!({
        "materials": [{"id": "m-p", "name": "P", "color": "#ffffff", "surfaceGraph": {"nodes": [
            {"id": "p", "type": "picture", "params": {"image": hash}},
            {"id": "bsdf", "type": "principled", "in": {"baseColor": "p"}},
            {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
        ], "output": "out"}}],
        "bodyMaterial": {"b1": "m-p"}
    });
    let worn = || {
        let f = crate::viewport::material::per_body(doc.as_object(), ["b1"].into_iter()).remove(0).unwrap();
        super::shader_program::pictures_in(f.graph.used()).collect::<Vec<_>>()
    };
    assert!(worn().is_empty(), "nothing is drawn before it is decoded");
    load_now(&dir.0);
    assert_eq!(worn(), [number(&hash, Use::Color)]);
}

#[test]
fn a_photo_taken_on_its_side_stands_upright_on_a_material() {
    let dir = Scratch::new();
    let path = dir.0.join("held.jpg");
    for (held, size) in [(1, [40, 20]), (6, [20, 40])] {
        let bytes = crate::refimage::tests::photo(held);
        std::fs::write(&path, &bytes).unwrap();
        let hash = store(&path, &dir.0).unwrap().hash;
        let kept = std::fs::read(crate::refimage::blob_path(&dir.0, &hash)).unwrap();
        assert_eq!(kept == bytes, held == 1, "only a turned one is written again");
        let p = decode::pixels(&kept).unwrap();
        assert_eq!([p.width, p.height], size);
        assert!(p.data[((3 * p.width + 3) * 4) as usize] > 128, "red is at the top left");
    }
}
