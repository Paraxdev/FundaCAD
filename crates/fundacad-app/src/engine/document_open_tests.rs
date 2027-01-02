use std::cell::RefCell;
use std::sync::Weak;

use super::*;

struct Engines(RefCell<Vec<Weak<Client>>>);

impl Drop for Engines {
    fn drop(&mut self) {
        self.0.take().iter().filter_map(Weak::upgrade).for_each(|c| c.shut_down());
    }
}

// Note: a GPUI test never drops its window nor quits its app, so what the window holds outlives the test. Each test has
// a thread of its own, which ends with it.
thread_local!(static ENGINES: Engines = const { Engines(RefCell::new(Vec::new())) });

pub(super) fn end_with_this_test(client: &Arc<Client>) {
    ENGINES.with(|e| e.0.borrow_mut().push(Arc::downgrade(client)));
}

fn open_text(name: &str, text: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-engine-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.funda"));
    std::fs::write(&path, text).unwrap();
    let opened = open(&path, || {}).map(|_| ());
    let _ = std::fs::remove_dir_all(&dir);
    opened
}

#[test]
fn a_file_from_a_newer_build_is_refused_before_the_engine_starts() {
    let newer = fundacad_core::schema::DOCUMENT_VERSION + 3;
    let err = open_text("newer", &format!(r#"{{"version": {newer}, "parameters": {{}}, "features": []}}"#)).err();
    assert_eq!(
        err.as_deref(),
        Some("newer.funda was saved by a newer FundaCAD that this version can't read. Update FundaCAD to open it.")
    );
}

#[test]
fn a_file_that_is_not_an_object_is_not_a_document() {
    let err = open_text("list", "[1, 2]").unwrap_err();
    assert!(err.ends_with("list.funda is not a document"), "{err}");
}

fn ends(client: &Arc<Client>) -> bool {
    let began = std::time::Instant::now();
    while began.elapsed() < std::time::Duration::from_secs(20) {
        // A link that ended answers no edit any more.
        if client.edit(|_| Ok(())).is_err() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

#[test]
fn an_engine_a_test_leaves_open_ends_with_the_test() {
    if WorkerCommand::locate().is_err() {
        return eprintln!("skipped: no fundacad-engine");
    }
    let left = std::thread::spawn(|| start(crate::files::new_document(), || {}).unwrap().client.clone());
    assert!(ends(&left.join().unwrap()));
}

#[gpui::test]
fn another_document_ends_the_engine_of_the_one_before(app: &mut gpui::TestAppContext) {
    let Some((_, v, cx)) = crate::shell::test_app::open(app, None) else { return };
    let engine = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| Arc::downgrade(&v.read(cx).session_link(None).expect("a document is open").client))
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx))).unwrap();
    let first = engine(cx);
    assert!(first.upgrade().is_some());
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx))).unwrap();
    cx.run_until_parked();
    assert!(first.upgrade().is_none(), "what still holds it keeps its process");
}

#[test]
fn a_failed_edit_leaves_no_half_version_of_the_document() {
    if WorkerCommand::locate().is_err() {
        return eprintln!("skipped: no fundacad-engine");
    }
    let mut session = start(crate::files::new_document(), || {}).unwrap();
    let was = session.doc.clone();
    let half = |d: &mut fundacad_client::Doc| {
        d.insert("rollback".into(), serde_json::json!(0));
        Err("no".to_string())
    };
    assert_eq!(session.edit(half), Err("no".into()));
    assert_eq!(session.doc, was);
}
