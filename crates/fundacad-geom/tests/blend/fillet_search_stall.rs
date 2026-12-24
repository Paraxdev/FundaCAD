//! A 7 mm round on a top edge between earlier large rounds, from a user's document, that would cut the body in
//! pieces. Earlier blends left its edges a tolerance near 0.03 mm, and the search for the size that fits retried a
//! boolean with a fuzzy value of 287 mm that OCCT never finished. The round must be refused with the size that fits,
//! in well under the engine's 60 s stall limit.

use std::time::Duration;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_isolated_test::isolated_test as test;
use serde_json::Value;

const LIMIT: Duration = Duration::from_secs(45);

#[test(alone)]
fn a_round_whose_size_search_retries_a_coarse_boolean_ends_in_time() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fillet_search_stall.json");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled");
        let errors: Vec<_> = r.errors.iter().map(|e| (e.feature_id.clone(), e.message.clone())).collect();
        let _ = tx.send((errors, r.bodies.len()));
    });
    let (errors, bodies) = rx.recv_timeout(LIMIT).expect("the rebuild ended in time");
    assert_eq!(bodies, 1);
    let [(Some(id), message)] = errors.as_slice() else { panic!("{errors:?}") };
    assert_eq!(id, "f25");
    assert!(message.contains("cut the body in pieces") && message.contains("It fits up to"), "{message}");
}
