//! Over stdio: doc_save writes only .funda or .fundab or .funda.json files, and export only files of the chosen format.

mod common;

use std::path::{Path, PathBuf};

use common::{env, Mcp};
use serde_json::json;

fn server(own: &Path, cwd: &Path) -> Mcp {
    let tmp = own.join("tmp");
    let blobs = own.join("blobs");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::create_dir_all(&blobs).unwrap();
    let (t, b) = (tmp.to_string_lossy().into_owned(), blobs.to_string_lossy().into_owned());
    let pairs = [("TMP", t.as_str()), ("TEMP", t.as_str()), ("TMPDIR", t.as_str()), ("FUNDACAD_BLOB_DIR", b.as_str())];
    Mcp::start_with_args(&env(&pairs), cwd, &[])
}

fn dirs() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let own = tempfile::Builder::new().prefix("writes-own-").tempdir().unwrap();
    let work = tempfile::Builder::new().prefix("writes-work-").tempdir().unwrap();
    let folder = work.path().join("parts");
    std::fs::create_dir_all(&folder).unwrap();
    (own, work, folder)
}

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, link).is_ok();
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(target, link).is_ok();
}

#[test]
fn doc_save_writes_only_funda_files() {
    let (own, _work, folder) = dirs();
    let mut mcp = server(own.path(), &folder);
    for name in ["a.txt", "a.cmd", "a", "a.funda.bat", "a.cmd.", "a.cmd ", "a.json"] {
        let r = mcp.call("doc_save", json!({"path": slash(&folder.join(name))}));
        assert!(r.is_error, "{name:?}: {}", r.text);
        assert!(r.text.contains("only .funda or .fundab or .funda.json files"), "{name:?}: {}", r.text);
    }
    assert!(names_in(&folder).is_empty(), "{:?}", names_in(&folder));
    let r = mcp.call("doc_save", json!({"path": "rel.txt"}));
    assert!(r.is_error && r.text.contains("only .funda or .fundab or .funda.json files"), "{}", r.text);
    let upper = folder.join("b.FUNDA");
    let r = mcp.call("doc_save", json!({"path": slash(&upper)}));
    assert!(!r.is_error, "{}", r.text);
    assert!(upper.exists());
    let r = mcp.call("doc_save", json!({}));
    assert!(!r.is_error, "saving again to the path it was saved to: {}", r.text);
    let binary = folder.join("c.fundab");
    let r = mcp.call("doc_save", json!({"path": slash(&binary)}));
    assert!(!r.is_error, "{}", r.text);
    assert!(fundacad_format::fnda::looks_like_fnda(&binary));
    assert!(fundacad_format::fnda::looks_like_fnda(&upper));
    let text = folder.join("c.FUNDA.JSON");
    let r = mcp.call("doc_save", json!({"path": slash(&text)}));
    assert!(!r.is_error, "{}", r.text);
    assert!(std::fs::read_to_string(text).unwrap().starts_with('{'));
}

#[test]
fn doc_save_refuses_a_funda_name_that_leads_to_another_kind_of_file() {
    let (own, _work, folder) = dirs();
    let notes = folder.join("notes.txt");
    std::fs::write(&notes, "keep me").unwrap();
    let link = folder.join("x.funda");
    if !link_file(&notes, &link) {
        eprintln!("this account cannot make links, skipped");
        return;
    }
    let mut mcp = server(own.path(), &folder);
    let r = mcp.call("doc_save", json!({"path": slash(&link)}));
    assert!(r.is_error && r.text.contains("only .funda or .fundab or .funda.json files"), "{}", r.text);
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "keep me");
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
}

#[test]
fn export_writes_only_files_of_the_chosen_format() {
    let (own, _work, folder) = dirs();
    let mut mcp = server(own.path(), &folder);
    let r = mcp.call("feature_add", json!({"feature": {"type": "box", "length": 10, "width": 10, "height": 10}}));
    assert!(!r.is_error, "{}", r.text);
    let refused = [
        ("a.txt", "stl"),
        ("a.step", "stl"),
        ("a", "stl"),
        ("a.stl.cmd", "stl"),
        ("a.stl.", "stl"),
        ("a.stl", "step"),
        ("a.funda", "3mf"),
        ("a.svg", "dxf"),
    ];
    for (name, format) in refused {
        let r = mcp.call("export", json!({"path": slash(&folder.join(name)), "format": format}));
        assert!(r.is_error, "{name:?} as {format}: {}", r.text);
        assert!(r.text.contains("writes only ."), "{name:?} as {format}: {}", r.text);
    }
    assert!(names_in(&folder).is_empty(), "{:?}", names_in(&folder));
    let r = mcp.call("export", json!({"path": "rel.txt", "format": "stl"}));
    assert!(r.is_error && r.text.contains("writes only .stl files"), "{}", r.text);

    let upper = folder.join("b.STL");
    let r = mcp.call("export", json!({"path": slash(&upper), "format": "stl"}));
    assert!(!r.is_error, "{}", r.text);
    assert!(upper.is_file());
    let stp = folder.join("b.stp");
    let r = mcp.call("export", json!({"path": slash(&stp), "format": "step"}));
    assert!(!r.is_error, "{}", r.text);
    assert!(stp.is_file());
    let kit = folder.join("kit.txt");
    let r = mcp.call("export", json!({"path": slash(&kit), "format": "stl", "separate": true}));
    assert!(!r.is_error, "a separate export names a folder: {}", r.text);
    assert_eq!(names_in(&kit), ["Box.stl"]);
}

#[test]
fn export_refuses_a_name_of_its_format_that_leads_to_another_kind_of_file() {
    let (own, _work, folder) = dirs();
    let notes = folder.join("notes.txt");
    std::fs::write(&notes, "keep me").unwrap();
    let link = folder.join("x.stl");
    if !link_file(&notes, &link) {
        eprintln!("this account cannot make links, skipped");
        return;
    }
    let mut mcp = server(own.path(), &folder);
    let r = mcp.call("feature_add", json!({"feature": {"type": "box", "length": 10, "width": 10, "height": 10}}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("export", json!({"path": slash(&link), "format": "stl"}));
    assert!(r.is_error && r.text.contains("only .stl files"), "{}", r.text);
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "keep me");
}

#[test]
fn doc_save_replaces_a_file_of_another_kind_only_with_overwrite() {
    let (own, _work, folder) = dirs();
    let mut mcp = server(own.path(), &folder);
    let plain = folder.join("x.funda");
    std::fs::write(&plain, "keep me").unwrap();
    let r = mcp.call("doc_save", json!({"path": slash(&plain)}));
    assert!(r.is_error && r.text.contains("overwrite: true"), "{}", r.text);
    assert_eq!(std::fs::read_to_string(&plain).unwrap(), "keep me");
    let r = mcp.call("doc_save", json!({"path": slash(&plain), "overwrite": true}));
    assert!(!r.is_error, "{}", r.text);
    assert!(fundacad_format::fnda::looks_like_fnda(&plain));
    let r = mcp.call("doc_save", json!({"path": slash(&plain)}));
    assert!(!r.is_error, "a .funda file is replaced without asking: {}", r.text);
    let empty = folder.join("empty.funda");
    std::fs::write(&empty, "").unwrap();
    let r = mcp.call("doc_save", json!({"path": slash(&empty)}));
    assert!(!r.is_error, "an empty file is replaced without asking: {}", r.text);
}

#[test]
fn doc_save_keeps_what_someone_else_saved_into_the_opened_file() {
    let (own, _work, folder) = dirs();
    let file = folder.join("shared.funda");
    let mut mcp = server(own.path(), &folder);
    let r = mcp.call("doc_save", json!({"path": slash(&file)}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("doc_open", json!({"path": slash(&file)}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("feature_add", json!({"feature": {"type": "box", "length": 10, "width": 10, "height": 10}}));
    assert!(!r.is_error, "{}", r.text);

    let mut theirs = std::fs::read(&file).unwrap();
    theirs.push(b'\n');
    std::fs::write(&file, &theirs).unwrap();
    for args in [json!({}), json!({"path": slash(&file)})] {
        let r = mcp.call("doc_save", args);
        assert!(r.is_error && r.text.contains("changed since"), "{}", r.text);
        assert_eq!(std::fs::read(&file).unwrap(), theirs);
    }

    let r = mcp.call("doc_save", json!({"overwrite": true}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("doc_save", json!({}));
    assert!(!r.is_error, "its own save is not a change by someone else: {}", r.text);
    std::fs::remove_file(&file).unwrap();
    let r = mcp.call("doc_save", json!({}));
    assert!(!r.is_error && file.exists(), "{}", r.text);
}

#[test]
fn export_replaces_a_file_of_another_kind_only_with_overwrite() {
    let (own, _work, folder) = dirs();
    let mut mcp = server(own.path(), &folder);
    let r = mcp.call("feature_add", json!({"feature": {"type": "box", "length": 10, "width": 10, "height": 10}}));
    assert!(!r.is_error, "{}", r.text);
    let stl = folder.join("a.stl");
    std::fs::write(&stl, "keep me").unwrap();
    let r = mcp.call("export", json!({"path": slash(&stl), "format": "stl"}));
    assert!(r.is_error && r.text.contains("overwrite: true"), "{}", r.text);
    assert_eq!(std::fs::read_to_string(&stl).unwrap(), "keep me");
    let r = mcp.call("export", json!({"path": slash(&stl), "format": "stl", "overwrite": true}));
    assert!(!r.is_error, "{}", r.text);
    assert_ne!(std::fs::read(&stl).unwrap(), b"keep me");
    let r = mcp.call("export", json!({"path": slash(&stl), "format": "stl"}));
    assert!(!r.is_error, "an STL file is replaced without asking: {}", r.text);

    let kit = folder.join("kit");
    std::fs::create_dir_all(&kit).unwrap();
    std::fs::write(kit.join("Box.stl"), "keep me").unwrap();
    let whole = slash(&folder.join("kit.stl"));
    let r = mcp.call("export", json!({"path": whole, "format": "stl", "separate": true}));
    assert!(r.is_error && r.text.contains("overwrite: true"), "{}", r.text);
    assert_eq!(std::fs::read_to_string(kit.join("Box.stl")).unwrap(), "keep me");
    let r = mcp.call("export", json!({"path": whole, "format": "stl", "separate": true, "overwrite": true}));
    assert!(!r.is_error, "{}", r.text);
    assert_ne!(std::fs::read(kit.join("Box.stl")).unwrap(), b"keep me");
}

#[test]
fn export_refuses_a_format_it_does_not_list_whatever_the_path() {
    let (own, _work, folder) = dirs();
    let mut mcp = server(own.path(), &folder);
    let r = mcp.call("feature_add", json!({"feature": {"type": "box", "length": 10, "width": 10, "height": 10}}));
    assert!(!r.is_error, "{}", r.text);
    let kept = folder.join("notes.docx");
    std::fs::write(&kept, "keep me").unwrap();
    let calls = [
        json!({"path": slash(&folder.join("a.txt")), "format": "glb"}),
        json!({"path": slash(&kept), "format": "glb", "overwrite": true}),
        json!({"path": slash(&folder.join("a.glb")), "format": "GLB"}),
        json!({"path": slash(&folder.join("kit")), "format": "glb", "separate": true}),
        json!({"path": slash(&folder.join("a.obj")), "format": "obj"}),
        json!({"path": slash(&folder.join("a.stl")), "format": " stl"}),
    ];
    for call in calls {
        let r = mcp.call("export", call.clone());
        let format = call["format"].as_str().unwrap();
        assert!(r.is_error, "{call}: {}", r.text);
        assert_eq!(r.text, format!("Cannot export '{format}' files. Formats: step, stl, 3mf, dxf, svg."), "{call}");
    }
    assert_eq!(names_in(&folder), ["notes.docx"]);
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "keep me");
}
