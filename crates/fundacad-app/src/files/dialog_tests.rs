use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_file_dialog_is_made_by_the_helper_that_gives_it_a_window() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(files.len() > 100);
    // Split so that this file does not find itself. Also matches the Async one.
    let makers = [concat!("FileDialog::", "new"), concat!("FileDialog::", "default")];
    let found: Vec<String> = files
        .iter()
        .filter(|f| {
            let text = std::fs::read_to_string(f).unwrap();
            makers.iter().any(|m| text.contains(m))
        })
        .map(|f| f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(found, ["files/dialog.rs"]);
}

pub(super) async fn place(path: &Path) -> Option<PathBuf> {
    let to = super::scripted_pick().await?;
    std::fs::copy(path, &to).ok()?;
    Some(to)
}

#[test]
fn files_gets_only_a_finished_export_and_can_rename_or_decline_it() {
    use super::{script_picks, write_whole, ExportFile};

    let app = gpui::TestAppContext::single();
    let destination = ExportFile::stage("old.zip").unwrap();
    let old = destination.path().to_owned();
    std::fs::write(&old, b"old").unwrap();
    let picks = script_picks();
    picks.try_send(old.clone()).unwrap();
    let finish = |cancelled| {
        let file = ExportFile::stage("parts.zip").unwrap();
        let path = file.path().to_owned();
        assert!(!path.exists());
        write_whole(&path, b"complete").unwrap();
        let mut written = vec![path.to_string_lossy().into_owned()];
        let (tx, rx) = std::sync::mpsc::channel();
        app.spawn(move |_| async move {
            let placed = file.finish_transfer(&mut written, cancelled).await;
            tx.send((placed, written)).unwrap();
        })
        .detach();
        app.run_until_parked();
        assert!(!path.parent().unwrap().exists());
        rx.try_recv().unwrap()
    };

    assert_eq!(finish(true).0, None);
    assert_eq!(std::fs::read(&old).unwrap(), b"old");
    assert_eq!(finish(false), (Some(old.clone()), vec![old.to_string_lossy().into_owned()]));
    assert_eq!(std::fs::read(&old).unwrap(), b"complete");
    drop(picks);
    std::fs::write(&old, b"original").unwrap();
    assert_eq!(finish(false).0, None);
    assert_eq!(std::fs::read(&old).unwrap(), b"original");
}
