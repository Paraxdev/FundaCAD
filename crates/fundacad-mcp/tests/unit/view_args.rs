use fundacad_mcp::server::{image_side, MAX_IMAGE_PX};
use serde_json::json;

#[test]
fn a_render_side_rounds_a_fraction_and_refuses_what_is_not_a_number() {
    assert_eq!(image_side(None, "width", 640), Ok(640));
    assert_eq!(image_side(Some(&json!(0)), "width", 640), Ok(640));
    assert_eq!(image_side(Some(&json!(800)), "width", 640), Ok(800));
    assert_eq!(image_side(Some(&json!(800.0)), "width", 640), Ok(800));
    assert_eq!(image_side(Some(&json!(799.6)), "width", 640), Ok(800));
    assert_eq!(image_side(Some(&json!(1e12)), "width", 640), Ok(MAX_IMAGE_PX as u32));
    assert_eq!(image_side(Some(&json!(-5.5)), "height", 480), Ok(64));
    let err = image_side(Some(&json!("800")), "height", 480).unwrap_err();
    assert!(err.contains("`height`"), "{err}");
    assert!(image_side(Some(&json!(true)), "width", 640).is_err());
}

#[test]
fn highlighted_faces_default_to_the_first_body_drawn() {
    use fundacad_mcp::server::highlight_body;
    let drawn = vec!["body2".to_string(), "body3".to_string()];
    assert_eq!(highlight_body(None, Some(&drawn), "body1"), "body2");
    assert_eq!(highlight_body(None, None, "body1"), "body1");
    assert_eq!(highlight_body(Some("body3"), Some(&drawn), "body1"), "body3");
}
