//! Over stdio: by default the file tools reach any plain folder but the app's data
//! folder and the login folders, and a server given folders keeps to them.

mod common;

use std::path::{Path, PathBuf};

use common::{env, Mcp};
use fundacad_core::app_folder::APP_DIR;
use serde_json::json;

/// A server whose temp, blob dir and working folder are all inside `own`, so
/// the system temp the test folders live in is not one of its folders.
fn server(own: &Path, extra: &[(&str, &str)], args: &[&str]) -> Mcp {
    server_in(own, &own.join("tmp"), extra, args)
}

fn server_in(own: &Path, cwd: &Path, extra: &[(&str, &str)], args: &[&str]) -> Mcp {
    let tmp = own.join("tmp");
    let blobs = own.join("blobs");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::create_dir_all(&blobs).unwrap();
    let (t, b) = (tmp.to_string_lossy().into_owned(), blobs.to_string_lossy().into_owned());
    let mut pairs =
        vec![("TMP", t.as_str()), ("TEMP", t.as_str()), ("TMPDIR", t.as_str()), ("FUNDACAD_BLOB_DIR", b.as_str())];
    pairs.extend_from_slice(extra);
    Mcp::start_with_args(&env(&pairs), cwd, args)
}

fn dirs() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let own = tempfile::Builder::new().prefix("scope-own-").tempdir().unwrap();
    let work = tempfile::Builder::new().prefix("scope-work-").tempdir().unwrap();
    let folder = work.path().join("parts");
    std::fs::create_dir_all(&folder).unwrap();
    (own, work, folder)
}

fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[test]
fn a_folder_not_given_is_refused_and_the_error_says_how_to_give_it() {
    let (own, _work, folder) = dirs();
    let mut mcp = server(own.path(), &[("FUNDACAD_MCP_STRICT", "1")], &[]);
    let r = mcp.call("doc_save", json!({"path": slash(&folder.join("a.funda"))}));
    assert!(r.is_error, "{}", r.text);
    assert!(!folder.join("a.funda").exists());
    let canon = std::fs::canonicalize(&folder).unwrap();
    let canon = canon.to_string_lossy();
    let canon = canon.trim_start_matches(r"\\?\");
    assert!(r.text.contains("outside the folders"), "{}", r.text);
    assert!(r.text.contains(&format!("Allowing {canon} would")), "{}", r.text);
    assert!(r.text.contains("--mcp --allow-path") && r.text.contains("FUNDACAD_MCP_ALLOW_PATHS"), "{}", r.text);
    assert!(!r.text.contains("copy the file"), "{}", r.text);
    let r = mcp.call("doc_open", json!({"path": slash(&folder.join("a.funda"))}));
    assert!(r.is_error && r.text.contains("outside the folders"), "{}", r.text);
    let r = mcp.call("doc_import", json!({"path": slash(&folder.join("a.step"))}));
    assert!(r.is_error && r.text.contains("outside the folders"), "{}", r.text);
    let r = mcp.call("export", json!({"path": slash(&folder.join("a.stl")), "format": "stl"}));
    assert!(r.is_error && r.text.contains("outside the folders"), "{}", r.text);
}

#[test]
fn by_default_the_tools_reach_any_plain_folder() {
    let (own, work, folder) = dirs();
    let home = work.path().join("me");
    let documents = home.join("Documents");
    let roaming = home.join("AppData").join("Roaming");
    let data = if cfg!(windows) {
        roaming.clone()
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        home.join("config")
    }
    .join(APP_DIR);
    let v1 = if cfg!(any(windows, target_os = "macos")) {
        data.with_file_name("dev.fundacad.app")
    } else {
        home.join("data").join("dev.fundacad.app")
    };
    let startup = roaming.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup");
    let autostart = home.join("config").join("autostart");
    for d in [&documents, &data.join("recovery"), &startup, &autostart] {
        std::fs::create_dir_all(d).unwrap();
    }
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let (h, r, x, c) = (s(&home), s(&roaming), s(&home.join("data")), s(&home.join("config")));
    let vars = [("USERPROFILE", &h), ("HOME", &h), ("APPDATA", &r), ("XDG_DATA_HOME", &x), ("XDG_CONFIG_HOME", &c)];
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut mcp = server_in(own.path(), &folder, &vars, &[]);
    let file = folder.join("a.funda");
    let r = mcp.call("doc_save", json!({"path": slash(&file)}));
    assert!(!r.is_error, "{}", r.text);
    assert!(file.exists());
    let r = mcp.call("doc_save", json!({"path": "rel.funda"}));
    assert!(!r.is_error, "{}", r.text);
    assert!(folder.join("rel.funda").exists(), "a relative path lands in the working folder");
    let r = mcp.call("export", json!({"path": slash(&documents.join("a.stl")), "format": "stl"}));
    assert!(!r.text.contains("refused") && !r.text.contains("outside the folders"), "{}", r.text);
    let r = mcp.call("doc_open", json!({"path": slash(&file)}));
    assert!(!r.is_error, "{}", r.text);
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let r = mcp.call("doc_save", json!({"path": slash(&folder.join(".git").join("b.funda"))}));
    assert!(r.is_error && r.text.contains("hidden"), "{}", r.text);
    let r = mcp.call("doc_save", json!({"path": format!("{}/../.ssh/x.funda", slash(&folder))}));
    assert!(r.is_error && r.text.contains("hidden"), "{}", r.text);
    let r = mcp.call("doc_save", json!({"path": slash(&home.join("a.funda"))}));
    assert!(r.is_error && r.text.contains("home folder itself"), "{}", r.text);
    assert!(!home.join("a.funda").exists());
    for (p, why) in [
        (data.join("a.funda"), "the app's own data folder"),
        (v1.join("recovery").join("a.funda"), "FundaCAD 1's data folder"),
        (v1.with_file_name("dev.fundacad.app.dev").join("a.funda"), "FundaCAD 1's data folder"),
        (startup.join("a.funda"), "run at login"),
        (autostart.join("a.funda"), "run at login"),
    ] {
        let r = mcp.call("doc_save", json!({"path": slash(&p)}));
        assert!(r.is_error && r.text.contains(why), "{}: {}", p.display(), r.text);
        assert!(!p.exists());
    }
    let r = mcp.call("export", json!({"path": slash(&startup.join("a.stl")), "format": "stl"}));
    assert!(r.is_error && r.text.contains("run at login"), "{}", r.text);
    let r = mcp.call("doc_save", json!({"path": slash(&folder.join("a.txt"))}));
    assert!(r.is_error && r.text.contains(".funda"), "{}", r.text);
    assert!(!folder.join("a.txt").exists());
    let snapshot = data.join("recovery").join("r.funda");
    let r = mcp.call("doc_save", json!({"path": slash(&snapshot)}));
    assert!(r.is_error, "{}", r.text);
    assert_eq!(
        r.text,
        format!(
            "{} is refused: the app's recovery folder holds the snapshots FundaCAD writes itself. Save to a \
             folder of your own, such as one under Documents.",
            snapshot.display()
        )
    );
    assert!(!snapshot.exists());
    std::fs::copy(&file, &snapshot).unwrap();
    let r = mcp.call("doc_open", json!({"path": slash(&snapshot)}));
    assert!(!r.is_error, "the recovery folder is the app's own, so a snapshot opens: {}", r.text);
}

#[test]
fn a_dropped_allow_path_is_said_in_the_refusal() {
    let (own, work, folder) = dirs();
    let home = work.path().join("me");
    std::fs::create_dir_all(&home).unwrap();
    let h = home.to_string_lossy().into_owned();
    let mut mcp = server(own.path(), &[("USERPROFILE", &h), ("HOME", &h)], &["--mcp", "--allow-path", &h]);
    let r = mcp.call("doc_save", json!({"path": slash(&folder.join("a.funda"))}));
    assert!(r.is_error, "{}", r.text);
    assert!(r.text.contains(&format!("{h} was ignored")) && r.text.contains("home folder itself"), "{}", r.text);
}

#[test]
fn allow_path_and_the_env_list_open_a_folder_but_not_its_hidden_ones() {
    let (own, _work, folder) = dirs();
    let given = folder.to_string_lossy().into_owned();
    for (extra, args) in
        [(vec![], vec!["--allow-path", given.as_str()]), (vec![("FUNDACAD_MCP_ALLOW_PATHS", given.as_str())], vec![])]
    {
        let mut mcp = server(own.path(), &extra, &args);
        let file = folder.join("a.funda");
        let _ = std::fs::remove_file(&file);
        let r = mcp.call("doc_save", json!({"path": slash(&file)}));
        assert!(!r.is_error, "{args:?} {extra:?}: {}", r.text);
        assert!(file.exists());
        let r = mcp.call("doc_open", json!({"path": slash(&file)}));
        assert!(!r.is_error, "{}", r.text);
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        let r = mcp.call("doc_save", json!({"path": slash(&folder.join(".git").join("b.funda"))}));
        assert!(r.is_error && r.text.contains("hidden"), "{}", r.text);
        let r = mcp.call("doc_save", json!({"path": format!("{}/../escaped.funda", slash(&folder))}));
        assert!(r.is_error && r.text.contains("outside the folders"), "{}", r.text);
    }
}

#[test]
fn the_documents_folder_joins_once_it_is_saved_there() {
    let (own, _work, folder) = dirs();
    let given = folder.to_string_lossy().into_owned();
    let mut mcp = server(own.path(), &[], &["--allow-path", &given]);
    let sub = folder.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let r = mcp.call("doc_save", json!({"path": slash(&sub.join("a.funda"))}));
    assert!(!r.is_error, "{}", r.text);
    let r = mcp.call("doc_save", json!({}));
    assert!(!r.is_error, "saving again where it was opened: {}", r.text);
}

#[test]
fn the_hints_reach_the_client_in_tools_list() {
    let (own, _work, _folder) = dirs();
    let mut mcp = server(own.path(), &[], &[]);
    let tools = mcp.tools();
    let get = |name: &str| tools.iter().find(|t| t["name"] == name).cloned().unwrap();
    assert_eq!(get("inspect")["annotations"]["readOnlyHint"], json!(true));
    assert_eq!(get("doc_save")["annotations"]["readOnlyHint"], json!(false));
    assert_eq!(get("export")["annotations"]["destructiveHint"], json!(true));
    assert!(tools.iter().all(|t| t["annotations"]["openWorldHint"] == json!(false)));
}
