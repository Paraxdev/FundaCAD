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

const WASM: &[u8] = b"\0asm\x01\0\0\0";

fn manifest(id: &str, version: &str) -> String {
    json!({"format": 1, "hostApi": "1.0", "id": id, "name": "Knurl", "version": version, "summary": "Knurled faces",
           "grants": ["document.read", "geometry.build"], "featureTypes": ["knurl"], "geometryWasm": "geometry.wasm"})
    .to_string()
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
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
    assert!(ok(&base("1", "1.5")).is_err());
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
    let c = inspect(&file, &root).unwrap();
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
    let u = inspect(&file2, &root).unwrap();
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
    assert!(inspect(&bad, &root).unwrap_err().contains("signature"));
    let good = write(&dir, "good.fplugin", &signed(&files, 7, false));
    let c = inspect(&good, &root).unwrap();
    assert!(matches!(&c.trust, Trust::NewKey { signer, .. } if signer == "Acme"));
    install(&c).unwrap();
    let again = inspect(&good, &root).unwrap();
    assert!(matches!(&again.trust, Trust::Known { .. }));
    discard(&again);
    let other = write(&dir, "other.fplugin", &signed(&files, 9, false));
    assert!(inspect(&other, &root).is_err());
    let unsigned = write(&dir, "plain.fplugin", &zip_of(&files));
    assert!(inspect(&unsigned, &root).is_err(), "dropping the signature is a change of hands too");
}
