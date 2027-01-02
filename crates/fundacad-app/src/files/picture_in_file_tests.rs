use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{json, Value};

use super::{new_document, write};
use crate::shell::test_app::{open, wait};

fn picture(path: &Path) -> Option<Vec<u8>> {
    fundacad_format::preview::read(&mut std::fs::File::open(path).unwrap())
}

fn block(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-picture", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let mut doc = new_document();
    let size = json!({"id": "f1", "type": "box", "length": 30.5, "width": 20, "height": 12, "name": "Block"});
    doc.insert("features".into(), json!([size]));
    write(&path, &doc, None).unwrap();
    path
}

#[gpui::test]
fn a_save_puts_the_picture_in_the_file_and_goes_on_without_one(app: &mut TestAppContext) {
    let path = block("block.funda");
    let Some((files, v, cx)) = open(app, Some(path.clone())) else { return };
    wait("the box", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
    if cx.update(|_, cx| v.update(cx, |v, _| v.thumbnail())).is_none() {
        eprintln!("skipped: no GPU");
        return;
    }
    let save = |to: &Path, cx: &mut gpui::VisualTestContext| {
        let started =
            cx.update(|_, cx| files.update(cx, |f, cx| f.start_write(to.to_path_buf(), Some(super::Seen::at(to)), cx)));
        let (mut write, ends) = started.unwrap();
        let wrote = write.run();
        assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.end_write(write, wrote, window, cx))).unwrap());
        drop(ends);
        cx.update(|_, cx| assert!(!files.read(cx).dirty()));
    };
    for name in ["saved.funda", "saved.funda.json", "saved.fundab"] {
        let to = path.with_file_name(name);
        save(&to, cx);
        let jpeg = picture(&to).unwrap_or_else(|| panic!("a picture in {name}"));
        let img = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!((img.width(), img.height()), (480, 300));
        assert_ne!(img.get_pixel(240, 150), img.get_pixel(2, 2), "the box stands in the middle");
        let opened = fundacad_format::read_document(&to, &path.with_file_name("blobs")).unwrap();
        let opened: Value = serde_json::from_str(&opened).unwrap();
        cx.update(|_, cx| assert_eq!(opened.as_object().unwrap(), v.read(cx).doc_for_save().unwrap().as_ref()));

        cx.update(|_, cx| v.update(cx, |v, _| v.set_building(true)));
        save(&to, cx);
        assert_eq!(picture(&to), None, "{name} while the model is still being built");
        cx.update(|_, cx| v.update(cx, |v, _| v.set_building(false)));
    }
}

#[gpui::test]
fn converting_an_unchanged_document_keeps_its_picture_and_versions_without_a_renderer(app: &mut TestAppContext) {
    let path = block("convert.funda");
    let mut doc = new_document();
    let versions = json!({"objects": {}, "versions": [{"id":"v1", "message":"first"}]});
    doc.insert("versions".into(), versions.clone());
    let jpeg = [255, 216, 255, 224, 17];
    super::write_pictured(&path, false, &doc, None, &[], Some(&jpeg)).unwrap();
    let Some((files, _, cx)) = open(app, Some(path.clone())) else { return };
    for name in ["converted.funda", "converted.funda.json", "converted.fundab"] {
        let to = path.with_file_name(name);
        let (mut write, ends) = cx
            .update(|_, cx| files.update(cx, |f, cx| f.start_write(to.clone(), Some(super::Seen::at(&to)), cx)))
            .unwrap();
        write.picture = None;
        let wrote = write.run();
        assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.end_write(write, wrote, window, cx))).unwrap());
        drop(ends);
        assert_eq!(picture(&to).as_deref(), Some(jpeg.as_slice()));
        let text = fundacad_format::read_document(&to, to.parent().unwrap()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["versions"], versions);
    }
}

#[gpui::test]
fn a_picture_the_gpu_has_not_drawn_in_time_is_given_up(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, Some(block("late.funda"))) else { return };
    wait("the box", cx, |cx| v.read(cx).shows_model());
    let began = std::time::Instant::now();
    let Some(late) = cx.update(|_, cx| v.update(cx, |v, _| v.thumbnail())) else { return };
    let drawn = began.elapsed();
    let _ = late.read_within(Duration::ZERO);
    assert!(began.elapsed() < drawn + Duration::from_millis(250), "a zero wait held on for {:?}", began.elapsed());
}
