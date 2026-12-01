//! Onshape's API key signature as its reference client builds it: HMAC-SHA256 over method, nonce, date, content type,
//! path and query, one per line with a trailing newline, all lowercased except the secret.

#[cfg(test)]
#[path = "sign_tests.rs"]
mod tests;

use base64::Engine as _;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::client::Keys;

const NONCE_CHARS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn make_nonce() -> String {
    let mut bytes = [0u8; 25];
    getrandom::fill(&mut bytes).expect("the system's random source");
    bytes.iter().map(|b| NONCE_CHARS[*b as usize % NONCE_CHARS.len()] as char).collect()
}

pub fn now_date() -> String {
    httpdate::fmt_http_date(std::time::SystemTime::now())
}

/// The path and the query without its `?`, of an absolute URL.
pub fn path_and_query(url: &str) -> (&str, &str) {
    let rest = url.find("://").map_or(url, |i| &url[i + 3..]);
    let rest = rest.find('/').map_or("/", |i| &rest[i..]);
    let rest = rest.split('#').next().unwrap_or_default();
    match rest.split_once('?') {
        Some((p, q)) => (p, q),
        None => (rest, ""),
    }
}

/// The headers of one signed request: Date, On-Nonce, Content-Type and Authorization.
pub fn sign(
    method: &str,
    url: &str,
    content_type: &str,
    keys: &Keys,
    date: &str,
    nonce: &str,
) -> Vec<(String, String)> {
    let (path, query) = path_and_query(url);
    let text = [method, nonce, date, content_type, path, query, ""].join("\n").to_lowercase();
    let mut mac = Hmac::<Sha256>::new_from_slice(keys.secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(text.as_bytes());
    let sig = base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes());
    vec![
        ("Date".into(), date.into()),
        ("On-Nonce".into(), nonce.into()),
        ("Content-Type".into(), content_type.into()),
        ("Authorization".into(), format!("On {}:HmacSHA256:{sig}", keys.access)),
    ]
}
