use ed25519_dalek::SigningKey;

use super::*;
use crate::diag::update::tests::FakeNet;
use crate::diag::update_sig::tests::{sign, test_key};

fn probe(os: &'static str, exe: &str) -> Probe {
    Probe { os, exe: PathBuf::from(exe), portable: false, appimage: None, flatpak: false, uninstaller: false }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn each_kind_of_install_is_told_apart() {
    let exe = r"C:\Users\a\AppData\Local\FundaCAD 2 Experimental\fundacad-app.exe";
    let setup = Probe { uninstaller: true, ..probe("windows", exe) };
    let dir = PathBuf::from(r"C:\Users\a\AppData\Local\FundaCAD 2 Experimental");
    assert_eq!(detect_from(&setup), Ok(Target::Setup { dir }));
    let portable = Probe { portable: true, ..probe("windows", r"D:\tools\fundacad.exe") };
    assert_eq!(detect_from(&portable), Ok(Target::Portable { exe: PathBuf::from(r"D:\tools\fundacad.exe") }));
    assert_eq!(detect_from(&probe("windows", r"D:\unzipped\fundacad-app.exe")), Err(Manual::Folder));

    let appimage =
        Probe { appimage: Some("/home/a/FundaCAD.AppImage".into()), ..probe("linux", "/tmp/.mount/usr/bin/x") };
    assert_eq!(detect_from(&appimage), Ok(Target::AppImage { path: PathBuf::from("/home/a/FundaCAD.AppImage") }));
    assert_eq!(detect_from(&Probe { flatpak: true, ..appimage }), Err(Manual::Flatpak));
    assert_eq!(detect_from(&probe("linux", "/usr/bin/fundacad-app")), Err(Manual::Package));
    assert_eq!(detect_from(&probe("linux", "/home/a/build/fundacad-app")), Err(Manual::Folder));

    let mac = probe("macos", "/Applications/FundaCAD 2.app/Contents/MacOS/fundacad-app");
    assert_eq!(detect_from(&mac), Ok(Target::MacApp { bundle: PathBuf::from("/Applications/FundaCAD 2.app") }));
    assert_eq!(detect_from(&probe("macos", "/Users/a/bin/fundacad-app")), Err(Manual::Folder));
}

#[test]
fn platform_keys_never_match_fundacad_one() {
    let setup = Target::Setup { dir: PathBuf::new() };
    assert_eq!(platform_key(&setup, "windows", "x86_64"), "fc2-windows-x86_64-setup");
    let mac = Target::MacApp { bundle: PathBuf::new() };
    assert_eq!(platform_key(&mac, "macos", "aarch64"), "fc2-darwin-aarch64-app");
    let img = Target::AppImage { path: PathBuf::new() };
    assert_eq!(platform_key(&img, "linux", "x86_64"), "fc2-linux-x86_64-appimage");
}

#[test]
fn a_download_name_stays_in_its_folder() {
    assert_eq!(file_name("https://x/r/fundacad-2-setup.exe?x=1"), "fundacad-2-setup.exe");
    assert_eq!(file_name("https://x/../../evil"), "evil");
    assert_eq!(file_name("https://x/..%2F..%2Fa b.exe"), "2F..2Fab.exe");
    assert_eq!(file_name("https://x/"), "fundacad-update");
    assert_eq!(file_name("https://x/..."), "fundacad-update");
}

#[test]
fn only_a_signed_download_is_kept() {
    let sk = SigningKey::from_bytes(&[3; 32]);
    let key = test_key(&sk);
    let payload = b"new fundacad".to_vec();
    let mut net = FakeNet::default();
    net.files.insert("https://x/good.exe".into(), payload.clone());
    net.files.insert("https://x/bad.exe".into(), b"tampered".to_vec());
    let dir = scratch("fetch");
    let sig = sign(&sk, &payload, true);

    let good = Asset { url: "https://x/good.exe".into(), signature: sig.clone() };
    let got = fetch_verified(&net, &good, &key, &dir, &mut |_, _| {}).unwrap();
    assert_eq!(std::fs::read(&got).unwrap(), payload);

    let bad = Asset { url: "https://x/bad.exe".into(), signature: sig };
    assert!(matches!(fetch_verified(&net, &bad, &key, &dir, &mut |_, _| {}), Err(Fail::Unverified(_))));
    assert!(!dir.join("bad.exe").exists() && !dir.join("bad.part").exists());

    let gone = Asset { url: "https://x/gone.exe".into(), signature: "x".into() };
    assert!(matches!(fetch_verified(&net, &gone, &key, &dir, &mut |_, _| {}), Err(Fail::Download(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_one_file_install_is_swapped_and_the_old_kept_aside() {
    let dir = scratch("swap");
    let exe = dir.join("fundacad.exe");
    std::fs::write(&exe, b"old").unwrap();
    let new = dir.join("download.bin");
    std::fs::write(&new, b"new").unwrap();
    let start = apply(&Target::Portable { exe: exe.clone() }, &new).unwrap();
    assert_eq!(start, exe);
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    assert_eq!(std::fs::read(dir.join("fundacad.exe.old")).unwrap(), b"old");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_installer_that_fails_puts_the_programs_back() {
    let dir = scratch("setup");
    std::fs::write(dir.join("fundacad-app.exe"), b"app").unwrap();
    std::fs::write(dir.join("fundacad-engine.exe"), b"engine").unwrap();
    let missing = dir.join("no-such-setup.exe");
    assert!(apply(&Target::Setup { dir: dir.clone() }, &missing).is_err());
    assert_eq!(std::fs::read(dir.join("fundacad-app.exe")).unwrap(), b"app");
    assert_eq!(std::fs::read(dir.join("fundacad-engine.exe")).unwrap(), b"engine");
    assert!(!dir.join("fundacad-app.exe.old").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
