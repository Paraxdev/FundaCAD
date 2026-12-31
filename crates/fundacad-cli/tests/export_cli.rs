//! `fundacad-engine export` on a tiny saved document, run as the user runs it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn document(dir: &Path, doc: serde_json::Value) -> PathBuf {
    let path = dir.join("part.funda");
    std::fs::write(&path, doc.to_string()).unwrap();
    path
}

fn two_bodies(dir: &Path) -> PathBuf {
    document(
        dir,
        serde_json::json!({"features": [
            {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
            {"id": "b", "type": "sphere", "radius": 4},
            {"id": "m", "type": "move", "x": 30},
        ]}),
    )
}

fn engine(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fundacad-engine"))
        .arg("export")
        .args(args)
        .env("FUNDACAD_BLOB_DIR", dir.join("blobs"))
        .output()
        .unwrap()
}

fn ok(out: &Output) {
    assert!(out.status.success(), "export failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn stl_triangles(path: &Path) -> u32 {
    let raw = std::fs::read(path).unwrap();
    let n = u32::from_le_bytes(raw[80..84].try_into().unwrap());
    assert_eq!(raw.len(), 84 + 50 * n as usize, "binary STL size does not match its triangle count");
    n
}

#[test]
fn a_document_exports_to_step_with_the_format_from_the_extension() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let out = dir.join("new").join("part.step");
    ok(&engine(dir, &[doc.to_str().unwrap(), "--out", out.to_str().unwrap()]));
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.starts_with("ISO-10303-21;"), "not a STEP file: {}", &text[..text.len().min(80)]);
    assert!(text.contains("MANIFOLD_SOLID_BREP"), "the STEP file holds no solid");
}

#[test]
fn a_document_exports_to_stl_and_a_finer_tolerance_gives_more_triangles() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let coarse = dir.join("coarse.stl");
    let fine = dir.join("fine.bin");
    ok(&engine(dir, &[doc.to_str().unwrap(), "--out", coarse.to_str().unwrap(), "--tolerance", "0.5"]));
    ok(&engine(dir, &[doc.to_str().unwrap(), "-o", fine.to_str().unwrap(), "--format", "stl", "--tolerance", "0.005"]));
    let (c, f) = (stl_triangles(&coarse), stl_triangles(&fine));
    assert!(c > 12 && f > c, "coarse {c} triangles, fine {f}");
}

#[test]
fn a_document_exports_to_3mf_and_bodies_pick_what_goes_in() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let all = dir.join("all.3mf");
    let one = dir.join("one.stl");
    ok(&engine(dir, &[doc.to_str().unwrap(), "--out", all.to_str().unwrap()]));
    let raw = std::fs::read(&all).unwrap();
    assert_eq!(&raw[..4], b"PK\x03\x04", "a 3MF file is a zip archive");
    assert!(raw.windows(16).any(|w| w == b"3D/3dmodel.model"), "the 3MF archive holds no model");

    let listed = engine(dir, &[doc.to_str().unwrap(), "--out", one.to_str().unwrap(), "--bodies", "nope"]);
    assert_eq!(listed.status.code(), Some(1));
    let err = String::from_utf8_lossy(&listed.stderr);
    assert!(err.contains("no body named nope"), "{err}");

    let both = dir.join("both.stl");
    ok(&engine(dir, &[doc.to_str().unwrap(), "--out", both.to_str().unwrap()]));
    let names: Vec<String> = err.rsplit("has ").next().unwrap().trim().split(", ").map(String::from).collect();
    ok(&engine(dir, &[doc.to_str().unwrap(), "--out", one.to_str().unwrap(), "--bodies", &names[0]]));
    assert!(stl_triangles(&one) < stl_triangles(&both));
}

#[test]
fn a_join_keeps_its_target_id_unless_the_file_is_older_than_the_id_map() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let out = dir.join("joined.step");
    let mut exports = |version: u32| {
        let doc = document(
            dir,
            serde_json::json!({"version": version, "features": [
                {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10, "operation": "new"},
                {"id": "b", "type": "sphere", "radius": 7, "operation": "join", "targets": ["body1"]},
                {"id": "m", "type": "move", "bodies": ["body1"], "dx": 30},
            ]}),
        );
        engine(dir, &[doc.to_str().unwrap(), "--out", out.to_str().unwrap(), "--bodies", "body1"])
    };
    ok(&exports(10));
    let old = exports(9);
    assert!(!old.status.success(), "the join of a file from before the map is body2");
}

#[test]
fn an_unknown_format_and_a_failed_rebuild_exit_nonzero_with_one_line() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let bad = engine(dir, &[doc.to_str().unwrap(), "--out", dir.join("x.obj").to_str().unwrap()]);
    assert_eq!(bad.status.code(), Some(2));
    let err = String::from_utf8_lossy(&bad.stderr);
    assert_eq!(err.trim().lines().count(), 1, "{err}");
    assert!(err.contains("unknown export format obj"), "{err}");

    let broken = document(
        dir,
        serde_json::json!({"features": [
            {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
            {"id": "f", "type": "fillet", "edges": ["no-such-edge"], "radius": 1},
        ]}),
    );
    let out = dir.join("broken.step");
    let failed = engine(dir, &[broken.to_str().unwrap(), "--out", out.to_str().unwrap()]);
    let err = String::from_utf8_lossy(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1), "{err}");
    let last = err.trim().lines().last().unwrap_or_default();
    assert!(last.starts_with("fundacad-engine: export: rebuild failed at feature f"), "{err}");
    assert!(!out.exists());
}

#[test]
fn an_out_that_is_the_input_is_refused_and_the_document_kept() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let before = std::fs::read(&doc).unwrap();
    let r = engine(
        dir,
        &[doc.to_str().unwrap(), "--out", dir.join(".").join("part.funda").to_str().unwrap(), "--format", "step"],
    );
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("is the input document"));
    assert_eq!(std::fs::read(&doc).unwrap(), before);
}

#[test]
fn a_flag_with_no_value_is_a_usage_error() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let r = engine(dir, &[doc.to_str().unwrap(), "-o", "--format", "step"]);
    assert_eq!(r.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&r.stderr).contains("--out needs a value"));
}

#[test]
fn an_upper_case_stp_extension_is_step_and_leaves_no_stage_behind() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let out = dir.join("PART.STP");
    std::fs::write(&out, "an earlier export").unwrap();
    ok(&engine(dir, &[doc.to_str().unwrap(), "--out", out.to_str().unwrap()]));
    assert!(std::fs::read_to_string(&out).unwrap().starts_with("ISO-10303-21;"));
    let left: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(left.iter().all(|n| !n.to_string_lossy().starts_with(".fundacad-")), "{left:?}");
}

#[test]
fn a_private_blob_store_leaves_other_temporary_files_alone() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let doc = two_bodies(dir);
    let out = dir.join("exports").join("part.stl");
    let scratch = dir.join("scratch");
    std::fs::create_dir(&scratch).unwrap();
    let keep = scratch.join("keep.txt");
    std::fs::write(&keep, "keep").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fundacad-engine"))
        .arg("export")
        .arg(doc)
        .arg("--out")
        .arg(&out)
        .env_remove("FUNDACAD_BLOB_DIR")
        .env("TEMP", &scratch)
        .env("TMP", &scratch)
        .env("TMPDIR", &scratch)
        .output()
        .unwrap();
    ok(&result);
    assert!(stl_triangles(&out) > 0);
    assert_eq!(std::fs::read_to_string(keep).unwrap(), "keep");
    assert_eq!(std::fs::read_dir(scratch).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(out.parent().unwrap()).unwrap().count(), 1);
}
