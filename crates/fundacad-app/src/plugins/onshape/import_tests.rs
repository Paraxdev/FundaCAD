use std::path::PathBuf;
use std::prelude::v1::test;
use std::sync::Mutex;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::fake::Fake;
use super::url::{Link, Wvm};
use super::*;

/// The fake over a lock, as an import sends from background threads.
struct Script(Mutex<Fake>);

impl Transport for Script {
    fn send(&self, req: &WebRequest) -> Result<WebResponse, String> {
        self.0.lock().unwrap().send(req)
    }
}

impl Script {
    fn sent(&self) -> usize {
        self.0.lock().unwrap().sent.borrow().len()
    }
}

fn doc(radius: f64) -> fundacad_client::Doc {
    let v = json!({"features": [{"id": "ex1", "type": "sphere", "radius": radius}]});
    v.as_object().unwrap().clone()
}

struct Bench {
    vp: Entity<Viewport>,
    view: Entity<Onshape>,
    web: Arc<Script>,
    downloads: PathBuf,
    _overlay: Entity<overlay::Overlay>,
}

/// An import of one studio just started into a document, or None where no engine is built to open one in.
fn importing<'a>(name: &str, app: &'a mut TestAppContext) -> Option<(Bench, &'a mut VisualTestContext)> {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine to open a document in");
        return None;
    }
    app.update(gpui_kit::init);
    let downloads = std::env::temp_dir().join(format!("fundacad-onshape-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&downloads).unwrap();
    let step = downloads.join("Bracket.step");
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/inside_out_cube.step");
    std::fs::copy(fixture, &step).unwrap();
    let id = |c: &str| c.repeat(24);
    let elements = json!([{"id": id("e"), "name": "Bracket", "elementType": "PARTSTUDIO"}]);
    let done = json!({"id": "t", "requestState": "DONE", "resultExternalDataIds": ["x9"]});
    let web = Arc::new(Script(Mutex::new(Fake::new(vec![
        super::fake::json(200, &elements.to_string()),
        super::fake::json(200, &done.to_string()),
        Ok(WebResponse { status: 200, path: Some(step), ..Default::default() }),
    ]))));
    let link =
        Link { base: "https://cad.onshape.com".into(), did: id("d"), wvm: Some((Wvm::W, id("a"))), eid: Some(id("e")) };
    let keys = Keys { access: "a".into(), secret: "s".into() };
    let (cx, _overlay) = overlay::test_window(app);
    let (vp, view) = cx.update(|window, cx| {
        let vp = cx.new(|_| Viewport::new());
        vp.update(cx, |v, cx| v.open_doc(doc(4.5), cx).unwrap());
        let view = cx.new(|cx| Onshape::new(&vp, window, cx));
        view.update(cx, |o, cx| o.import_over(web.clone(), downloads.clone(), link, keys, window, cx));
        (vp, view)
    });
    Some((Bench { vp, view, web, downloads, _overlay }, cx))
}

fn run_until(what: &str, cx: &VisualTestContext, done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        cx.executor().tick();
    }
    panic!("never got to {what}");
}

fn features(b: &Bench, cx: &VisualTestContext) -> Vec<Value> {
    cx.read(|cx| b.vp.read(cx).doc().unwrap()["features"].as_array().unwrap().clone())
}

#[test]
fn an_import_lands_in_the_document_it_was_started_in() {
    let mut app = TestAppContext::single();
    let Some((b, cx)) = importing("lands", &mut app) else { return };
    cx.run_until_parked();
    let types: Vec<_> = features(&b, cx).iter().map(|f| f["type"].clone()).collect();
    assert_eq!(types, ["sphere", "import"]);
    assert!(cx.read(|cx| b.view.read(cx).busy.is_none()));
    assert_eq!(std::fs::read_dir(&b.downloads).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&b.downloads);
}

#[test]
fn an_import_ends_when_another_document_opens() {
    for at in ["reading", "exported", "imported"] {
        let mut app = TestAppContext::single();
        let Some((b, cx)) = importing(at, &mut app) else { return };
        let (client, blobs) = cx.read(|cx| {
            let link = b.vp.read(cx).session_link(None).unwrap();
            (Arc::downgrade(&link.client), link.blob_dir)
        });
        run_until(at, cx, || match at {
            "reading" => b.web.sent() == 1,
            "exported" => b.web.sent() == 3,
            _ => std::fs::read_dir(&blobs).is_ok_and(|d| d.count() > 0),
        });
        assert!(cx.read(|cx| b.view.read(cx).busy.is_some()), "{at}");
        cx.update(|_, cx| b.vp.update(cx, |v, cx| v.open_doc(doc(-8.25), cx).unwrap()));
        let closed = cx.read(|cx| b.view.read(cx).busy.is_none());
        cx.run_until_parked();
        assert_eq!(features(&b, cx), doc(-8.25)["features"].as_array().unwrap().clone(), "{at}");
        assert!(closed, "{at}: the busy dialog closes with its document");
        assert_eq!(cx.read(overlay::toasts), [t("import.stopped")], "{at}");
        assert_eq!(b.web.sent(), if at == "reading" { 1 } else { 3 }, "{at}");
        if at != "reading" {
            assert_eq!(std::fs::read_dir(&b.downloads).unwrap().count(), 0, "{at}: the export is removed");
        }
        let began = Instant::now();
        while client.strong_count() > 0 {
            assert!(began.elapsed() < Duration::from_secs(20), "{at}: the first engine is still held");
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&b.downloads);
    }
}
