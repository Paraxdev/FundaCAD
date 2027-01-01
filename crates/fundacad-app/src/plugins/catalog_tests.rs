use std::cmp::Ordering;

use super::*;

fn entry_json(id: &str, version: &str, api: &str) -> String {
    format!(
        r#"{{"id":"{id}","name":"N {id}","version":"{version}","summary":"s","author":"A","hostApi":"{api}",
        "file":"x.fplugin","url":"https://example.invalid/x.fplugin","sha256":"{sha}","size":3,
        "intents":["document.read"],"icon":null,"extra":{{"a":1}}}}"#,
        sha = "ab".repeat(32)
    )
}

fn entry(version: &str, api: &str) -> Entry {
    parse(&format!(r#"{{"schema":1,"plugins":[{}]}}"#, entry_json("FundaCAD.Screws", version, api))).unwrap().plugins[0]
        .clone()
}

#[test]
fn reads_the_published_shape_and_ignores_unknown_fields() {
    let text = format!(
        r#"{{"schema":1,"generated":"2026-12-04T00:00:00Z","future":true,"plugins":[{}]}}"#,
        entry_json("FundaCAD.Screws", "1.2.0", "1.3")
    );
    let i = parse(&text).unwrap();
    assert_eq!(i.generated.as_deref(), Some("2026-12-04T00:00:00Z"));
    assert_eq!(i.plugins.len(), 1);
    let e = &i.plugins[0];
    assert_eq!(
        (e.id.as_str(), e.version.as_str(), e.host_api.as_str(), e.size),
        ("FundaCAD.Screws", "1.2.0", "1.3", 3)
    );
    assert_eq!(e.intents, vec!["document.read".to_owned()]);
}

#[test]
fn skips_bad_entries_and_keeps_the_rest() {
    let good = entry_json("FundaCAD.Screws", "1.0.0", "1.3");
    let bad_id = entry_json("../evil", "1.0.0", "1.3");
    let bad_sha = good.replace(&"ab".repeat(32), "zz");
    let duplicate = entry_json("fundacad.screws", "2.0.0", "1.3");
    let text = format!(
        r#"{{"schema":1,"plugins":[{good},{bad_id},{bad_sha},{{"id":"A.B"}},42,{duplicate},{}]}}"#,
        entry_json("FundaCAD.Texture", "0.1.0", "1.0")
    );
    let ids: Vec<String> = parse(&text).unwrap().plugins.into_iter().map(|e| e.id).collect();
    assert_eq!(ids, ["FundaCAD.Screws", "FundaCAD.Texture"]);
}

#[test]
fn refuses_a_list_it_cannot_read() {
    assert!(parse("not json").is_err());
    assert!(parse(r#"{"plugins":[]}"#).is_err());
    assert!(parse(r#"{"schema":2,"plugins":[]}"#).is_err());
    assert!(parse(r#"{"schema":1}"#).is_err());
    assert!(parse("\u{feff}{\"schema\":1,\"plugins\":[]}").unwrap().plugins.is_empty());
}

#[test]
fn compares_versions() {
    assert_eq!(compare("1.2.0", "1.10.0"), Ordering::Less);
    assert_eq!(compare("2.0", "2.0.0"), Ordering::Equal);
    assert_eq!(compare("1.0.0-beta", "1.0.0"), Ordering::Less);
    assert_eq!(compare("1.0.1", "1.0.0"), Ordering::Greater);
    let rising = ["1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-beta", "1.0.0-rc.1", "1.0.0-rc.9", "1.0.0-rc.10", "1.0.0"];
    for two in rising.windows(2) {
        assert_eq!(compare(two[1], two[0]), Ordering::Greater, "{two:?}");
    }
    assert_eq!(compare("1.0.0-rc.1+a", "1.0.0-rc.1+b"), Ordering::Equal);
}

#[test]
fn host_api_above_the_host_is_incompatible() {
    let (major, minor) = package::HOST_API;
    assert_eq!(state(&entry("1.0.0", &format!("{major}.{minor}")), None), State::Install);
    assert_eq!(state(&entry("1.0.0", &format!("{major}.0")), None), State::Install);
    assert_eq!(state(&entry("1.0.0", &format!("{major}.{}", minor + 1)), None), State::Incompatible);
    assert_eq!(state(&entry("1.0.0", &format!("{}.0", major + 1)), None), State::Incompatible);
    assert_eq!(state(&entry("1.0.0", "junk"), None), State::Incompatible);
}

#[test]
fn state_per_card() {
    let fits = format!("{}.{}", package::HOST_API.0, package::HOST_API.1);
    let e = entry("1.2.0", &fits);
    assert_eq!(state(&e, None), State::Install);
    assert_eq!(state(&e, Some("1.2.0")), State::Installed);
    assert_eq!(state(&e, Some("1.3.0")), State::Installed);
    assert_eq!(state(&e, Some("1.1.9")), State::Update);
    let newer_api = entry("1.2.0", "1.99");
    assert_eq!(state(&newer_api, Some("1.2.0")), State::Installed);
    assert_eq!(state(&newer_api, Some("1.0.0")), State::Incompatible);
}

#[test]
fn search_matches_every_word() {
    let e = entry("1.0.0", "1.3");
    assert!(matches(&e, ""));
    assert!(matches(&e, "screws a"));
    assert!(!matches(&e, "screws gear"));
}

#[test]
fn a_download_that_does_not_match_is_refused() {
    let mut e = entry("1.0.0", "1.3");
    e.sha256 = hex_sha256(b"abc");
    assert!(verify(&e, b"abc").is_ok());
    assert!(verify(&e, b"abd").is_err());
    assert!(verify(&e, b"abcd").is_err());
}

#[test]
fn downloads_from_a_local_list_and_refuses_a_wrong_checksum() {
    let dir = std::env::temp_dir().join(format!("fundacad-catalog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("x.fplugin"), b"abc").unwrap();
    let index = dir.join("list.json").to_string_lossy().into_owned();
    let mut e = entry("1.0.0", "1.3");
    e.url = "x.fplugin".into();
    e.file = "../../evil.exe".into();
    e.sha256 = hex_sha256(b"abc");
    let config = dir.join("config");
    let got = download(&e, &index, &config).unwrap();
    assert_eq!(got, config.join("plugin-downloads").join("evil.exe.fplugin"));
    assert_eq!(std::fs::read(&got).unwrap(), b"abc");
    e.sha256 = hex_sha256(b"abd");
    assert!(download(&e, &index, &config).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn caches_the_list_it_fetched() {
    let dir = std::env::temp_dir().join(format!("fundacad-catalog-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let list = dir.join("list.json");
    std::fs::write(&list, format!(r#"{{"schema":1,"plugins":[{}]}}"#, entry_json("A.B", "1.0.0", "1.3"))).unwrap();
    let url = format!("file:///{}", list.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
    let got = fetch_index(&url, Some(&dir)).unwrap();
    assert_eq!(cached(&dir), Some(got));
    assert!(matches!(fetch_index(&dir.join("gone.json").to_string_lossy(), None), Err(Fail::Error(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_download_never_takes_a_device_name() {
    let mut e = entry("1.0.0", "1.3");
    for (file, want) in [
        ("nul.fplugin", "plugin-nul.fplugin"),
        ("CON", "plugin-CON.fplugin"),
        ("aux.tar.fplugin", "plugin-aux.tar.fplugin"),
        ("com1.fplugin", "plugin-com1.fplugin"),
        ("console.fplugin", "console.fplugin"),
    ] {
        e.file = file.into();
        assert_eq!(file_name(&e), want, "{file}");
    }
}

#[test]
fn a_package_address_stays_where_the_list_allows() {
    let web = "https://example.invalid/list.json";
    assert_eq!(resolve(web, "https://example.invalid/x.fplugin").unwrap(), "https://example.invalid/x.fplugin");
    assert!(resolve(web, "x.fplugin").is_err());
    assert!(resolve(web, "file:///C:/x.fplugin").is_err());
    assert!(resolve(web, "C:/x.fplugin").is_err());
    let dir = std::env::temp_dir().join("lists");
    let list = dir.join("list.json").to_string_lossy().into_owned();
    assert_eq!(Path::new(&resolve(&list, "x.fplugin").unwrap()), dir.join("x.fplugin"));
    assert_eq!(Path::new(&resolve(&list, "sub/x.fplugin").unwrap()), dir.join("sub/x.fplugin"));
    assert!(resolve(&list, "../x.fplugin").is_err());
    assert!(resolve(&list, "sub/../../x.fplugin").is_err());
    assert!(resolve(&list, "https://example.invalid/x.fplugin").is_ok());
}

#[test]
fn a_build_reads_the_list_of_the_release_it_came_from() {
    let latest = "https://github.com/Paraxdev/FundaCAD/releases/latest/download/fundacad-2-plugins.json";
    let develop = "https://github.com/Paraxdev/FundaCAD/releases/download/v2-experimental/fundacad-2-plugins.json";
    let rc = "https://github.com/Paraxdev/FundaCAD/releases/download/v2-rc/fundacad-2-plugins.json";
    for (version, want) in [
        ("2.0.0", latest),
        ("v2.1.3", latest),
        ("2.0.0+build.7", latest),
        ("2.0.0-indev.227", develop),
        ("2.0.0-beta.1", develop),
        ("2.0.0-rc.12", rc),
        ("2.1.0-rc.1+x", rc),
        ("junk", develop),
    ] {
        assert_eq!(index_for(version), want, "{version}");
        assert_eq!(index_or(None, index_for(version)), want);
        assert_eq!(index_or(Some("  ".into()), index_for(version)), want);
        assert_eq!(index_or(Some("D:/lists/mine.json".into()), index_for(version)), "D:/lists/mine.json");
    }
}
