use serde_json::json;

use super::*;

fn plain(text: &str) -> String {
    scrub(text, &[])
}

#[test]
fn paths_go_whatever_they_look_like() {
    for (text, want) in [
        (r"log in D:\Kunden\Meier GmbH", "log in [PATH]"),
        (r"D:\Kunden\Meier GmbH\part one.funda is gone", "[PATH] is gone"),
        (r#"open "\\nas\share\a b" failed"#, r#"open "[PATH]" failed"#),
        (r"\\?\C:\x\y.step: access denied", "[PATH]: access denied"),
        ("rewrote /data/ann/a.3mf for the open /opt/slicer/bin", "rewrote [PATH] for the open [PATH]"),
        (r#""C:\\Users\\ann\\a.funda""#, r#""[PATH]""#),
        ("could not read ~/parts/a.funda", "could not read [PATH]"),
        ("engine: D:/apps/fundacad-engine.exe --engine", "engine: [PATH] --engine"),
        ("Öffnen von \u{201e}/data/müller/ä.3mf\u{201c} schlug fehl", "Öffnen von \u{201e}[PATH]\u{201c} schlug fehl"),
    ] {
        assert_eq!(plain(text), want, "{text}");
    }
}

#[test]
fn what_is_no_path_stays() {
    for text in [
        "rebuild r5 full: 12.0 ms (queued 0.1, engine 9.0, decode 0.20), 3 bodies (1 new), 40 tris, 1.5 KiB in 2 frames",
        "see https://github.com/Paraxdev/fundacad/issues",
        "viewport on Vulkan on NVIDIA GeForce RTX 3060/PCIe",
        "on / off, 3 / 4 and settings.json",
        r"thread 'main' panicked at src\viewport\mod.rs:12:5:",
        "Überlauf \u{201e}x\u{201c} \u{2026} 日本語 (é)",
    ] {
        assert_eq!(plain(text), text);
    }
}

#[test]
fn a_message_that_can_name_a_deleted_step_stays_out() {
    use crate::diag::{entries, facts};
    let told = "Secret rib deleted\nand its sketch";
    entries::notice(log::Level::Info, told);
    entries::notice(log::Level::Error, "Open failed");
    let log: String = entries::all().iter().map(|e| e.line() + "\n").collect();
    assert!(log.contains(told), "{log}");
    assert_eq!(without_messages(&log), "   0.000 [ERROR] toast: Open failed\n");
    assert_eq!(facts::recent(&[]), ["   0.000 [ERROR] toast: Open failed"]);
}

#[test]
fn a_crash_keeps_the_line_of_code_it_happened_at() {
    assert_eq!(
        plain(r"at C:\Users\ann\.cargo\registry\src\gpui-1\src\window.rs:40:2"),
        r"at [PATH]\gpui-1\src\window.rs:40:2"
    );
    assert_eq!(plain("/rustc/1f/library/std/src/panicking.rs:5"), "[PATH]/std/src/panicking.rs:5");
}

#[test]
fn file_names_and_names_in_the_document_go() {
    let doc = json!({
        "features": [{"id": "f1", "type": "extrude", "name": "Secret rib"}, {"type": "text", "text": "ACME\nLtd"}],
        "bodyNames": {"body1": "Lid"},
        "parameters": {"wall": 2, "xy": 1},
    });
    let mut names = Vec::new();
    written(&doc, &mut names);
    let names = sorted(names);
    assert!(!names.contains(&"xy".to_owned()), "{names:?}");
    let hide = |t: &str| scrub(t, &names);
    assert_eq!(hide("body Lid (body1): Secret rib failed"), "body [NAME] (body1): [NAME] failed");
    assert_eq!(hide("wall is 2, ACME and Lidless"), "[NAME] is 2, [NAME] and Lidless");
    assert_eq!(hide("Saved bracket.FUNDA, \"my part.step\" too"), "Saved [FILE], \"[FILE]\" too");
}
