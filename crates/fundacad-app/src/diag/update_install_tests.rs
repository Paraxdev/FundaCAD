use ed25519_dalek::SigningKey;

use super::*;
use crate::diag::update::tests::FakeNet;
use crate::diag::update_sig::tests::{sign, test_key};

fn probe(os: &'static str, exe: &str) -> Probe {
    Probe {
        os,
        exe: PathBuf::from(exe),
        portable: false,
        appimage: None,
        flatpak: false,
        uninstaller: false,
        apk: None,
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-upd-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn each_kind_of_install_is_told_apart() {
    // Backslash paths only split into folders on a Windows host.
    if cfg!(windows) {
        let exe = r"C:\Users\a\AppData\Local\FundaCAD 2 Experimental\fundacad-app.exe";
        let setup = Probe { uninstaller: true, ..probe("windows", exe) };
        let dir = PathBuf::from(r"C:\Users\a\AppData\Local\FundaCAD 2 Experimental");
        assert_eq!(detect_from(&setup), Ok(Target::Setup { dir }));
        let portable = Probe { portable: true, ..probe("windows", r"D:\tools\fundacad.exe") };
        assert_eq!(detect_from(&portable), Ok(Target::Portable { exe: PathBuf::from(r"D:\tools\fundacad.exe") }));
        assert_eq!(detect_from(&probe("windows", r"D:\unzipped\fundacad-app.exe")), Err(Manual::Folder));
    }

    let appimage =
        Probe { appimage: Some("/home/a/FundaCAD.AppImage".into()), ..probe("linux", "/tmp/.mount/usr/bin/x") };
    assert_eq!(detect_from(&appimage), Ok(Target::AppImage { path: PathBuf::from("/home/a/FundaCAD.AppImage") }));
    assert_eq!(detect_from(&Probe { flatpak: true, ..appimage }), Err(Manual::Flatpak));
    assert_eq!(detect_from(&probe("linux", "/usr/bin/fundacad-app")), Err(Manual::Package));
    assert_eq!(detect_from(&probe("linux", "/home/a/build/fundacad-app")), Err(Manual::Folder));

    let mac = probe("macos", "/Applications/FundaCAD 2.app/Contents/MacOS/fundacad-app");
    assert_eq!(detect_from(&mac), Ok(Target::MacApp { bundle: PathBuf::from("/Applications/FundaCAD 2.app") }));
    assert_eq!(detect_from(&probe("macos", "/Users/a/bin/fundacad-app")), Err(Manual::Folder));

    let signed =
        |cert: &str| Probe { apk: Some((100321, cert.into())), ..probe("android", "/system/bin/app_process64") };
    assert_eq!(detect_from(&signed(RELEASE_CERT.trim())), Ok(Target::Android { code: 100321 }));
    assert_eq!(detect_from(&signed(&"0".repeat(64))), Err(Manual::Apk));
    assert_eq!(detect_from(&probe("android", "/system/bin/app_process64")), Err(Manual::Apk));
}

#[test]
fn platform_keys_never_match_fundacad_one() {
    let setup = Target::Setup { dir: PathBuf::new() };
    assert_eq!(platform_key(&setup, "windows", "x86_64"), "fc2-windows-x86_64-setup");
    let mac = Target::MacApp { bundle: PathBuf::new() };
    assert_eq!(platform_key(&mac, "macos", "aarch64"), "fc2-darwin-aarch64-app");
    let img = Target::AppImage { path: PathBuf::new() };
    assert_eq!(platform_key(&img, "linux", "x86_64"), "fc2-linux-x86_64-appimage");
    // As update-feed.py writes it.
    assert_eq!(platform_key(&Target::Android { code: 1 }, "android", "aarch64"), "fc2-android-aarch64-apk");
}

#[test]
fn a_download_name_stays_in_its_folder() {
    assert_eq!(file_name("https://x/r/fundacad-2-setup.exe?x=1"), "fundacad-2-setup.exe");
    assert_eq!(file_name("https://x/../../evil"), "evil");
    assert_eq!(file_name("https://x/..%2F..%2Fa b.exe"), "2F..2Fab.exe");
    assert_eq!(file_name("https://x/"), "fundacad-update");
    assert_eq!(file_name("https://x/..."), "fundacad-update");
}

fn ok(_: &Path) -> Result<(), String> {
    Ok(())
}

#[test]
fn only_a_signed_download_is_kept() {
    let sk = SigningKey::from_bytes(&[3; 32]);
    let key = test_key(&sk);
    let payload = b"new fundacad".to_vec();
    let mut net = FakeNet::default();
    net.files.insert("https://x/good.exe".into(), payload.clone());
    net.files.insert("https://x/bad.exe".into(), b"tampered".to_vec());
    net.files.insert("https://x/renamed.exe".into(), payload.clone());
    let base = scratch("fetch");

    let good =
        Asset { url: "https://x/good.exe".into(), signature: sign(&sk, &payload, "good.exe"), ..Asset::default() };
    let got = fetch_verified(&net, &good, "2.1.0", &key, &base, &mut |_, _| {}).unwrap();
    assert_eq!(std::fs::read(&got).unwrap(), payload);
    assert!(got.parent().unwrap().starts_with(&base) && got.parent().unwrap() != base);

    let bad = Asset { url: "https://x/bad.exe".into(), signature: sign(&sk, &payload, "bad.exe"), ..Asset::default() };
    assert!(matches!(fetch_verified(&net, &bad, "2.1.0", &key, &base, &mut |_, _| {}), Err(Fail::Unverified(_))));
    // A good signature made for another file does not vouch for this one.
    let moved = Asset { url: "https://x/renamed.exe".into(), signature: good.signature.clone(), ..Asset::default() };
    assert!(matches!(fetch_verified(&net, &moved, "2.1.0", &key, &base, &mut |_, _| {}), Err(Fail::Unverified(_))));
    assert_eq!(std::fs::read_dir(&base).unwrap().count(), 1, "failed downloads leave nothing");

    let sized = |size| Asset { size: Some(size), ..good.clone() };
    let got = fetch_verified(&net, &sized(payload.len() as u64 + 1), "2.1.0", &key, &base, &mut |_, _| {});
    assert_eq!(got, Err(Fail::Download("the file has 12 bytes, not 13".into())));
    let whole = fetch_verified(&net, &sized(payload.len() as u64), "2.1.0", &key, &base, &mut |_, _| {});
    assert!(whole.is_ok());

    let gone = Asset { url: "https://x/gone.exe".into(), signature: "x".into(), ..Asset::default() };
    assert!(matches!(fetch_verified(&net, &gone, "2.1.0", &key, &base, &mut |_, _| {}), Err(Fail::Download(_))));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_signed_name_is_the_url_as_published() {
    assert_eq!(url_file("https://x/r/FundaCAD_2.1.0_x64-setup.exe?a=1#b"), "FundaCAD_2.1.0_x64-setup.exe");
}

#[test]
fn a_one_file_install_is_swapped_and_the_old_kept_aside() {
    let dir = scratch("swap");
    let exe = dir.join("fundacad.exe");
    std::fs::write(&exe, b"old").unwrap();
    let new = dir.join("download.bin");
    std::fs::write(&new, b"new").unwrap();
    let start = apply(&Target::Portable { exe: exe.clone() }, &new, &ok).unwrap();
    assert_eq!(start, exe);
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    assert_eq!(std::fs::read(dir.join("fundacad.exe.old")).unwrap(), b"old");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_that_fails_its_second_check_is_not_swapped_in() {
    let dir = scratch("recheck");
    let exe = dir.join("fundacad.exe");
    std::fs::write(&exe, b"old").unwrap();
    let new = dir.join("download.bin");
    std::fs::write(&new, b"new").unwrap();
    let refuse = |_: &Path| Err("changed since".to_string());
    assert!(apply(&Target::Portable { exe: exe.clone() }, &new, &refuse).is_err());
    assert_eq!(std::fs::read(&exe).unwrap(), b"old");
    assert!(!dir.join("fundacad.exe.old").exists() && !dir.join("fundacad.new").exists());

    std::fs::write(dir.join("fundacad-app.exe"), b"app").unwrap();
    assert!(apply(&Target::Setup { dir: dir.clone() }, &new, &refuse).is_err());
    assert_eq!(std::fs::read(dir.join("fundacad-app.exe")).unwrap(), b"app");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_installer_that_fails_puts_the_programs_back() {
    let dir = scratch("setup");
    std::fs::write(dir.join("fundacad-app.exe"), b"app").unwrap();
    std::fs::write(dir.join("fundacad-engine.exe"), b"engine").unwrap();
    let not_a_program = dir.join("setup.exe");
    std::fs::write(&not_a_program, b"not a program").unwrap();
    assert!(apply(&Target::Setup { dir: dir.clone() }, &not_a_program, &ok).is_err());
    assert_eq!(std::fs::read(dir.join("fundacad-app.exe")).unwrap(), b"app");
    assert_eq!(std::fs::read(dir.join("fundacad-engine.exe")).unwrap(), b"engine");
    assert!(!dir.join("fundacad-app.exe.old").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cleaning_up_removes_only_earlier_download_folders() {
    let base = scratch("clean");
    let earlier = base.join("fc2-update-1-5");
    std::fs::create_dir_all(&earlier).unwrap();
    let mine = run_dir(&base).unwrap();
    std::fs::write(base.join("someone-elses.txt"), b"x").unwrap();
    std::fs::create_dir_all(base.join("other")).unwrap();
    let handed_over = base.join("fc2-update-2-5");
    std::fs::create_dir_all(&handed_over).unwrap();
    clean_runs(&base, Some(&handed_over.join("fundacad.apk")));
    assert!(!earlier.exists() && handed_over.exists());
    clean_runs(&base, None);
    assert!(!handed_over.exists());
    assert!(mine.exists() && base.join("someone-elses.txt").exists() && base.join("other").exists());
    let _ = std::fs::remove_dir_all(&base);
}
