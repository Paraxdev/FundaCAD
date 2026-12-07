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

pub(crate) fn sign(sk: &SigningKey, data: &[u8], prehashed: bool) -> String {
    let message = if prehashed { Blake2b512::digest(data).to_vec() } else { data.to_vec() };
    let sig = sk.sign(&message).to_bytes();
    let mut raw = if prehashed { b"ED".to_vec() } else { b"Ed".to_vec() };
    raw.extend_from_slice(&ID);
    raw.extend_from_slice(&sig);
    let trusted = "timestamp:1700000000\tfile:fundacad-setup.exe";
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

#[test]
fn a_good_signature_passes_both_ways() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let data = b"the installer bytes".repeat(5000);
    for prehashed in [true, false] {
        let sig = sign(&sk, &data, prehashed);
        assert_eq!(verify(&key, &sig, &mut data.as_slice()), Ok(()), "prehashed {prehashed}");
    }
}

#[test]
fn a_changed_file_or_another_key_fails() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let sig = sign(&sk, b"good", true);
    assert!(verify(&key, &sig, &mut b"evil".as_slice()).is_err());

    let other = SigningKey::from_bytes(&[9; 32]);
    let forged = sign(&other, b"good", true);
    assert!(verify(&key, &forged, &mut b"good".as_slice()).is_err());

    let shipped = parse_key(PUBLIC_KEY).unwrap();
    assert_eq!(verify(&shipped, &sig, &mut b"good".as_slice()), Err("it was signed with another key".into()));
}

#[test]
fn a_changed_trusted_comment_fails() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    let sig = sign(&sk, b"good", true);
    let text = String::from_utf8(STANDARD.decode(&sig).unwrap()).unwrap().replace("1700000000", "1800000000");
    assert!(verify(&key, &wrap(text), &mut b"good".as_slice()).is_err());
}

#[test]
fn junk_is_refused_not_panicked_on() {
    let sk = SigningKey::from_bytes(&[7; 32]);
    let key = test_key(&sk);
    for junk in ["", "!!!", &wrap("one line".into()), &wrap("a\nAAAA\n".into())] {
        assert!(verify(&key, junk, &mut b"x".as_slice()).is_err(), "{junk}");
    }
}
