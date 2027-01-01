//! Update signatures: minisign, as FundaCAD 1's Tauri updater checked them, with the same public key. A feed entry's
//! `signature` is the base64 of the whole `.sig` file `tauri signer sign` writes.

#[cfg(test)]
#[path = "update_sig_tests.rs"]
pub(crate) mod tests;

use std::io::Read;

use base64::Engine as _;
use blake2::{Blake2b512, Digest};

/// FundaCAD 1's plugins.updater.pubkey from src-tauri/tauri.conf.json, key id 57D9422B3DE4A056. CI holds the matching
/// TAURI_SIGNING_PRIVATE_KEY.
pub const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU3RDk0MjJCM0RFNEEwNTYKUldSV29PUTlLMExaVjM3c0FYekkwZlhkckhrdkFlOTczbzV6N0s2VzJOcU5PZjlkdytQbEZpaHAK";

const TRUSTED: &str = "trusted comment: ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey {
    id: [u8; 8],
    key: [u8; 32],
}

struct Signature {
    id: [u8; 8],
    sig: [u8; 64],
    trusted: String,
    global: [u8; 64],
}

fn b64(s: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|_| "it is not base64".to_string())
}

/// The second line of a minisign file, the first being its untrusted comment. `wrapped` is base64 of the file itself.
fn file_lines(wrapped: &str) -> Result<Vec<String>, String> {
    let text = String::from_utf8(b64(wrapped)?).map_err(|_| "it is not text".to_string())?;
    Ok(text.lines().map(str::to_string).collect())
}

pub fn parse_key(wrapped: &str) -> Result<PublicKey, String> {
    let lines = file_lines(wrapped)?;
    let raw = b64(lines.get(1).ok_or("the key has no key line")?)?;
    if raw.len() != 42 || &raw[..2] != b"Ed" {
        return Err("the key is not a minisign ed25519 key".into());
    }
    Ok(PublicKey { id: raw[2..10].try_into().unwrap(), key: raw[10..].try_into().unwrap() })
}

fn parse_sig(wrapped: &str) -> Result<Signature, String> {
    let lines = file_lines(wrapped).map_err(|e| format!("the signature: {e}"))?;
    let raw = b64(lines.get(1).ok_or("the signature has no signature line")?)?;
    if raw.len() != 74 {
        return Err("the signature has the wrong size".into());
    }
    // Note: the legacy unhashed "Ed" form would have to hold the whole installer in memory, and Tauri never writes it.
    if &raw[..2] != b"ED" {
        return Err("the signature is not a prehashed ed25519 one".into());
    }
    let trusted =
        lines.get(2).and_then(|l| l.strip_prefix(TRUSTED)).ok_or("the signature has no trusted comment")?.to_string();
    let global = b64(lines.get(3).ok_or("the signature has no global signature")?)?;
    Ok(Signature {
        id: raw[2..10].try_into().unwrap(),
        sig: raw[10..].try_into().unwrap(),
        trusted,
        global: global.try_into().map_err(|_| "the global signature has the wrong size".to_string())?,
    })
}

/// What the signed file must say about itself in its trusted comment: Tauri writes `timestamp:..\tfile:<name>`.
pub struct Expect<'a> {
    pub file: &'a str,
    pub version: &'a str,
}

/// A signature lifted from another release must not pass for this one, so the comment the key vouches for has to
/// name this file, and this version when it carries one.
fn check_comment(trusted: &str, expect: &Expect) -> Result<(), String> {
    let field = |name: &str| trusted.split('\t').find_map(|f| f.trim().strip_prefix(name)).map(str::trim);
    if field("file:") != Some(expect.file) {
        return Err(format!("it was signed for another file than {}", expect.file));
    }
    match field("version:") {
        Some(v) if v.trim_start_matches('v') != expect.version.trim_start_matches('v') => {
            Err(format!("it was signed for version {v}"))
        }
        _ => Ok(()),
    }
}

/// Checks `data` against `signature` (base64 of a `.sig` file), streaming it through BLAKE2b.
pub fn verify(key: &PublicKey, signature: &str, expect: &Expect, data: &mut dyn Read) -> Result<(), String> {
    let s = parse_sig(signature)?;
    if s.id != key.id {
        return Err("it was signed with another key".into());
    }
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&key.key).map_err(|e| e.to_string())?;
    let mut h = Blake2b512::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = data.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let mismatch = || "its signature does not match".to_string();
    vk.verify_strict(&h.finalize(), &ed25519_dalek::Signature::from_bytes(&s.sig)).map_err(|_| mismatch())?;
    let mut global = s.sig.to_vec();
    global.extend_from_slice(s.trusted.as_bytes());
    vk.verify_strict(&global, &ed25519_dalek::Signature::from_bytes(&s.global)).map_err(|_| mismatch())?;
    check_comment(&s.trusted, expect)
}

pub fn shipped() -> PublicKey {
    parse_key(PUBLIC_KEY).expect("the shipped update key parses")
}

pub fn verify_file(key: &PublicKey, signature: &str, expect: &Expect, path: &std::path::Path) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    verify(key, signature, expect, &mut f)
}
