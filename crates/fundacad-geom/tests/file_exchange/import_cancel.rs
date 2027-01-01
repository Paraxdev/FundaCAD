//! A cancel that comes while a STEP file is still read, its text or the records in it, ends the read there.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use fundacad_isolated_test::isolated_test as test;
use opencascade::progress::Progress;
use opencascade::xcaf;

/// The coloured assembly with 5000 loose points and 4 MB of comment, so its text comes in many pieces and
/// loading its records polls too.
fn padded() -> PathBuf {
    let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/asm_colors.step");
    let text = std::fs::read_to_string(from).unwrap();
    let at = text.rfind("ENDSEC;").unwrap();
    let points: String = (0..5000).map(|i| format!("#{}=CARTESIAN_POINT('',(0.,0.,0.));\n", 9_000_000 + i)).collect();
    let line = format!("/* {} */\n", "padding ".repeat(12));
    let path = std::env::temp_dir().join(format!("fundacad-import-cancel-{}.step", std::process::id()));
    std::fs::write(&path, [&text[..at], &points, &line.repeat((4 << 20) / line.len()), &text[at..]].concat()).unwrap();
    path
}

#[test]
fn a_cancel_while_the_file_is_read_stops_before_the_transfer() {
    let path = padded();
    let polls = Arc::new(AtomicU32::new(0));
    let read = |stop_at: u32| {
        polls.store(0, Ordering::Relaxed);
        let seen = polls.clone();
        let reading = Progress::new(move || seen.fetch_add(1, Ordering::Relaxed) + 1 >= stop_at);
        let transfer = Progress::new(|| false);
        let got = xcaf::read_step_assembly_with(&path, &reading.start(), &transfer.start());
        (got.map(|a| a.leaves.len()).map_err(|e| e.to_string()), transfer.break_checks())
    };
    let (whole, transferred) = read(u32::MAX);
    let all = polls.load(Ordering::Relaxed);
    assert!(all > 10 && transferred > 0, "{all} polls, {transferred}");
    assert_eq!(whole, xcaf::read_step_assembly(&path).map(|a| a.leaves.len()).map_err(|e| e.to_string()));
    // The last poll follows the read, the few before it come while the records load.
    for stop_at in [4, all - 2] {
        let (stopped, transferred) = read(stop_at);
        assert!(stopped.as_ref().is_err_and(|e| e.contains("cancelled")), "{stop_at}: {stopped:?}");
        assert_eq!(transferred, 0);
        assert!(polls.load(Ordering::Relaxed) < all, "{stop_at}: the rest of the file was still read");
    }
    assert_eq!(read(u32::MAX).0, whole, "a cancelled read leaves the reader usable");
    let _ = std::fs::remove_file(&path);
}
