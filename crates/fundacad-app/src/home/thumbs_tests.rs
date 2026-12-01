use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::thumbs::{encode, get, has, key, prune, put, stale_picture, stamp, tmp_path, Shown, Stamp, KEEP, MAX_BYTES};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-home-thumbs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn checker(w: u32, h: u32) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| if (i % w / 8 + i / w / 8) % 2 == 0 { [200, 40, 30, 255] } else { [20, 90, 220, 255] })
        .collect()
}

fn set_mtime(path: &Path, at: SystemTime) {
    std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
}

#[test]
fn the_key_is_the_paths_hash_and_differs_by_path() {
    let a = key(Path::new("C:/work/bracket.funda"));
    assert_eq!(a, key(Path::new("C:/work/bracket.funda")));
    assert_ne!(a, key(Path::new("C:/work/bracket2.funda")));
    assert_eq!(a.len(), 32);
    assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn a_jpeg_round_trips_at_its_size_and_close_to_its_colours() {
    let (w, h) = (480, 300);
    let rgba = checker(w, h);
    let jpeg = encode(&rgba, w, h).unwrap();
    assert!(jpeg.starts_with(&[0xFF, 0xD8]));
    assert!(jpeg.len() < MAX_BYTES);
    let back = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).unwrap().to_rgba8();
    assert_eq!(back.dimensions(), (w, h));
    let centre = back.get_pixel(4, 4).0;
    assert!(centre[0] > 150 && centre[2] < 90, "{centre:?}");
}

#[test]
fn a_picture_of_the_wrong_size_is_refused() {
    assert!(encode(&[0; 8], 3, 1).is_err());
}

#[test]
fn a_stored_picture_is_served_until_the_document_changes() {
    let dir = temp("served");
    let doc = dir.join("part.funda");
    std::fs::write(&doc, "{}").unwrap();
    set_mtime(&doc, SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000));
    let thumbs = dir.join("thumbs");
    assert!(get(&thumbs, &doc).is_none());

    let jpeg = encode(&checker(16, 10), 16, 10).unwrap();
    put(&thumbs, &doc, &jpeg, stamp(&doc).unwrap()).unwrap();
    assert!(has(&thumbs, &doc));
    assert_eq!(get(&thumbs, &doc).as_deref(), Some(jpeg.as_slice()));

    set_mtime(&doc, SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000));
    assert!(get(&thumbs, &doc).is_none(), "an edit time change shows the placeholder");
    put(&thumbs, &doc, &jpeg, stamp(&doc).unwrap()).unwrap();
    std::fs::write(&doc, "{ }").unwrap();
    set_mtime(&doc, SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000));
    assert!(get(&thumbs, &doc).is_none(), "a size change shows the placeholder");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_document_not_on_disk_stores_no_picture() {
    let dir = temp("gone");
    let doc = dir.join("gone.funda");
    assert!(stamp(&doc).is_none());
    let was = Stamp { mtime_ms: Some(1), size: Some(2) };
    assert!(put(&dir.join("thumbs"), &doc, &[0xFF, 0xD8], was).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_oversized_picture_is_refused() {
    let dir = temp("big");
    let doc = dir.join("big.funda");
    std::fs::write(&doc, "{}").unwrap();
    assert!(put(&dir.join("thumbs"), &doc, &vec![0; MAX_BYTES + 1], stamp(&doc).unwrap()).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prune_keeps_the_newest_pictures() {
    let dir = temp("prune");
    for i in 0..4u64 {
        let side = dir.join(format!("{i}.json"));
        std::fs::write(&side, "{}").unwrap();
        std::fs::write(dir.join(format!("{i}.img")), "x").unwrap();
        set_mtime(&side, SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + i));
    }
    prune(&dir, 2);
    let mut left: Vec<String> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["2.img", "2.json", "3.img", "3.json"]);
    assert!(KEEP >= 100);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn writes_never_share_a_temporary_file() {
    let dir = Path::new("thumbs");
    let a = tmp_path(&dir.join("k.img"));
    let b = tmp_path(&dir.join("k.img"));
    assert_ne!(a, b);
    assert!(a.to_string_lossy().ends_with(".tmp"));
}

#[test]
fn a_card_reads_its_picture_again_only_after_an_edit() {
    assert!(stale_picture(None, Some(5)), "never read");
    assert!(!stale_picture(Some(Some(5)), Some(5)));
    assert!(stale_picture(Some(Some(5)), Some(6)), "edited since");
    assert!(!stale_picture(Some(None), None));
}

#[cfg(windows)]
#[test]
fn a_picture_stored_under_forward_slashes_is_found_under_the_recent_files_backslashes() {
    let dir = temp("slashes");
    let doc = dir.join("bracket.funda");
    std::fs::write(&doc, b"doc").unwrap();
    let forward = PathBuf::from(doc.to_string_lossy().replace('\\', "/"));
    let jpeg = encode(&checker(16, 16), 16, 16).unwrap();
    put(&dir.join("thumbs"), &forward, &jpeg, stamp(&doc).unwrap()).unwrap();
    assert_eq!(key(&forward), key(&doc));
    assert!(has(&dir.join("thumbs"), &doc));
    assert_eq!(get(&dir.join("thumbs"), &doc), Some(jpeg));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_late_picture_of_an_earlier_save_is_not_stored_under_a_later_one() {
    let dir = temp("late");
    let doc = dir.join("part.funda");
    std::fs::write(&doc, "{}").unwrap();
    set_mtime(&doc, SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000));
    let first = stamp(&doc).unwrap();
    std::fs::write(&doc, "{ }").unwrap();
    set_mtime(&doc, SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000));
    let thumbs = dir.join("thumbs");
    let jpeg = encode(&checker(16, 10), 16, 10).unwrap();
    assert!(put(&thumbs, &doc, &jpeg, first).is_err());
    assert!(!has(&thumbs, &doc));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_read_started_before_a_picture_was_stored_does_not_land() {
    let doc = std::env::temp_dir().join("bracket.funda");
    let mut shown = Shown::<u8>::default();
    let (pics, wanted, generation) = shown.want([(doc.as_path(), Some(5), false)]);
    assert_eq!((pics, wanted.len()), (vec![None], 1));
    assert!(shown.want([(doc.as_path(), Some(5), false)]).1.is_empty(), "one read at a time");

    shown.stored(&doc);
    shown.landed(generation, vec![(doc.clone(), Some(5), None)]);
    let (pics, wanted, generation) = shown.want([(doc.as_path(), Some(5), false)]);
    assert_eq!((pics, wanted.len()), (vec![None], 1), "the empty read is dropped and the card reads again");

    shown.landed(generation, vec![(doc.clone(), Some(5), Some(7))]);
    let (pics, wanted, _) = shown.want([(doc.as_path(), Some(5), false)]);
    assert_eq!((pics, wanted.len()), (vec![Some(7)], 0));
}

#[test]
fn a_stored_picture_refreshes_the_card_under_any_spelling() {
    let doc = std::env::temp_dir().join("lid.funda");
    let other = PathBuf::from(doc.to_string_lossy().replace('\\', "/"));
    let mut shown = Shown::<u8>::default();
    let (_, _, generation) = shown.want([(doc.as_path(), Some(5), false)]);
    shown.landed(generation, vec![(doc.clone(), Some(5), Some(1))]);
    shown.stored(&other);
    let (pics, wanted, _) = shown.want([(doc.as_path(), Some(5), false)]);
    assert_eq!((pics, wanted.len()), (vec![None], 1));
}

#[test]
fn a_missing_document_reads_no_picture() {
    let doc = std::env::temp_dir().join("gone.funda");
    let mut shown = Shown::<u8>::default();
    assert!(shown.want([(doc.as_path(), None, true)]).1.is_empty());
}
