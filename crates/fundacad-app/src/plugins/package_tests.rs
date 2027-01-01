use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use ed25519_dalek::Signer as _;
use serde_json::json;

use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("funda-pkg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(in crate::plugins) const WASM: &[u8] = b"\0asm\x01\0\0\0";

pub(in crate::plugins) fn manifest(id: &str, version: &str) -> String {
    json!({"format": 1, "hostApi": "1.0", "id": id, "name": "Knurl", "version": version, "summary": "Knurled faces",
           "grants": ["document.read", "geometry.build"], "featureTypes": ["knurl"], "geometryWasm": "geometry.wasm"})
    .to_string()
}

pub(in crate::plugins) fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    zip_with(files, zip::CompressionMethod::Stored)
}

fn zip_with(files: &[(&str, &[u8])], method: zip::CompressionMethod) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(method);
    for (name, data) in files {
        w.start_file(*name, opts).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn signed(files: &[(&str, &[u8])], seed: u8, tamper: bool) -> Vec<u8> {
    let entries: BTreeMap<String, Vec<u8>> = files.iter().map(|(n, d)| (n.to_string(), d.to_vec())).collect();
    let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
    let mut d = digest(&entries);
    if tamper {
        d[0] ^= 1;
    }
    let b = base64::engine::general_purpose::STANDARD;
    let sig = json!({"alg": "ed25519", "publicKey": b.encode(key.verifying_key().to_bytes()),
                     "signature": b.encode(key.sign(&d).to_bytes()), "signer": "Acme"})
    .to_string();
    let mut all: Vec<(&str, &[u8])> = files.to_vec();
    all.push(("signature.json", sig.as_bytes()));
    zip_of(&all)
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn the_digest_ignores_order_and_the_signature() {
    let a: BTreeMap<String, Vec<u8>> =
        [("b".to_owned(), b"2".to_vec()), ("a".to_owned(), b"1".to_vec())].into_iter().collect();
    let mut b = a.clone();
    b.insert("signature.json".into(), b"{}".to_vec());
    assert_eq!(digest(&a), digest(&b));
    b.insert("a".into(), b"x".to_vec());
    assert_ne!(digest(&a), digest(&b));
    assert_eq!(short_digest("0123456789abcdef0123"), "0123 4567 89ab cdef");
}

#[test]
fn an_unsafe_entry_is_refused() {
    for bad in ["../x", "a/../../x", "/abs", "C:/x", "a\\b", "a//b", "./a"] {
        let z = zip_of(&[(bad, b"1")]);
        assert!(read_entries(&z).is_err(), "{bad}");
    }
    assert!(read_entries(b"not a zip").is_err());
    crate::i18n::speak("de");
    assert_eq!(read_entries(b"not a zip").unwrap_err(), "es ist kein Plug-in-Paket");
    assert_eq!(read_entries(&zip_of(&[("../x", b"1")])).unwrap_err(), "\"../x\" ist kein sicherer Pfad");
}

#[test]
fn a_manifest_needs_the_format_and_a_host_api_this_build_offers() {
    let ok = |m: &str| check_manifest(&[("manifest.json".to_owned(), m.as_bytes().to_vec())].into_iter().collect());
    let base = |f: &str, api: &str| {
        format!(r#"{{"format":{f},"hostApi":"{api}","id":"A.B","name":"x","version":"1","grants":[]}}"#)
    };
    assert_eq!(ok(&base("1", "1.0")).unwrap().kind, "package");
    assert!(ok(&base("1", "1")).is_ok());
    assert!(ok(&base("2", "1.0")).is_err());
    assert!(ok(&base("1", "2.0")).is_err());
    assert!(ok(&base("1", "1.8")).is_err());
    assert!(ok(r#"{"hostApi":"1.0","id":"A.B","name":"x","version":"1","kind":"panel","grants":[]}"#).is_err());
    let missing = manifest("A.B", "1");
    assert!(ok(&missing).unwrap_err().contains("geometry.wasm"));
}

#[test]
fn install_writes_the_consent_and_the_engine_finds_it_then_uninstall_removes_it() {
    let dir = temp("roundtrip");
    let root = dir.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    let m = manifest("Acme.Knurl", "1.0.0");
    let file =
        write(&dir, "Acme.Knurl-1.0.0.fplugin", &zip_of(&[("manifest.json", m.as_bytes()), ("geometry.wasm", WASM)]));
    let c = inspect(&file, &root, &[]).unwrap();
    assert_eq!(c.trust, Trust::Unsigned);
    assert!(c.staging.join("geometry.wasm").is_file());
    let roots = [super::super::Root { dir: root.clone(), records: true }];
    assert!(super::super::discover(&roots, &[]).is_empty(), "staging is not a plugin");
    let to = install(&c).unwrap();
    assert!(!c.staging.exists());
    let found = super::super::discover(&roots, &[]);
    assert_eq!(found.len(), 1);
    assert!(found[0].runs());
    let rec: serde_json::Value = serde_json::from_slice(&std::fs::read(to.join("installed.json")).unwrap()).unwrap();
    assert_eq!(rec["consented"]["grants"], json!(["document.read", "geometry.build"]));
    assert_eq!(rec["digest"].as_str().unwrap(), c.digest);

    let file2 = write(
        &dir,
        "u.fplugin",
        &zip_of(&[("manifest.json", manifest("Acme.Knurl", "1.1.0").as_bytes()), ("geometry.wasm", WASM)]),
    );
    let u = inspect(&file2, &root, &[]).unwrap();
    assert_eq!(u.replaces.as_deref(), Some("1.0.0"));
    install(&u).unwrap();
    assert_eq!(super::super::discover(&roots, &[])[0].manifest.version, "1.1.0");

    uninstall(&to).unwrap();
    assert!(super::super::discover(&roots, &[]).is_empty());
    assert!(uninstall(&dir).is_err(), "a folder without a record is never deleted");
}

#[test]
fn a_signature_is_checked_and_a_new_key_cannot_take_over() {
    let dir = temp("signed");
    let root = dir.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    let m = manifest("Acme.Knurl", "1.0.0");
    let files: [(&str, &[u8]); 2] = [("manifest.json", m.as_bytes()), ("geometry.wasm", WASM)];
    let bad = write(&dir, "bad.fplugin", &signed(&files, 7, true));
    assert!(inspect(&bad, &root, &[]).unwrap_err().contains("signature"));
    let good = write(&dir, "good.fplugin", &signed(&files, 7, false));
    let c = inspect(&good, &root, &[]).unwrap();
    assert!(matches!(&c.trust, Trust::NewKey { .. }));
    assert_eq!(c.signer.as_deref(), Some("Acme"), "kept for the record, never shown");
    install(&c).unwrap();
    let again = inspect(&good, &root, &[]).unwrap();
    assert!(matches!(&again.trust, Trust::Known { .. }));
    discard(&again);
    let other = write(&dir, "other.fplugin", &signed(&files, 9, false));
    assert!(inspect(&other, &root, &[]).is_err());
    let unsigned = write(&dir, "plain.fplugin", &zip_of(&files));
    assert!(inspect(&unsigned, &root, &[]).is_err(), "dropping the signature is a change of hands too");
}

/// Rewrites the uncompressed size every header declares, as a zip bomb does.
fn declare(mut z: Vec<u8>, size: u32) -> Vec<u8> {
    for (sig, at) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
        let i = z.windows(4).position(|w| w == sig).unwrap();
        z[i + at..i + at + 4].copy_from_slice(&size.to_le_bytes());
    }
    z
}

#[test]
fn the_sizes_a_zip_declares_are_not_trusted() {
    let big = vec![0u8; 4000];
    let honest = zip_with(&[("a", &big)], zip::CompressionMethod::Deflated);
    assert!(read_within(&honest, 8000).is_ok());
    assert!(read_within(&declare(honest.clone(), 10), 8000).is_err(), "it unpacks past what it declares");
    assert!(read_within(&honest, 1000).is_err(), "one entry over the limit");
    let three = zip_of(&[("a", &big[..400]), ("b", &big[..400]), ("c", &big[..400])]);
    assert!(read_within(&three, 1200).is_ok());
    assert!(read_within(&three, 1100).is_err(), "the total of what is read counts");
}

#[test]
fn names_windows_cannot_hold_or_that_collide_are_refused() {
    let deep = "a/".repeat(9) + "b";
    let long = "x".repeat(200);
    for bad in ["CON", "nul.txt", "a/Com1.wasm", "LPT9", "aux.", "a./b", "a /b", "a?b", "a\u{1}b", &deep, &long] {
        let z = zip_of(&[(bad, b"1")]);
        assert!(read_entries(&z).is_err(), "{bad}");
    }
    for ok in ["console.wasm", "com10", "lpt", "assets/icon.png", "a.b/c"] {
        assert!(read_entries(&zip_of(&[(ok, b"1")])).is_ok(), "{ok}");
    }
    let twice = zip_of(&[("manifest.json", b"{}"), ("Manifest.JSON", b"{}")]);
    assert!(read_entries(&twice).unwrap_err().contains("twice"));
    assert!(!manifest::id_ok("Con.Knurl") && !manifest::id_ok("Acme.LPT1") && !manifest::id_ok("nul"));
    assert!(manifest::id_ok("Acme.Console"));
}

fn package(dir: &Path, name: &str, id: &str, version: &str) -> PathBuf {
    write(dir, name, &zip_of(&[("manifest.json", manifest(id, version).as_bytes()), ("geometry.wasm", WASM)]))
}

#[test]
fn a_package_cannot_take_a_core_id_or_a_folder_placed_by_hand() {
    let dir = temp("takeover");
    let root = dir.join("plugins");
    std::fs::create_dir_all(root.join("Acme.Knurl")).unwrap();
    let file = package(&dir, "k.fplugin", "Acme.Knurl", "1.0.0");
    assert!(inspect(&file, &root, &[]).is_err(), "a folder without a record");
    assert!(inspect(&file, &root, &["acme.knurl".to_owned()]).is_err(), "a core id");
    std::fs::remove_dir_all(root.join("Acme.Knurl")).unwrap();
    let c = inspect(&file, &root, &[]).unwrap();
    std::fs::create_dir_all(root.join("acme.knurl")).unwrap();
    assert!(install(&c).is_err(), "placed by hand after the check");
    assert!(!c.staging.exists());
}

#[test]
fn a_package_that_declares_a_name_of_another_one_says_so_and_comes_after_it() {
    let dir = temp("taken");
    let root = dir.join("plugins");
    let roots = [super::super::Root { dir: root.clone(), records: true }];
    let read = |id: &str, version: &str| {
        let c = inspect(&package(&dir, "k.fplugin", id, version), &root, &[]).unwrap();
        let taken = taken(&c.manifest, &super::super::discover(&roots, &[]));
        Candidate { taken, ..c }
    };
    let dated = |to: &Path, at: u64| {
        let mut rec = record(to).unwrap();
        rec["installedAt"] = json!(at);
        std::fs::write(to.join(RECORD), rec.to_string()).unwrap();
    };
    std::fs::create_dir_all(&root).unwrap();
    let first = read("Zed.Knurl", "1.0.0");
    assert!(first.taken.is_empty());
    dated(&install(&first).unwrap(), 5);
    let second = read("Acme.Knurl", "1.0.0");
    assert_eq!(second.taken, [("Knurl".to_owned(), vec!["knurl".to_owned()])]);
    assert!(installed_at(&install(&second).unwrap()) > 5);
    let update = read("Zed.Knurl", "1.1.0");
    assert!(update.taken.is_empty(), "it had the name before");
    assert_eq!(installed_at(&install(&update).unwrap()), 5, "an update keeps its place");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_older_version_or_a_signature_on_an_unsigned_install_is_refused() {
    assert!(older("1.2.0", "1.10"));
    assert!(older("1.0.0-rc.1", "1.0.0"));
    assert!(older("1.0.0-rc.1", "1.0.0-rc.2"));
    assert!(!older("1.0", "1.0.0"));
    assert!(!older("2.0.0", "1.9.9"));
    let dir = temp("versions");
    let root = dir.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    install(&inspect(&package(&dir, "a.fplugin", "Acme.Knurl", "1.2.0"), &root, &[]).unwrap()).unwrap();
    assert!(inspect(&package(&dir, "b.fplugin", "Acme.Knurl", "1.1.9"), &root, &[]).is_err());
    discard(&inspect(&package(&dir, "c.fplugin", "Acme.Knurl", "1.2.0"), &root, &[]).unwrap());
    let m = manifest("Acme.Knurl", "1.3.0");
    let s = write(&dir, "s.fplugin", &signed(&[("manifest.json", m.as_bytes()), ("geometry.wasm", WASM)], 7, false));
    assert_eq!(inspect(&s, &root, &[]).unwrap_err(), crate::i18n::t("plugins.refuse.signedOverUnsigned"));
}

#[test]
fn install_refuses_staged_files_that_changed_after_the_consent() {
    let dir = temp("rehash");
    let root = dir.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    let c = inspect(&package(&dir, "a.fplugin", "Acme.Knurl", "1.0.0"), &root, &[]).unwrap();
    std::fs::write(c.staging.join("geometry.wasm"), b"\0asm evil").unwrap();
    assert!(install(&c).is_err());
    let c = inspect(&package(&dir, "a.fplugin", "Acme.Knurl", "1.0.0"), &root, &[]).unwrap();
    std::fs::write(c.staging.join("extra.wasm"), WASM).unwrap();
    assert!(install(&c).is_err());
    assert!(super::super::discover(&[super::super::Root { dir: root, records: true }], &[]).is_empty());
}

#[test]
fn a_long_signer_name_is_refused() {
    let m = manifest("Acme.Knurl", "1.0.0");
    let entries: BTreeMap<String, Vec<u8>> =
        [("manifest.json".to_owned(), m.into_bytes()), ("geometry.wasm".to_owned(), WASM.to_vec())]
            .into_iter()
            .collect();
    let key = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
    let d = digest(&entries);
    let b = base64::engine::general_purpose::STANDARD;
    let sig = |signer: &str| {
        let mut e = entries.clone();
        let v = json!({"alg": "ed25519", "publicKey": b.encode(key.verifying_key().to_bytes()),
                       "signature": b.encode(key.sign(&d).to_bytes()), "signer": signer});
        e.insert("signature.json".into(), v.to_string().into_bytes());
        check_signature(&e, &d)
    };
    assert!(sig("Acme").is_ok());
    assert!(sig(&"A".repeat(65)).is_err());
}

#[test]
fn sweep_clears_leftovers_and_restores_an_update_cut_short() {
    let dir = temp("sweep");
    for f in [".staging-ab", ".previous-Acme.Knurl", ".previous-Acme.Gone", "Acme.Knurl"] {
        std::fs::create_dir_all(dir.join(f)).unwrap();
    }
    sweep(&dir);
    let mut left: Vec<String> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["Acme.Gone", "Acme.Knurl"]);
}

#[test]
fn a_logic_component_that_does_not_load_is_refused_before_consent() {
    let m = json!({"format": 1, "hostApi": "1.0", "id": "Acme.Panel", "name": "Panel", "version": "1.0.0",
                   "summary": "A panel", "grants": [], "logic": "logic.wasm"})
    .to_string();
    let entries = |wasm: &[u8]| -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            ("manifest.json".to_string(), m.as_bytes().to_vec()),
            ("logic.wasm".to_string(), wasm.to_vec()),
        ])
    };
    assert!(check_manifest(&entries(WASM)).unwrap_err().contains("does not load"));
    assert_eq!(
        check_manifest(&entries(crate::plugins::logic::tests::probe())).unwrap().logic.as_deref(),
        Some("logic.wasm")
    );
}

#[test]
fn the_record_keeps_file_digests_and_a_changed_logic_is_refused() {
    let dir = temp("digests");
    let root = dir.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    let m = json!({"format": 1, "hostApi": "1.0", "id": "Acme.Panel", "name": "Panel", "version": "1.0.0",
                   "summary": "A panel", "grants": [], "logic": "logic.wasm"})
    .to_string();
    let probe = crate::plugins::logic::tests::probe();
    let file = write(&dir, "p.fplugin", &zip_of(&[("manifest.json", m.as_bytes()), ("logic.wasm", probe)]));
    let c = inspect(&file, &root, &[]).unwrap();
    let to = install(&c).unwrap();
    assert!(files_unchanged(&to, &c.manifest).is_ok());
    std::fs::write(to.join("logic.wasm"), [probe, b"x"].concat()).unwrap();
    assert!(files_unchanged(&to, &c.manifest).unwrap_err().contains("changed"));
    std::fs::write(to.join("installed.json"), "{}").unwrap();
    assert!(files_unchanged(&to, &c.manifest).is_err(), "a record without digests");
    assert!(logic_path_ok("bin/logic.wasm"));
    for bad in ["../logic.wasm", "/logic.wasm", "logic.txt", "nul.wasm"] {
        assert!(!logic_path_ok(bad), "{bad}");
    }
}

/// Builds plugins/FundaCAD.Texture/logic-rs for wasm32-wasip2 once per test run.
fn texture_logic() -> &'static [u8] {
    static WASM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    WASM.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Texture/logic-rs");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("target"))
            .join("texture-logic");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = std::process::Command::new(cargo)
            .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the texture logic builds (needs rustup target add wasm32-wasip2)");
        std::fs::read(target.join("wasm32-wasip2").join("release").join("texture_logic.wasm")).unwrap()
    })
}

/// plugins/FundaCAD.Texture packed as an .fplugin, its built logic.wasm in and a stand in for geometry.wasm.
fn texture_package(dir: &Path) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Texture");
    let read = |p: &str| std::fs::read(src.join(p)).unwrap();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("manifest.json".into(), read("manifest.json")),
        ("logic.wasm".into(), texture_logic().to_vec()),
        ("geometry.wasm".into(), WASM.to_vec()),
        ("ui/texture.json".into(), read("ui/texture.json")),
    ];
    for l in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        files.push((format!("locales/{l}.json"), read(&format!("locales/{l}.json"))));
    }
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    write(dir, "FundaCAD.Texture-2.1.0.fplugin", &zip_of(&refs))
}

#[test]
fn texture_installs_as_a_package_and_its_command_starts_the_texture_tool() {
    use super::super::logic::{Event, Logic, Setup};
    let dir = temp("texture");
    let root = dir.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    let c = inspect(&texture_package(&dir), &root, &[]).unwrap();
    assert_eq!(c.manifest.logic.as_deref(), Some("logic.wasm"));
    let to = install(&c).unwrap();
    let found = super::super::discover(&[super::super::Root { dir: root.clone(), records: true }], &[]);
    assert_eq!(found.len(), 1);
    assert!(found[0].runs() && !found[0].native);
    files_unchanged(&to, &found[0].manifest).unwrap();

    assert_eq!(found[0].manifest.feature_types, ["texture"]);
    let (tree, meta) =
        super::super::forms::parse(&std::fs::read_to_string(to.join("ui/texture.json")).unwrap()).unwrap();
    let strings = super::super::ui_tree::Strings::read(&to, "en");
    let form = super::super::forms::build("texture", tree, meta, strings).unwrap();
    assert_eq!(form.ty, "texture");
    assert!(form.nums.iter().any(|n| n.0 == "depth"));

    let setup = Setup {
        id: found[0].manifest.id.clone(),
        grants: found[0].manifest.grants.iter().cloned().collect(),
        assets: None,
        settings: None,
        broker: Box::new(super::super::logic::NoDocument),
        generators: Default::default(),
        hosts: Vec::new(),
        ledger: Default::default(),
    };
    let mut logic = Logic::load(&std::fs::read(to.join("logic.wasm")).unwrap(), setup).unwrap();
    logic.activate("en").unwrap();
    assert_eq!(logic.take_outbox().commands, [("texture".to_owned(), "tool.texture".to_owned())]);
    let id = super::super::command_id(&found[0].manifest.id, "texture");
    assert!(super::super::RAIL_TOOLS.contains(&id.as_str()), "its command stands in for the rail tool");
    logic.on_event(&Event::Command("texture".into())).unwrap();
    assert_eq!(logic.take_outbox().tools, ["texture"]);
    logic.on_event(&Event::Command("other".into())).unwrap();
    assert!(logic.take_outbox().tools.is_empty(), "another command starts nothing");
    uninstall(&to).unwrap();
}
