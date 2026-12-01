// The example keys and date from Onshape's API key page, which publishes no expected signature, so the answers were
// computed with the reference client's algorithm and checked with openssl (FundaCAD 1's onshapeSign.test.ts).

use super::*;

const DATE: &str = "Mon, 11 Apr 2016 20:08:56 GMT";
const NONCE: &str = "0123456789abcdefghijklm";

fn keys() -> Keys {
    Keys {
        access: "abcdefghi0123456789jkl".into(), // gitleaks:allow, the example key from Onshape's API key page
        secret: "abcdefghijklmnopqrstuvwxzy0123456789abcdefghijkl".into(), // gitleaks:allow, Onshape's example secret
    }
}

fn auth(method: &str, url: &str, ct: &str) -> String {
    let h = sign(method, url, ct, &keys(), DATE, NONCE);
    h.into_iter().find(|(k, _)| k == "Authorization").unwrap().1
}

#[test]
fn matches_the_reference_signature_for_a_get_with_no_query() {
    let h =
        sign("GET", "https://cad.onshape.com/api/v10/translations/5d6f9ec8a6a7ce1a1e2a0b34", "", &keys(), DATE, NONCE);
    let get = |k: &str| h.iter().find(|(n, _)| n == k).unwrap().1.clone();
    assert_eq!(
        get("Authorization"),
        "On abcdefghi0123456789jkl:HmacSHA256:T/HvilblhstL8GD7dro5Ue8xkh3j0U0eSaGAE3nS5h0="
    );
    assert_eq!(get("Date"), DATE);
    assert_eq!(get("On-Nonce"), NONCE);
}

#[test]
fn signs_the_query_in_the_order_it_is_sent() {
    let url = "https://cad.onshape.com/api/v10/documents/d/e60c4803eaf2ac8be492c18e/elements?elementType=PARTSTUDIO&withThumbnails=false";
    assert!(auth("GET", url, "").ends_with(":RwaFUah9VwB6fTgecMp7QKqWTXkWk130GqWbY/LdFIo="));
}

#[test]
fn signs_a_post_with_its_content_type() {
    let url = "https://cad.onshape.com/api/v10/partstudios/d/e60c4803eaf2ac8be492c18e/w/d2558da712764516cc9fec62/e/6bed6b43463f6a46a37b4a22/export/step";
    assert!(auth("POST", url, "application/json").ends_with(":ENjN7s5E76HVGOUXzMHMsWgBjvisN23aSNDLmUtshdk="));
}

#[test]
fn makes_a_fresh_25_character_nonce_and_an_rfc_1123_date() {
    let (a, b) = (make_nonce(), make_nonce());
    assert_eq!(a.len(), 25);
    assert!(a.bytes().all(|c| c.is_ascii_alphanumeric()));
    assert_ne!(a, b);
    let d = now_date();
    assert!(d.ends_with(" GMT") && d.len() == DATE.len(), "{d}");
}
