use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

use super::*;

#[test]
fn the_builder_works_only_while_the_drawing_thread_waits() {
    let (mut turns, gate) = pair();
    let made = Arc::new(AtomicU32::new(0));
    let count = made.clone();
    let builder = std::thread::spawn(move || {
        build(Some(gate), || {
            for i in 1..=3 {
                next();
                std::thread::sleep(Duration::from_millis(5));
                count.store(i, SeqCst);
            }
        });
        count.load(SeqCst)
    });
    // The first turn takes it to its first stop.
    assert!(turns.give(true));
    for done in 0..3 {
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(made.load(SeqCst), done, "it stands still between two turns");
        assert_eq!(turns.give(false), done < 2);
    }
    assert!(!turns.give(false) && !turns.give(true));
    assert_eq!(builder.join().unwrap(), 3);
}

#[test]
fn a_builder_that_died_ends_the_turns_and_without_a_gate_nobody_waits() {
    let (mut turns, gate) = pair();
    let builder = std::thread::spawn(move || build(Some(gate), || std::panic::resume_unwind(Box::new(()))));
    assert!(!turns.give(true));
    assert!(builder.join().is_err());
    let made = build(None, || {
        next();
        7
    });
    assert_eq!(made, 7);
}
