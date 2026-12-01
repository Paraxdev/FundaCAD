use std::path::Path;

use super::capture::*;

#[test]
fn the_save_dialog_offers_the_documents_name() {
    assert_eq!(screenshot_name(Some(Path::new("D:/parts/wall-bracket.funda"))), "wall-bracket.png");
    assert_eq!(screenshot_name(None), "screenshot.png");
}

#[test]
fn a_picture_encodes_as_png() {
    let png = encode_png(&[255, 0, 0, 255, 0, 255, 0, 255], 2, 1).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert!(encode_png(&[0; 4], 2, 1).is_err());
}
