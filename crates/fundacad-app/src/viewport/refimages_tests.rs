use std::sync::Arc;

use serde_json::json;

use super::{RefImages, Slot};
use crate::refimage::{decode::Rgba, picture, read, RefImage};

fn image(id: &str, hash: char) -> RefImage {
    read(&json!({"id": id, "image": hash.to_string().repeat(32)})).unwrap()
}

fn ready() -> Slot {
    Slot::Ready(Arc::new(Rgba { width: 1, height: 1, data: vec![0; 4], mips: Vec::new() }))
}

#[test]
fn a_reference_image_drag_blocks_live_replacement_until_release() {
    use glam::{DVec2, Vec3};
    let mut v = super::Viewport::new();
    v.ref_images_state.drag = Some(super::Drag {
        id: "ri2".into(),
        plane: super::Plane::on_face(Vec3::new(4.0, 7.0, 3.0), Vec3::new(1.0, -2.0, 3.0)),
        from: DVec2::new(9.0, -2.0),
        start: [3.0, 5.0],
    });
    assert!(v.busy());
    assert!(v.ref_release());
    assert!(!v.busy());
}

#[test]
fn a_gone_image_drops_its_pixels_and_the_panel_selection() {
    let mut s = RefImages { selected: Some("ri2".into()), ..Default::default() };
    s.pixels.insert(picture(&image("ri1", 'a')), ready());
    s.pixels.insert(picture(&image("ri2", 'b')), Slot::Missing);
    s.forget_gone(&[image("ri1", 'a'), image("ri2", 'b')]);
    assert_eq!(s.pixels.len(), 2);
    assert_eq!(s.selected.as_deref(), Some("ri2"));
    s.forget_gone(&[image("ri1", 'a')]);
    assert!(s.pixels.contains_key(&picture(&image("ri1", 'a'))));
    assert!(
        !s.pixels.contains_key(&picture(&image("ri2", 'b'))),
        "a picture missing once is looked for again on a new insert"
    );
    assert_eq!(s.selected, None);
}
