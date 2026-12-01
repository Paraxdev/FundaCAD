use super::*;

fn list(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn private_and_loopback_addresses_are_not_public() {
    for bad in [
        "127.0.0.1",
        "10.0.0.1",
        "192.168.1.2",
        "169.254.1.1",
        "0.0.0.0",
        "100.64.0.1",
        "::1",
        "fe80::1",
        "fd00::1",
        "::ffff:127.0.0.1",
        "64:ff9b::a00:1",
        "2002:c0a8:101::1",
        "192.0.0.8",
        "198.18.0.1",
        "198.19.255.1",
        "2001::1",
        "2001:db8::1",
        "100::1",
    ] {
        assert!(!is_public(bad.parse().unwrap()), "{bad}");
    }
    for ok in ["8.8.8.8", "52.1.2.3", "2606:4700::1111"] {
        assert!(is_public(ok.parse().unwrap()), "{ok}");
    }
}

#[test]
fn a_name_that_resolves_to_this_machine_is_refused() {
    assert!(resolve_public("localhost", 443).is_err());
    assert!(resolve_public("127.0.0.1", 443).is_err());
}

#[test]
fn only_https_to_a_named_host_on_the_list_is_let_through() {
    let hosts = list(&[".onshape.com"]);
    assert_eq!(check_target("https://cad.onshape.com/api/x", &hosts), Ok("cad.onshape.com".into()));
    assert_eq!(check_target("https://ACME.onshape.com", &hosts), Ok("acme.onshape.com".into()));
    for bad in [
        "http://cad.onshape.com/api",
        "https://onshape.com/api",
        "https://a.b.onshape.com/api",
        "https://evil.example/api",
        "https://cad.onshape.com.evil.example/api",
        "https://cad.onshape.com:8443/api",
        "https://user@cad.onshape.com/api",
        "https://1.2.3.4/api",
        "https://[::1]/api",
        "ftp://cad.onshape.com/api",
        "https://cad.onshape.com\\evil.example/api",
        "https://cad%2eonshape.com/api",
    ] {
        assert!(check_target(bad, &hosts).is_err(), "{bad}");
    }
    assert!(host_allowed("example.com", &list(&["example.com"])));
    assert!(!host_allowed("a.example.com", &list(&["example.com"])));
}

#[test]
fn a_request_off_the_list_never_reaches_the_network() {
    let web = Web { hosts: list(&[".onshape.com"]), downloads: std::env::temp_dir() };
    let req = WebRequest { method: "GET".into(), url: "https://evil.example/".into(), ..Default::default() };
    assert!(web.send(&req).unwrap_err().contains("not one of the hosts"));
    let req = WebRequest { url: "https://cad.onshape.com/x".into(), save_as: Some("../x".into()), ..req };
    assert!(web.send(&req).unwrap_err().contains("not a file name"));
}

#[test]
fn stale_downloads_are_swept_and_fresh_ones_kept() {
    let dir = std::env::temp_dir().join(format!("fundacad-onshape-sweep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.step");
    std::fs::write(&f, b"x").unwrap();
    sweep_stale(&dir, SystemTime::now());
    assert!(f.exists());
    sweep_stale(&dir, SystemTime::now() + STALE + Duration::from_secs(60));
    assert!(!f.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_a_file_in_the_downloads_folder_is_removed() {
    let dir = std::env::temp_dir().join(format!("fundacad-onshape-rm-{}", std::process::id()));
    let other = std::env::temp_dir().join(format!("fundacad-onshape-keep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let (a, b) = (dir.join("a.step"), other.join("b.step"));
    std::fs::write(&a, b"x").unwrap();
    std::fs::write(&b, b"x").unwrap();
    remove_download(&dir, &a);
    remove_download(&dir, &b);
    assert!(!a.exists() && b.exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}

#[test]
fn a_windows_device_is_not_a_file_name() {
    for bad in ["CON.step", "nul.part", "com1.step", "LPT9", "aux"] {
        assert!(safe_name(bad).is_err(), "{bad}");
    }
    for ok in ["Part_Studio_1.step", "console.step", "com10.step", "COMA.part"] {
        assert_eq!(safe_name(ok), Ok(ok), "{ok}");
    }
}
