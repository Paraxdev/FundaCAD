use std::path::PathBuf;

use gpui::TestAppContext;
use serde_json::json;

use super::{new_document, write};
use crate::overlay;
use crate::shell::test_app::{open, wait};

fn saved(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-again", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let mut doc = new_document();
    doc.insert("parameters".into(), json!({"width": 37.5}));
    write(&path, &doc, None).unwrap();
    path
}

#[test]
fn different_files_with_case_variant_names_stay_distinct() {
    let path = saved("Bracket.funda");
    let other = path.with_file_name("BRACKET.funda");
    if !other.exists() {
        std::fs::write(&other, b"another document").unwrap();
        assert!(!super::same_document(&path, &other));
    } else {
        assert_eq!(super::same_document(&path, &other), cfg!(windows));
    }
}

#[gpui::test]
fn opening_the_open_document_again_keeps_the_work_and_closes_home(app: &mut TestAppContext) {
    let path = saved("Lid.funda");
    let Some((files, v, cx)) = open(app, Some(path.clone())) else { return };
    wait("the document", cx, |cx| files.read(cx).path().is_some());
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.edit(
                |d| {
                    d.insert("parameters".into(), json!({"width": -12.25}));
                    Ok(())
                },
                cx,
            )
        })
        .unwrap();
    });
    cx.run_until_parked();
    let other_spelling = PathBuf::from(path.to_string_lossy().replace('\\', "/"));
    let mut spellings = vec![(path.clone(), false), (other_spelling, false)];
    let alias = path.with_file_name("LID.funda");
    if cfg!(windows) && alias.exists() {
        spellings.push((alias, false));
    }
    spellings.push((path.clone(), true));
    for (at, gone) in spellings {
        if gone {
            std::fs::remove_file(&path).unwrap();
        }
        cx.update(|window, cx| {
            crate::home::set(cx, true);
            super::open_recent_path(at.clone(), window, cx);
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(overlay::asking(cx), None, "{at:?} gone {gone}");
            assert_eq!(overlay::toasts(cx), Vec::<gpui::SharedString>::new(), "{at:?} gone {gone}");
            assert!(!crate::home::is_shown(cx), "{at:?} gone {gone}");
            assert!(files.read(cx).dirty());
            assert_eq!(v.read(cx).doc().unwrap()["parameters"], json!({"width": -12.25}));
        });
    }
    let other = saved("Base.funda");
    cx.update(|window, cx| super::open_recent_path(other, window, cx));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_some(), "another file still asks");
}
