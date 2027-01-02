use std::path::{Path, PathBuf};
use std::sync::Barrier;

use super::save_lock::{acquire, beside};
use super::{new_document, Attempt, Seen, Write};
use serde_json::json;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-writer-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn writer(path: &Path, width: u32) -> Write {
    let mut doc = new_document();
    doc.insert("parameters".into(), json!({"width": width}));
    Write {
        path: path.to_owned(),
        seen: Seen::at(path),
        binary: fundacad_format::container::binary_for_save(path),
        original_stamp: None,
        doc,
        picture: None,
        from: Some(path.to_owned()),
        blob_dir: None,
        carried: Vec::new(),
        opened: (1, None),
    }
}

#[test]
fn two_writers_that_saw_the_same_document_cannot_both_replace_it() {
    let dir = scratch("race");
    let path = dir.join("part.funda");
    super::write(&path, &new_document(), None).unwrap();
    let start = Barrier::new(2);
    let save = |mut write: Write| {
        start.wait();
        match write.run() {
            Attempt::Written(Ok(_)) => Some(write.doc),
            Attempt::Written(Err(e)) => panic!("{e:?}"),
            Attempt::Changed(seen) => {
                assert_eq!(seen, Seen::at(&path));
                None
            }
        }
    };
    let (a, b) = std::thread::scope(|scope| {
        let first = scope.spawn(|| save(writer(&path, 37)));
        let second = scope.spawn(|| save(writer(&path, 59)));
        (first.join().unwrap(), second.join().unwrap())
    });
    let winner = a.xor(b).expect("exactly one save went through");
    let saved = fundacad_format::read_document(&path, &dir.join("blobs")).unwrap();
    let saved: fundacad_client::Doc = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved, winner);
    assert!(!beside(&path).exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_stale_lock_is_reused_and_an_unavailable_lock_does_not_prevent_saving() {
    let dir = scratch("stale");
    let path = dir.join("part.fundab");
    let lock = beside(&path);
    std::fs::write(&lock, "").unwrap();
    let held = acquire(&path).unwrap().expect("only a live writer holds the lock");
    assert!(acquire(&dir.join("other.fundab")).unwrap().is_some());
    assert!(matches!(writer(&path, 12).run(), Attempt::Changed(Seen::Missing)), "a live lock never falls back");
    assert!(!path.exists());
    drop(held);
    assert!(!lock.exists());
    std::fs::write(&lock, "").unwrap();
    assert!(matches!(writer(&path, 37).run(), Attempt::Written(Ok(_))));
    assert!(!lock.exists());
    std::fs::write(&lock, "notes").unwrap();
    assert!(matches!(writer(&path, 45).run(), Attempt::Written(Ok(_))));
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), "notes");
    std::fs::remove_file(&lock).unwrap();
    std::fs::create_dir(&lock).unwrap();
    assert!(matches!(writer(&path, 59).run(), Attempt::Written(Ok(_))));
    assert!(lock.is_dir());
    let saved = fundacad_format::read_document(&path, &dir.join("blobs")).unwrap();
    let saved: fundacad_client::Doc = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["parameters"], json!({"width": 59}));
    std::fs::remove_dir_all(dir).unwrap();
}
