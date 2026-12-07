use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};

use super::*;

const ID: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

fn wrap(text: String) -> String {
    STANDARD.encode(text)
}

pub(crate) fn test_key(sk: &SigningKey) -> PublicKey {
    let mut raw = b"Ed".to_vec();
    raw.extend_from_slice(&ID);
    raw.extend_from_slice(sk.verifying_key().as_bytes());
    parse_key(&wrap(format!("untrusted comment: minisign public key\n{}\n", STANDARD.encode(raw)))).unwrap()
}

/// A Tauri style signature of `data` made as file `file`.
pub(crate) fn sign(sk: &SigningKey, data: &[u8], file: &str) -> String {
    sign_with(sk, data, true, &format!("timestamp:1700000000\tfile:{file}"))
}

fn sign_with(sk: &SigningKey, data: &[u8], prehashed: bool, trusted: &str) -> String {
    let message = if prehashed { Blake2b512::digest(data).to_vec() } else { data.to_vec() };
    let sig = sk.sign(&message).to_bytes();
    let mut raw = if prehashed { b"ED".to_vec() } else { b"Ed".to_vec() };
    raw.extend_from_slice(&ID);
    raw.extend_from_slice(&sig);
    let mut global = sig.to_vec();
    global.extend_from_slice(trusted.as_bytes());
    let global = sk.sign(&global).to_bytes();
    wrap(format!(
        "untrusted comment: signature from tauri secret key\n{}\ntrusted comment: {trusted}\n{}\n",
        STANDARD.encode(raw),
        STANDARD.encode(global)
    ))
}

#[test]
fn the_shipped_key_is_fundacad_ones() {
    let key = parse_key(PUBLIC_KEY).unwrap();
    // minisign prints the id as a little endian number.
    assert_eq!(u64::from_le_bytes(key.id), 0x57D9_422B_3DE4_A056);
}

const SETUP: Expect = Expect { file: "fundacad-setup.exe", version: "2.1.0" };

#[test]
fn a_good_signature_passes() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let data = b"the installer bytes".repeat(5000);
    let sig = sign(&sk, &data, "fundacad-setup.exe");
    assert_eq!(verify(&key, &sig, &SETUP, &mut data.as_slice()), Ok(()));
}

#[test]
fn the_legacy_unhashed_form_is_refused() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let sig = sign_with(&sk, b"good", false, "timestamp:1\tfile:fundacad-setup.exe");
    assert!(verify(&test_key(&sk), &sig, &SETUP, &mut b"good".as_slice()).is_err());
}

#[test]
fn a_signature_for_another_file_or_version_fails() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let other = sign(&sk, b"good", "fundacad-portable.exe");
    assert!(verify(&key, &other, &SETUP, &mut b"good".as_slice()).is_err());
    let old = sign_with(&sk, b"good", true, "timestamp:1\tfile:fundacad-setup.exe\tversion:2.0.0");
    assert!(verify(&key, &old, &SETUP, &mut b"good".as_slice()).is_err());
    let same = sign_with(&sk, b"good", true, "timestamp:1\tfile:fundacad-setup.exe\tversion:v2.1.0");
    assert_eq!(verify(&key, &same, &SETUP, &mut b"good".as_slice()), Ok(()));
}

#[test]
fn a_changed_file_or_another_key_fails() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let sig = sign(&sk, b"good", "fundacad-setup.exe");
    assert!(verify(&key, &sig, &SETUP, &mut b"evil".as_slice()).is_err());

    let other = SigningKey::from_bytes(&[9; 32]);
    let forged = sign(&other, b"good", "fundacad-setup.exe");
    assert!(verify(&key, &forged, &SETUP, &mut b"good".as_slice()).is_err());

    let shipped = parse_key(PUBLIC_KEY).unwrap();
    assert_eq!(verify(&shipped, &sig, &SETUP, &mut b"good".as_slice()), Err("it was signed with another key".into()));
}

#[test]
fn a_changed_trusted_comment_fails() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let sig = sign(&sk, b"good", "fundacad-setup.exe");
    let text = String::from_utf8(STANDARD.decode(&sig).unwrap()).unwrap().replace("1700000000", "1800000000");
    assert!(verify(&key, &wrap(text), &SETUP, &mut b"good".as_slice()).is_err());
}

#[test]
fn junk_is_refused_not_panicked_on() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    for junk in ["", "!!!", &wrap("one line".into()), &wrap("a\nAAAA\n".into())] {
        assert!(verify(&key, junk, &SETUP, &mut b"x".as_slice()).is_err(), "{junk}");
    }
}

/// `tauri signer sign` 2.13.0 with a throwaway key and an empty password, as CI signs, then packaging/fc2/update-feed.py.
const TAURI_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IENBRURGRjgzRjEwQTg4NkQKUldSdGlBcnhnLy90eWtnT1NONGxSSWczSVJIUVhJNkFwVEozclp4N2tyTnAxNlFjbkY3d0NndjcK";
const TAURI_FEED: &str = r#"{
  "version": "2.0.0-indev.7",
  "pub_date": "2026-12-07T16:48:28Z",
  "platforms": {
    "fc2-windows-x86_64-setup": {
      "signature": "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSdGlBcnhnLy90eW82QkNKYjFYRHIveXEvSEFJa1dsYTNFSnZzVFdCQXpoM0hPWmM5cXdxZDNqZzJCTXlQNlNUSFlYbHQ2aGtGR2MzT3R0NW5ScEtXN2VSSkhSdjMveXdrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2NjYyMDQ4CWZpbGU6ZnVuZGFjYWQtMi1leHBlcmltZW50YWwtd2luZG93cy14NjQtc2V0dXAuZXhlCkhaK1dIQlZyQ1JzN0M3TC94Yk0zRkZXd0dpZ1hNRUJoWW1ubGY3WitwTy9aR1ZRdFpsUTRUblhxOTJTaTA1T0pvNDk4THoxZnJROUhZYVhPc3NnQUNBPT0K",
      "url": "https://github.com/Paraxdev/fundacad/releases/download/v2-experimental/fundacad-2-experimental-windows-x64-setup.exe"
    }
  }
}"#;

#[test]
fn the_ci_feed_and_tauri_signature_pass() {
    use super::super::update::{judge, Channel, Outcome};
    let platform = Some("fc2-windows-x86_64-setup");
    let Outcome::Newer(r) = judge("2.0.0-indev.6", Channel::Develop, platform, Some(200), TAURI_FEED, "") else {
        panic!("indev.7 is newer than indev.6");
    };
    let asset = r.asset.expect("the feed has this platform");
    let expect = super::super::update_install::expect(&asset, &r.version);
    let key = parse_key(TAURI_KEY).unwrap();
    let data = b"hello fundacad 2 update\n";
    assert_eq!(verify(&key, &asset.signature, &expect, &mut data.as_slice()), Ok(()));
    assert!(verify(&key, &asset.signature, &expect, &mut b"hello fundacad 2 updatf\n".as_slice()).is_err());
    let elsewhere = Expect { file: "fundacad-2-experimental-windows-x64-portable.exe", version: &r.version };
    assert!(verify(&key, &asset.signature, &elsewhere, &mut data.as_slice()).is_err());
}
