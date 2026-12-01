use std::cell::RefCell;

use super::super::fake::{json, redirect, Fake};
use super::*;

const API: &str = "https://cad.onshape.com/api/documents/abc";

fn keys() -> Keys {
    Keys { access: "test-access".into(), secret: "test-secret".into() }
}

fn run(fake: &Fake, slept: &RefCell<Vec<u64>>) -> Result<Value, Error> {
    let k = keys();
    let sleep = |ms: u64| {
        slept.borrow_mut().push(ms);
        Ok(())
    };
    Client { transport: fake, keys: &k, sleep: &sleep }.json("GET", API, None)
}

#[test]
fn a_request_is_signed_and_asks_for_json() {
    let fake = Fake::new(vec![json(200, "{\"a\":1}")]);
    assert_eq!(run(&fake, &RefCell::default()), Ok(serde_json::json!({"a": 1})));
    let sent = fake.sent.borrow();
    let h = &sent[0].headers;
    let get = |k: &str| h.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap();
    assert!(get("Authorization").starts_with("On test-access:HmacSHA256:"));
    assert!(!get("Authorization").contains("test-secret"));
    assert_eq!(get("Content-Type"), "application/json");
    assert!(get("Accept").starts_with("application/json"));
    assert_eq!(sent[0].timeout_ms, 60_000);
}

#[test]
fn a_redirect_is_signed_again_for_its_new_address() {
    let fake = Fake::new(vec![redirect(307, "https://acme.onshape.com/api/x?y=1"), json(200, "{}")]);
    assert!(run(&fake, &RefCell::default()).is_ok());
    assert_eq!(fake.urls(), vec![format!("GET {API}"), "GET https://acme.onshape.com/api/x?y=1".into()]);
    let sent = fake.sent.borrow();
    let auth = |i: usize| sent[i].headers.iter().find(|(n, _)| n == "Authorization").unwrap().1.clone();
    assert_ne!(auth(0), auth(1));
}

#[test]
fn a_relative_redirect_stays_on_its_host() {
    let fake = Fake::new(vec![redirect(308, "/api/other"), json(200, "{}")]);
    assert!(run(&fake, &RefCell::default()).is_ok());
    assert_eq!(fake.urls()[1], "GET https://cad.onshape.com/api/other");
}

#[test]
fn a_redirect_off_onshape_is_refused_before_anything_is_sent_there() {
    let fake = Fake::new(vec![redirect(307, "https://evil.example/steal")]);
    assert_eq!(run(&fake, &RefCell::default()), Err(Error::OffHost("evil.example".into())));
    assert_eq!(fake.sent.borrow().len(), 1);
}

#[test]
fn too_many_redirects_stop() {
    let hop = || redirect(307, API);
    let fake = Fake::new(vec![hop(), hop(), hop(), hop()]);
    assert_eq!(run(&fake, &RefCell::default()), Err(Error::Redirects));
    assert_eq!(fake.sent.borrow().len(), 4);
    let fake = Fake::new(vec![Ok(WebResponse { status: 307, ..Default::default() })]);
    assert_eq!(run(&fake, &RefCell::default()), Err(Error::Redirects));
}

#[test]
fn too_many_requests_waits_as_asked_then_gives_up() {
    let busy =
        |after: Option<&str>| Ok(WebResponse { status: 429, retry_after: after.map(Into::into), ..Default::default() });
    let slept = RefCell::default();
    let fake = Fake::new(vec![busy(Some("3")), busy(None), busy(Some("999")), json(200, "[]")]);
    assert!(run(&fake, &slept).is_ok());
    assert_eq!(*slept.borrow(), vec![3000, 2000, 60_000]);
    let fake = Fake::new((0..6).map(|_| busy(None)).collect());
    assert_eq!(run(&fake, &RefCell::default()), Err(Error::RateLimited));
}

#[test]
fn statuses_read_as_their_errors() {
    for (status, want) in [(401, Error::KeysRefused), (403, Error::KeysRefused), (404, Error::NotFound)] {
        assert_eq!(run(&Fake::new(vec![json(status, "")]), &RefCell::default()), Err(want));
    }
    let r = run(&Fake::new(vec![json(500, "{\"message\":\"broken\"}")]), &RefCell::default());
    assert_eq!(r, Err(Error::Status(500, "broken".into())));
    assert_eq!(run(&Fake::new(vec![json(200, "<html>")]), &RefCell::default()), Err(Error::NotJson));
    assert_eq!(run(&Fake::new(vec![Err("down".into())]), &RefCell::default()), Err(Error::Transport("down".into())));
}

#[test]
fn a_cancelled_wait_ends_the_request() {
    let k = keys();
    let fake = Fake::new(vec![Ok(WebResponse { status: 429, ..Default::default() })]);
    let sleep = |_| Err(Error::Cancelled);
    let r = Client { transport: &fake, keys: &k, sleep: &sleep }.json("GET", API, None);
    assert_eq!(r, Err(Error::Cancelled));
}

#[test]
fn keys_never_show_in_debug_output() {
    assert_eq!(format!("{:?}", keys()), "Keys(..)");
}

#[test]
fn locations_join_as_a_browser_joins_them() {
    let base = "https://cad.onshape.com/api/a/b?q=1";
    assert_eq!(join_location(base, "https://x.onshape.com/y"), "https://x.onshape.com/y");
    assert_eq!(join_location(base, "/z"), "https://cad.onshape.com/z");
    assert_eq!(join_location(base, "c"), "https://cad.onshape.com/api/a/c");
    assert_eq!(join_location(base, "//evil.example/p"), "https://evil.example/p");
    assert_eq!(host_of("https://cad.onshape.com/api"), "cad.onshape.com");
}

#[test]
fn a_request_never_prints_its_authorization() {
    let req = WebRequest {
        url: "https://cad.onshape.com/api/x".into(),
        headers: vec![("Authorization".into(), "On not-a-real-key:HmacSHA256:sig".into())],
        ..Default::default()
    };
    let shown = format!("{req:?}");
    assert!(!shown.contains("not-a-real-key"), "{shown}");
    assert!(shown.contains("cad.onshape.com"));
}
