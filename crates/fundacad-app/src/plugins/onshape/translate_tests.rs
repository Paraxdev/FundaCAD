use std::cell::{Cell, RefCell};

use serde_json::json;

use super::super::client::{Keys, WebResponse};
use super::super::fake::{json as reply, Fake};
use super::*;

const D: &str = "e60c4803eaf2ac8be492c18e";
const W: &str = "d2558da712764516cc9fec62";
const E: &str = "6bed6b43463f6a46a37b4a22";
const B: &str = "https://cad.onshape.com";

fn keys() -> Keys {
    Keys { access: "a".into(), secret: "s".into() }
}

fn with_client<R>(fake: &Fake, f: impl FnOnce(&Client) -> R) -> R {
    let k = keys();
    let sleep = |_| Ok(());
    f(&Client { transport: fake, keys: &k, sleep: &sleep })
}

fn link(wvm: bool, eid: bool) -> Link {
    Link { base: B.into(), did: D.into(), wvm: wvm.then(|| (Wvm::W, W.to_string())), eid: eid.then(|| E.to_string()) }
}

fn elements() -> String {
    json!([
        { "id": E, "name": "Bracket", "elementType": "PARTSTUDIO" },
        { "id": "aaaaaaaaaaaaaaaaaaaaaaaa", "name": "Arm", "elementType": "ASSEMBLY" },
        { "id": "bbbbbbbbbbbbbbbbbbbbbbbb", "name": "Notes", "elementType": "BLOB" },
        { "id": "cccccccccccccccccccccccc", "name": "Base", "elementType": "PARTSTUDIO" },
    ])
    .to_string()
}

#[test]
fn a_part_studio_link_names_only_that_studio() {
    let fake = Fake::new(vec![reply(200, &elements())]);
    let got = with_client(&fake, |c| studios_of(c, &link(true, true))).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "Bracket");
    assert_eq!(got[0].link(), link(true, true));
    assert_eq!(fake.urls(), vec![format!("GET {B}/api/documents/d/{D}/w/{W}/elements")]);
}

#[test]
fn a_document_link_reads_its_default_workspace_and_every_studio() {
    let doc = json!({ "defaultWorkspace": { "id": W } }).to_string();
    let fake = Fake::new(vec![reply(200, &doc), reply(200, &elements())]);
    let got = with_client(&fake, |c| studios_of(c, &link(false, false))).unwrap();
    assert_eq!(got.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Bracket", "Base"]);
    assert_eq!(fake.urls()[0], format!("GET {B}/api/documents/{D}"));
    let fake = Fake::new(vec![reply(200, "{}")]);
    assert_eq!(with_client(&fake, |c| studios_of(c, &link(false, false))), Err(Error::NoWorkspace));
}

#[test]
fn an_assembly_another_tab_or_no_studio_is_refused() {
    let one = |id: &str| {
        let mut l = link(true, true);
        l.eid = Some(id.into());
        let fake = Fake::new(vec![reply(200, &elements())]);
        with_client(&fake, |c| studios_of(c, &l))
    };
    assert_eq!(one("aaaaaaaaaaaaaaaaaaaaaaaa"), Err(Error::Assembly("Arm".into())));
    assert_eq!(one("bbbbbbbbbbbbbbbbbbbbbbbb"), Err(Error::NotStudio("Notes".into())));
    assert_eq!(one("dddddddddddddddddddddddd"), Err(Error::TabGone));
    let fake = Fake::new(vec![reply(200, "[]")]);
    assert_eq!(with_client(&fake, |c| studios_of(c, &link(true, false))), Err(Error::NoStudio));
}

fn poll(states: Vec<serde_json::Value>, timeout: u64) -> (Result<String, Error>, Vec<u64>) {
    let mut rest: std::collections::VecDeque<_> = states.into();
    let first = rest.pop_front().unwrap();
    let rest = RefCell::new(rest);
    let slept = RefCell::new(Vec::new());
    let clock = Cell::new(0u64);
    let get =
        |_: &str| Ok(rest.borrow_mut().pop_front().unwrap_or_else(|| json!({ "id": "t", "requestState": "ACTIVE" })));
    let sleep = |ms: u64| {
        slept.borrow_mut().push(ms);
        clock.set(clock.get() + ms);
        Ok(())
    };
    let now = || clock.get();
    let r = poll_translation(&get, first, &sleep, &now, timeout);
    (r, slept.into_inner())
}

#[test]
fn a_translation_is_polled_slower_and_slower_until_done() {
    let active = json!({ "id": "t", "requestState": "ACTIVE" });
    let done = json!({ "id": "t", "requestState": "DONE", "resultExternalDataIds": ["x1"] });
    let states = vec![active.clone(), active.clone(), active.clone(), active.clone(), active, done];
    let (r, slept) = poll(states, POLL_TIMEOUT_MS);
    assert_eq!(r, Ok("x1".into()));
    assert_eq!(slept, vec![1000, 2000, 3000, 5000, 5000]);
}

#[test]
fn a_failed_empty_or_slow_translation_says_so() {
    let failed = json!({ "id": "t", "requestState": "FAILED", "failureReason": "bad geometry" });
    assert_eq!(poll(vec![failed], 1000).0, Err(Error::ExportFailed("bad geometry".into())));
    let empty = json!({ "id": "t", "requestState": "DONE" });
    assert_eq!(poll(vec![empty], 1000).0, Err(Error::NoFile));
    let active = json!({ "id": "t", "requestState": "ACTIVE" });
    let r = poll(vec![active], 120_000).0;
    assert_eq!(r, Err(Error::ExportTimeout(2)));
}

#[test]
fn a_studio_is_exported_and_saved_under_a_safe_name() {
    let studio = Studio {
        base: B.into(),
        did: D.into(),
        wvm: Wvm::V,
        wvmid: W.into(),
        eid: E.into(),
        name: "Bürste 2/3".into(),
    };
    let saved = Ok(WebResponse { status: 200, path: Some("C:/x/B_rste_2_3.step".into()), ..Default::default() });
    let fake = Fake::new(vec![
        reply(200, &json!({ "id": "t", "requestState": "DONE", "resultExternalDataIds": ["x9"] }).to_string()),
        saved,
    ]);
    let got = with_client(&fake, |c| download_step(c, &studio, &|| 0, POLL_TIMEOUT_MS));
    assert_eq!(got, Ok("C:/x/B_rste_2_3.step".into()));
    assert_eq!(
        fake.urls(),
        vec![
            format!("POST {B}/api/partstudios/d/{D}/v/{W}/e/{E}/translations"),
            format!("GET {B}/api/documents/d/{D}/externaldata/x9")
        ]
    );
    let sent = fake.sent.borrow();
    assert_eq!(sent[0].body, Some(json!({ "formatName": "STEP", "storeInDocument": false })));
    assert_eq!(sent[1].save_as.as_deref(), Some("B_rste_2_3.step"));
    assert_eq!(sent[1].timeout_ms, 600_000);
}

#[test]
fn download_names_keep_only_plain_characters() {
    assert_eq!(download_name("Part Studio 1"), "Part_Studio_1.step");
    assert_eq!(download_name("..//"), "part-studio.step");
    assert_eq!(download_name("a_ b"), "a__b.step");
    assert_eq!(download_name(&"x".repeat(200)).len(), 95);
}
