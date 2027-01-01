use super::{appearance_key, file_name, size, version_of, wide, RENDER_VERSION};
use crate::viewport::material::finish_of;
use crate::viewport::trace::feed::page_material;
use serde_json::{json, Value};

fn key_of(m: &Value) -> String {
    appearance_key(&page_material(Some(&finish_of(m).unwrap())))
}

fn green(id: &str, name: &str, roughness: f64) -> Value {
    json!({ "id": id, "name": name, "color": "#3a7f2c", "metalness": 0.2, "roughness": roughness, "ior": 1.47 })
}

#[test]
fn a_copy_or_a_rename_shares_one_key() {
    let original = green("m-user-1", "Moss", 0.37);
    let copy: Value = serde_json::from_str(&original.to_string().replace("m-user-1", "m-user-2")).unwrap();
    let renamed = green("m-user-1", "Moss satin", 0.37);
    let k = key_of(&original);
    assert_eq!([key_of(&copy), key_of(&renamed)], [k.clone(), k.clone()]);
    assert_eq!(k.len(), 32);
    assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn a_hundredth_of_roughness_is_another_key() {
    let keys = [0.37, 0.38, 0.62].map(|r| key_of(&green("m-user-1", "Moss", r)));
    assert_ne!(keys[0], keys[1]);
    assert_ne!(keys[1], keys[2]);
    assert_ne!(keys[0], keys[2]);
}

#[test]
fn ior_and_colour_reach_the_key() {
    let base = key_of(&green("m-a", "A", 0.37));
    let mut ior = green("m-a", "A", 0.37);
    ior["ior"] = json!(1.52);
    let mut colour = green("m-a", "A", 0.37);
    colour["color"] = json!("#3a7f2d");
    assert_ne!(key_of(&ior), base);
    assert_ne!(key_of(&colour), base);
}

#[test]
fn the_file_name_carries_the_render_version() {
    let k = key_of(&green("m-a", "A", 0.37));
    assert_eq!(file_name(&k), format!("v{RENDER_VERSION}-{k}.jpg"));
    assert_eq!(version_of(&file_name(&k)), Some(RENDER_VERSION));
    assert_eq!(RENDER_VERSION, 10);
}

#[test]
fn only_preview_names_have_a_version() {
    let names =
        ["v7-0f3a.jpg", "v12-0f3a.jpg", "v1-0f3a.png", "vx-0f3a.jpg", "0f3a.jpg", "v1-0f3a.jpg.42.0.tmp", "", "v-.jpg"];
    assert_eq!(names.map(version_of), [Some(7), Some(12), None, None, None, None, None, None]);
}

#[test]
fn a_wide_picture_has_a_key_a_file_and_a_shape_of_its_own() {
    let key = key_of(&green("a", "a", 0.4));
    let big = wide(&key);
    assert_ne!(file_name(&big), file_name(&key));
    assert_eq!(version_of(&file_name(&big)), Some(RENDER_VERSION));
    let ((w, h), (sw, sh)) = (size(&big), size(&key));
    assert!(w > 2 * h && sw == sh, "{w} by {h}, {sw} by {sh}");
}

#[test]
fn a_picture_is_filed_by_its_file_and_not_by_its_number_in_this_session() {
    use crate::viewport::pictures;
    let _turn = pictures::TURN.lock().unwrap_or_else(|p| p.into_inner());
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-swatch-key", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let kept = |blue: u8| {
        let path = dir.join(format!("{blue}.png"));
        image::RgbaImage::from_pixel(11, 7, image::Rgba([40, 90, blue, 255])).save(&path).unwrap();
        pictures::store(&path, &dir).unwrap().hash
    };
    let (one, two) = (kept(151), kept(152));
    let page = |hash: &str| {
        let mut m = green("m-a", "A", 0.37);
        m["surfaceGraph"] = json!({"nodes": [
            {"id": "p", "type": "picture", "params": {"image": hash}},
            {"id": "bsdf", "type": "principled", "in": {"baseColor": "p"}},
            {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
        ], "output": "out"});
        page_material(Some(&finish_of(&m).unwrap()))
    };
    let waiting = [page(&one), page(&two)].map(|m| appearance_key(&m));
    assert_eq!(waiting[0], waiting[1], "both are the checker until they are loaded");
    pictures::load_now(&dir);
    let (before, other) = (page(&one), appearance_key(&page(&two)));
    let key = appearance_key(&before);
    assert!(key != other && key != waiting[0] && other != waiting[0]);
    pictures::swap_numbers(&one, &two);
    assert_ne!(page(&one).graph, before.graph, "it has another number now");
    assert_eq!([appearance_key(&page(&one)), appearance_key(&page(&two))], [key, other]);
    let _ = std::fs::remove_dir_all(&dir);
}
