use std::path::{Path, PathBuf};

use serde_json::json;

use super::recent::{forgotten, noted, Recent, MAX};
use super::{new_document, save_dir, saves_in_place, shown_name, window_title, with_doc_ext, write, Files};
use gpui::AppContext as _;

/// The open document, with work in it that is not on disk, without the engine a real one needs. Goes when dropped.
pub(crate) fn unsaved(window: &mut gpui::Window, cx: &mut gpui::App) -> gpui::Entity<Files> {
    let viewport = cx.new(|_| crate::viewport::Viewport::new());
    let files = cx.new(|cx| Files::new(viewport, window, cx));
    files.update(cx, |f, cx| (f.dirty, f.checked) = (true, Some(f.viewport.read(cx).changes())));
    super::set_current(cx, &files);
    files
}

#[test]
fn a_new_document_is_empty_at_the_current_version() {
    let doc = serde_json::Value::Object(new_document());
    let version = fundacad_core::schema::DOCUMENT_VERSION;
    assert_eq!(doc, json!({"version": version, "parameters": {}, "paramDefs": {}, "features": [], "bodyIds": {}}));
}

#[test]
fn names_and_titles() {
    assert_eq!(shown_name(None), "Untitled");
    assert_eq!(shown_name(Some(Path::new("D:/parts/Lid v2.funda"))), "Lid v2");
    assert_eq!(shown_name(Some(Path::new("Lid v2.FUNDA.JSON"))), "Lid v2");
    assert_eq!(window_title("Lid v2", false), "Lid v2, FundaCAD 2");
    assert_eq!(window_title("Untitled", true), "Untitled*, FundaCAD 2");
}

#[test]
fn only_a_document_of_today_saves_in_place() {
    assert!(saves_in_place(Some(Path::new("a/b.funda"))));
    assert!(saves_in_place(Some(Path::new("a/b.FUNDA"))));
    assert!(saves_in_place(Some(Path::new("a/b.fundacad"))));
    assert!(saves_in_place(Some(Path::new("a/b.Fundab"))));
    assert!(!saves_in_place(Some(Path::new("a/b.neocad"))));
    assert!(!saves_in_place(Some(Path::new("a/b.stl"))));
    assert!(saves_in_place(Some(Path::new("part.FUNDA.json"))));
    assert!(!saves_in_place(Some(Path::new("part.json"))));
    assert!(!saves_in_place(None));
    assert_eq!(with_doc_ext(PathBuf::from("a/b.funda"), "funda"), PathBuf::from("a/b.funda"));
    assert_eq!(with_doc_ext(PathBuf::from("a/b.fundacad"), "funda"), PathBuf::from("a/b.fundacad"));
    assert_eq!(with_doc_ext(PathBuf::from("a/b.fundab"), "funda"), PathBuf::from("a/b.fundab"));
    assert_eq!(with_doc_ext(PathBuf::from("a/b"), "funda"), PathBuf::from("a/b.funda"));
    assert_eq!(with_doc_ext(PathBuf::from("a/b.v2"), "funda"), PathBuf::from("a/b.v2.funda"));
    assert_eq!(with_doc_ext(PathBuf::from("a/b"), "fundab"), PathBuf::from("a/b.fundab"));
    assert_eq!(with_doc_ext(PathBuf::from("a/b.funda"), "fundab"), PathBuf::from("a/b.funda"));
}

#[test]
fn a_written_document_reads_back_with_its_values() {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-write", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let blobs = dir.join("blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    let current = fundacad_core::schema::DOCUMENT_VERSION;
    let mut doc = new_document();
    doc.insert("parameters".into(), json!({"width": 37.5, "depth": -12.25}));
    doc.insert("features".into(), json!([{"id": "f7", "type": "box", "params": {"x": 3.5, "y": -8.0}}]));
    doc.insert("version".into(), json!(current + 4));
    doc.insert("geometry".into(), json!({"stale": true}));
    let path = dir.join("part.funda");
    write(&path, &doc, None).unwrap();

    let read: serde_json::Value =
        serde_json::from_str(&fundacad_format::read_document(&path, &blobs).unwrap()).unwrap();
    let mut want = serde_json::Value::Object(doc);
    want["version"] = json!(current);
    want.as_object_mut().unwrap().remove("geometry");
    assert_eq!(read, want);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_a_file_with_a_packed_mesh_needs_the_newer_version() {
    use fundacad_core::schema::{DOCUMENT_VERSION, PACKED_MESH_MAGIC, PACKED_MESH_VERSION};
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-packed", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let stamped = |data: &[u8], ext: &str| {
        let digest = fundacad_format::container::hash_bytes(data);
        std::fs::write(dir.join(format!("{digest}.bbrep")), data).unwrap();
        let mut doc = new_document();
        doc.insert("features".into(), json!([{"id": "f3", "type": "import", "geom": digest}]));
        let path = dir.join(format!("part.{ext}"));
        write(&path, &doc, Some(&dir)).unwrap();
        let text = fundacad_format::read_document(&path, &dir).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["version"].clone()
    };
    for ext in ["funda", "funda.json", "fundab"] {
        assert_eq!(stamped(b"\nOpen CASCADE Topology V3 (c)\n", ext), json!(DOCUMENT_VERSION));
        assert_eq!(stamped(&[PACKED_MESH_MAGIC, b"rest"].concat(), ext), json!(PACKED_MESH_VERSION));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_fundacad_is_written_and_read_as_a_readable_funda() {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-long-ext", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let doc = new_document();
    let path = dir.join("part.fundacad");
    write(&path, &doc, None).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with('{'), "{text}");
    let read: serde_json::Value = serde_json::from_str(&fundacad_format::read_document(&path, &dir).unwrap()).unwrap();
    assert_eq!(read, serde_json::Value::Object(doc));
    std::fs::remove_dir_all(&dir).unwrap();
}

fn r(path: &str, at: u64) -> Recent {
    Recent { path: PathBuf::from(path), opened_at: at }
}

#[test]
fn recent_files_put_the_latest_first_once() {
    assert_eq!(noted(vec![], Path::new("D:/a.funda"), 7), vec![r("D:/a.funda", 7)]);
    let list = vec![r("D:/b.funda", 5), r("D:/a.funda", 3)];
    assert_eq!(noted(list.clone(), Path::new("D:/a.funda"), 9), vec![r("D:/a.funda", 9), r("D:/b.funda", 5)]);
    assert_eq!(
        noted(list.clone(), Path::new("D:/c.funda"), 9),
        vec![r("D:/c.funda", 9), r("D:/b.funda", 5), r("D:/a.funda", 3)]
    );
    assert_eq!(forgotten(list.clone(), Path::new("D:/b.funda")), vec![r("D:/a.funda", 3)]);
    assert_eq!(forgotten(list.clone(), Path::new("D:/z.funda")), list);
}

#[test]
fn recent_files_stop_at_fifty() {
    let full: Vec<Recent> = (0..MAX as u64).map(|i| r(&format!("D:/p{i}.funda"), i)).collect();
    let list = noted(full, Path::new("D:/new.funda"), 99);
    assert_eq!(list.len(), MAX);
    assert_eq!(list[0], r("D:/new.funda", 99));
    assert_eq!(list[MAX - 1], r("D:/p48.funda", 48));
}

#[test]
fn recent_files_store_as_fundacad_1_did() {
    let text = serde_json::to_value(vec![r("D:/a.funda", 3)]).unwrap();
    assert_eq!(text, json!([{"path": "D:/a.funda", "openedAt": 3}]));
}

#[test]
fn a_bad_recent_entry_is_skipped_and_the_rest_kept() {
    use super::recent::readable;
    assert_eq!(readable(vec![]), vec![]);
    assert_eq!(
        readable(vec![json!({"path": "D:/parts/lid.funda", "openedAt": 17})]),
        vec![r("D:/parts/lid.funda", 17)]
    );
    let mixed = vec![
        json!({"path": "D:/parts/lid.funda", "openedAt": 17}),
        json!({"path": 4}),
        json!("E:/loose.funda"),
        json!({"path": "E:/box.fundab", "openedAt": 3}),
    ];
    assert_eq!(readable(mixed), vec![r("D:/parts/lid.funda", 17), r("E:/box.fundab", 3)]);
}

#[test]
fn dirty_is_a_change_from_what_was_read_or_written() {
    use super::is_dirty;
    let saved = new_document();
    let mut edited = new_document();
    edited.insert("parameters".into(), json!({"width": 42.5}));
    assert!(!is_dirty(Some(&saved), Some(&new_document())));
    assert!(is_dirty(Some(&edited), Some(&saved)));
    assert!(is_dirty(Some(&saved), None), "a document nothing was read from is unsaved");
    assert!(!is_dirty(None, Some(&saved)), "an STL is never dirty");
    assert!(!is_dirty(None, None));
}

mod guard {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{SharedString, TestAppContext, VisualTestContext};

    use super::super::{ask_close, ask_discard, Close};
    use crate::overlay::{self, asking, press, test_window};

    fn discard(cx: &mut VisualTestContext, dirty: bool) -> Rc<RefCell<Option<bool>>> {
        let got = Rc::new(RefCell::new(None));
        let g = got.clone();
        cx.update(|window, cx| {
            window.spawn(cx, async move |cx| {
                *g.borrow_mut() = Some(ask_discard(dirty, "Discard it?".into(), None, cx).await)
            })
        })
        .detach();
        cx.run_until_parked();
        got
    }

    fn close(cx: &mut VisualTestContext) -> Rc<RefCell<Option<Close>>> {
        let got = Rc::new(RefCell::new(None));
        let g = got.clone();
        cx.update(|window, cx| {
            window.spawn(cx, async move |cx| *g.borrow_mut() = Some(ask_close("Save changes to Lid?".into(), cx).await))
        })
        .detach();
        cx.run_until_parked();
        got
    }

    fn answer(cx: &mut VisualTestContext, keys: &[&str]) {
        for key in keys {
            cx.update(|window, cx| press(window, cx, key));
        }
        cx.run_until_parked();
    }

    fn shown(cx: &mut VisualTestContext) -> Option<(SharedString, Vec<SharedString>)> {
        cx.update(|_, cx| asking(cx))
    }

    #[test]
    fn a_picker_without_filters_asks_for_the_encoding_first() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        for (binary, keys, expected) in [
            (true, vec!["enter"], Some(true)),
            (true, vec!["tab", "enter"], Some(false)),
            (false, vec!["enter"], Some(false)),
            (false, vec!["escape"], None),
        ] {
            let got = Rc::new(RefCell::new(None));
            let g = got.clone();
            cx.update(|window, cx| {
                window.spawn(cx, async move |cx| *g.borrow_mut() = Some(super::super::ask_format(binary, cx).await))
            })
            .detach();
            cx.run_until_parked();
            answer(cx, &keys);
            assert_eq!(*got.borrow(), Some(expected));
        }
    }

    #[test]
    fn a_clean_document_goes_on_without_a_question() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let got = discard(cx, false);
        assert_eq!((*got.borrow(), shown(cx)), (Some(true), None));
    }

    #[test]
    fn a_dirty_document_goes_on_only_on_discard() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let question = Some(("Discard it?".into(), vec!["Discard".into(), "Cancel".into()]));
        for (keys, want) in [(&["left", "enter"][..], true), (&["enter"][..], false), (&["escape"][..], false)] {
            let got = discard(cx, true);
            assert_eq!((*got.borrow(), shown(cx)), (None, question.clone()), "{keys:?} asked first");
            answer(cx, keys);
            assert_eq!((*got.borrow(), shown(cx)), (Some(want), None), "{keys:?}");
        }
    }

    #[test]
    fn closing_asks_save_dont_save_or_cancel() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let labels: Vec<SharedString> = vec!["Save".into(), "Don't save".into(), "Cancel".into()];
        let cases = [
            (&["enter"][..], Close::Save),
            (&["right", "enter"][..], Close::Discard),
            (&["right", "right", "space"][..], Close::Stay),
            (&["escape"][..], Close::Stay),
        ];
        for (keys, want) in cases {
            let got = close(cx);
            assert_eq!(shown(cx), Some(("Save changes to Lid?".into(), labels.clone())), "{keys:?}");
            answer(cx, keys);
            assert_eq!((*got.borrow(), shown(cx)), (Some(want), None), "{keys:?}");
        }
    }

    #[test]
    fn without_an_overlay_nothing_is_lost() {
        let mut app = TestAppContext::single();
        let cx = app.add_empty_window();
        let got = discard(cx, true);
        assert_eq!(*got.borrow(), Some(false));
        let got = close(cx);
        assert_eq!(*got.borrow(), Some(Close::Stay));
        assert_eq!(cx.update(|_, cx| overlay::toasts(cx)), Vec::<SharedString>::new());
    }
}

#[test]
fn save_as_opens_in_the_documents_folder_then_the_home_folder_it_came_from() {
    let home = Some(Path::new("D:/projects/lids"));
    let own = Some(Path::new("D:/parts/Lid.funda"));
    assert_eq!(save_dir(own, home), Some(PathBuf::from("D:/parts")));
    assert_eq!(save_dir(None, home), Some(PathBuf::from("D:/projects/lids")));
    assert_eq!(save_dir(Some(Path::new("Lid.funda")), home), Some(PathBuf::from("D:/projects/lids")));
    assert_eq!(save_dir(None, None), None);
}

#[test]
fn a_copy_opened_at_a_version_is_clean_and_saves_beside_the_original() {
    use gpui::{AppContext as _, TestAppContext};

    use super::Files;
    use crate::viewport::Viewport;

    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let files = cx.update(|window, cx| {
        let viewport = cx.new(|_| Viewport::new());
        cx.new(|cx| Files::new(viewport, window, cx))
    });
    let shown = new_document();
    cx.update(|window, cx| {
        files.update(cx, |f, cx| {
            f.path = Some(PathBuf::from("D:/parts/Lid.funda"));
            f.become_copy(Some("Lid (Wider)".into()), Some(shown.clone()), window, cx);
        })
    });
    cx.update(|_, cx| {
        let f = files.read(cx);
        assert_eq!(f.path(), None);
        assert_eq!(f.name().as_ref(), "Lid (Wider)");
        assert_eq!(f.saved.as_ref(), Some(&shown), "FundaCAD 1's copy starts clean, as a template does");
        assert_eq!(f.save_folder.as_deref(), Some(Path::new("D:/parts")));
        assert!(!f.dirty());
    });
}

#[test]
fn a_dialog_that_does_not_say_which_format_was_picked_offers_them_as_one() {
    crate::i18n::speak("en");
    let (ext, filters) = super::save_filters(true, false);
    assert_eq!(
        (ext, filters.iter().map(|f| f.1.clone()).collect::<Vec<_>>()),
        ("funda", vec![vec!["funda"], vec!["funda.json"]])
    );
    assert_eq!(
        super::save_filters(false, true),
        ("funda.json", vec![("FundaCAD Document (.funda.json, .funda)".to_string(), vec!["funda.json", "funda"])])
    );
}

#[test]
fn open_offers_cad_files_and_routes_a_step_to_an_import() {
    use fundacad_client::transfer::files::{route_dropped_name, DropAction};
    let offered = super::openable();
    for ext in [
        "funda",
        "funda.json",
        "fundab",
        "neocad",
        "sindri",
        "step",
        "stp",
        "iges",
        "stl",
        "3mf",
        crate::plugins::package::EXT,
    ] {
        assert!(offered.contains(&ext), "{ext}");
    }
    assert_eq!(route_dropped_name("D:/parts/Bracket.STEP"), DropAction::Import);
    assert_eq!(route_dropped_name("D:/parts/Bracket.funda"), DropAction::Open);
}

#[test]
fn saved_versions_carry_imports_missing_from_the_current_model() {
    let dir = std::env::temp_dir().join(format!("fundacad-{}-version-blobs", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let data = b"imported body from another branch";
    let digest = fundacad_format::container::hash_bytes(data);
    let blob = format!("{digest}.bbrep");
    std::fs::write(dir.join(&blob), data).unwrap();
    let mut doc = new_document();
    let import = json!({"id":"part","type":"import","geom":digest});
    doc.insert(
        "versions".into(),
        json!({
            "versions":[{"id":"v1","tree":{"features":["part-object"]}}],
            "objects":{"part-object":import.to_string(), "unrelated":"invalid"}
        }),
    );
    for ext in ["funda", "funda.json", "fundab"] {
        let path = dir.join(format!("transfer.{ext}"));
        let dest = dir.join(ext);
        std::fs::create_dir_all(&dest).unwrap();
        assert!(!dest.join(&blob).exists());
        write(&path, &doc, Some(&dir)).unwrap();
        let text = fundacad_format::read_document(&path, &dest).unwrap();
        let read: serde_json::Value = serde_json::from_str(&text).unwrap();
        let version = crate::home::versions::snapshot_of(&read["versions"], "v1").unwrap();
        assert_eq!(version["features"][0], import);
        assert_eq!(std::fs::read(dest.join(&blob)).unwrap(), data);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn saved_versions_carry_the_pictures_they_show() {
    let dir = std::env::temp_dir().join(format!("fundacad-{}-version-pictures", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let [photo, sky, oak] = [&b"a photo"[..], b"a sky", b"some oak"].map(|data| {
        let hash = fundacad_format::container::hash_bytes(data);
        std::fs::write(dir.join(format!("{hash}.bbrep")), data).unwrap();
        hash
    });
    let graph = json!({"nodes": [{"id": "n1", "type": "picture", "params": {"image": oak}}]});
    let rest = json!({
        "referenceImages": [{"id": "r1", "name": "front", "image": photo}],
        "environment": {"hdr": {"image": sky}},
        "materials": [{"id": "m1", "name": "Oak", "surfaceGraph": graph}],
    });
    let mut doc = new_document();
    doc.insert("versions".into(), json!({"versions": [], "objects": {"rest": rest.to_string()}}));
    for ext in ["funda", "fundab"] {
        let (path, dest) = (dir.join(format!("part.{ext}")), dir.join(ext));
        std::fs::create_dir_all(&dest).unwrap();
        write(&path, &doc, Some(&dir)).unwrap();
        fundacad_format::read_document(&path, &dest).unwrap();
        for hash in [&photo, &sky, &oak] {
            assert!(dest.join(format!("{hash}.bbrep")).is_file(), "{ext}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
