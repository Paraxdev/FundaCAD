use std::path::PathBuf;
use std::prelude::v1::test;

use gpui::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::plugins::ledger::{Word, DID_REFUSE, DID_REQUEST, DID_START};

const ID: &str = "Test.Rows";

struct Rows(Manifest);

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        div().w(px(480.)).children(access(&self.0, &t, cx))
    }
}

fn click(at: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(at).unwrap_or_else(|| panic!("{at} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn preferences_take_an_allowed_address_back_and_empty_the_record(app: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("funda-rows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    crate::settings::use_config_in(&root);
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let manifest = format!(r#"{{"id":"{ID}","name":"Rows","version":"1.0.0","format":1,"grants":["network.local"]}}"#);
    let manifest = Manifest::parse(&manifest).unwrap();
    let ledger = app.update(|cx| ledger::of(ID, cx));
    lock(&ledger).set(LOCAL, "192.168.1.20", true);
    lock(&ledger).did(DID_REQUEST, "192.168.1.20", true, 120, 2_400_000);
    let (_, cx) = app.add_window_view(|_, _| Rows(manifest));
    cx.run_until_parked();
    click("access-Test.Rows-network.local-192.168.1.20", cx);
    assert_eq!(lock(&ledger).word(LOCAL, "192.168.1.20"), Word::No);
    let kept = crate::plugins::ledger::Ledger::at(lock(&ledger).dir().unwrap().to_path_buf());
    assert_eq!(kept.word(LOCAL, "192.168.1.20"), Word::No, "it stands after a restart");
    assert_eq!(kept.record().last().map(|d| d.what.as_str()), Some(DID_REFUSE));
    click("record-clear-Test.Rows", cx);
    assert!(lock(&ledger).record().is_empty());
    assert!(cx.debug_bounds("record-clear-Test.Rows").is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_line_names_the_program_and_the_size_and_never_the_path() {
    let path = PathBuf::from(if cfg!(windows) { "C:\\Tools\\my slicer.exe" } else { "/opt/my slicer" });
    let mut l = crate::plugins::ledger::Ledger::default();
    l.did(DID_START, &path.to_string_lossy(), true, 0, 0);
    l.did(DID_REQUEST, "192.168.1.20", false, 1500, 2_400_000);
    let lines: Vec<String> = l.record().iter().map(line).collect();
    assert_eq!(lines, ["Started my slicer", "A request to 192.168.1.20 failed"]);
    let key = crate::plugins::ledger::Key { label: "Token".into(), origin: "https://api.example.com".into() };
    l.keep_key("token", Some(key));
    l.keep_key("token", None);
    let lines: Vec<String> = l.record()[2..].iter().map(line).collect();
    assert_eq!(lines, ["You allowed token, https://api.example.com", "Deleted the key token, https://api.example.com"]);
    let d = &l.record()[1];
    assert!(numbers(d, d.at).starts_with("2.4 MB \u{b7} 1.5 s"), "{}", numbers(d, d.at));
    assert_eq!([size(999), size(1500), size(999_600)], ["999 B", "2 KB", "1.0 MB"]);
}
