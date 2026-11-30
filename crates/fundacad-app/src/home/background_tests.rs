use std::path::PathBuf;

use super::background::{image_path_in, sniff, store_image_in, Background, ImageKind, StoreError, MAX_IMAGE_BYTES};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest";
const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0, 0x10];

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-home-bg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_background_reads_back_from_its_id_and_defaults_to_paper() {
    for b in Background::ALL {
        assert_eq!(Background::parse(Some(b.id())), b);
    }
    assert_eq!(Background::parse(Some("video")), Background::Paper);
    assert_eq!(Background::parse(None), Background::Paper);
    assert_eq!(Background::Image.label(), "Your own image");
}

#[test]
fn only_png_and_jpeg_are_taken() {
    assert_eq!(sniff(PNG), Some(ImageKind::Png));
    assert_eq!(sniff(JPEG), Some(ImageKind::Jpeg));
    assert_eq!(sniff(b"GIF89a"), None);
    assert_eq!(sniff(b""), None);
}

#[test]
fn a_stored_picture_replaces_the_one_before() {
    let dir = temp("store");
    let src = dir.join("in");
    std::fs::create_dir_all(&src).unwrap();
    let (png, jpeg) = (src.join("a.png"), src.join("b.jpeg"));
    std::fs::write(&png, PNG).unwrap();
    std::fs::write(&jpeg, JPEG).unwrap();
    let store = dir.join("settings");
    assert_eq!(image_path_in(&store), None);
    let first = store_image_in(&store, &png, 1).unwrap();
    assert_eq!(first.extension().unwrap(), "png");
    assert_eq!(image_path_in(&store), Some(first.clone()));
    let second = store_image_in(&store, &jpeg, 2).unwrap();
    assert_eq!(second.extension().unwrap(), "jpg");
    assert_eq!(image_path_in(&store), Some(second.clone()));
    assert!(!first.exists());
    assert_eq!(std::fs::read(&second).unwrap(), JPEG);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_or_missing_or_huge_file_is_refused() {
    let dir = temp("refuse");
    let gif = dir.join("a.gif");
    std::fs::write(&gif, b"GIF89a....").unwrap();
    assert_eq!(store_image_in(&dir, &gif, 1), Err(StoreError::Type));
    assert_eq!(store_image_in(&dir, &dir.join("gone.png"), 1), Err(StoreError::Unreadable));
    let big = dir.join("big.png");
    let f = std::fs::File::create(&big).unwrap();
    std::io::Write::write_all(&mut &f, PNG).unwrap();
    f.set_len(MAX_IMAGE_BYTES + 1).unwrap();
    assert_eq!(store_image_in(&dir, &big, 1), Err(StoreError::TooLarge));
    assert_eq!(image_path_in(&dir), None);
    assert_eq!(StoreError::TooLarge.message(), "That picture is over 25 MB.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_its_own_pictures_are_removed_and_no_tmp_is_left() {
    let dir = temp("own");
    let png = dir.join("in.png");
    std::fs::write(&png, PNG).unwrap();
    let store = dir.join("settings");
    std::fs::create_dir_all(&store).unwrap();
    let others = ["home-imagery.png", "home-image-notes.png", "home-image.png", "settings.json", "home-image-7.gif"];
    for f in others {
        std::fs::write(store.join(f), b"keep").unwrap();
    }
    store_image_in(&store, &png, 5).unwrap();
    let kept = store_image_in(&store, &png, 6).unwrap();
    for f in others {
        assert!(store.join(f).exists(), "{f} was removed");
    }
    let leftovers: Vec<_> = std::fs::read_dir(&store)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp") || n == "home-image-5.png" || n == "home-image-6.png")
        .collect();
    assert_eq!(leftovers, [kept.file_name().unwrap().to_string_lossy().into_owned()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_picture_stored_in_the_same_millisecond_still_gets_a_new_name() {
    let dir = temp("stamp");
    let png = dir.join("in.png");
    std::fs::write(&png, PNG).unwrap();
    let store = dir.join("settings");
    let first = store_image_in(&store, &png, 9).unwrap();
    let second = store_image_in(&store, &png, 9).unwrap();
    assert_ne!(first, second);
    assert_eq!(image_path_in(&store), Some(second));
    let _ = std::fs::remove_dir_all(&dir);
}
