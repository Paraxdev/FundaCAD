use super::*;

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fc2-ledger-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn an_answer_stands_for_one_item_and_lasts_until_it_is_taken_back() {
    let dir = folder("answers");
    let mut l = Ledger::at(dir.clone());
    assert_eq!(l.word(LOCAL, "192.168.1.20"), Word::Ask);
    l.set(LOCAL, "192.168.1.20", true);
    let mut again = Ledger::at(dir.clone());
    assert_eq!(again.word(LOCAL, "192.168.1.20"), Word::Yes);
    assert_eq!(again.word(LOCAL, "192.168.1.20:8080"), Word::Ask);
    assert_eq!(again.word(NETWORK, "192.168.1.20"), Word::Ask);
    again.set(LOCAL, "192.168.1.20", false);
    assert_eq!(Ledger::at(dir.clone()).word(LOCAL, "192.168.1.20"), Word::No);
    std::fs::write(dir.join(ACCESS_FILE), "{\"allowed\": 3").unwrap();
    assert_eq!(Ledger::at(dir.clone()).word(LOCAL, "192.168.1.20"), Word::Ask);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_plugin_that_keeps_losing_is_not_heard_any_more_this_run() {
    let mut l = Ledger::default();
    l.pass(LOCAL, "10.0.0.1");
    assert_eq!((l.word(LOCAL, "10.0.0.1"), l.word(LOCAL, "10.0.0.2")), (Word::No, Word::Ask));
    l.pass(LOCAL, "10.0.0.2");
    l.set(LOCAL, "10.0.0.3", false);
    l.lose(LOCAL);
    assert_eq!((l.word(LOCAL, "10.0.0.4"), l.word(PROGRAM, "p")), (Word::No, Word::Ask));
    // Agreeing to one in Preferences lets it ask again.
    l.set(LOCAL, "10.0.0.3", true);
    assert_eq!((l.word(LOCAL, "10.0.0.3"), l.word(LOCAL, "10.0.0.4")), (Word::Yes, Word::Ask));
}

#[test]
fn the_record_counts_repeats_and_keeps_the_newest() {
    let dir = folder("record");
    let mut l = Ledger::at(dir.clone());
    for _ in 0..5 {
        l.did(DID_REQUEST, "192.168.1.20", true, 10, 100);
    }
    let d = &l.record()[0];
    assert_eq!((l.record().len(), d.times, d.ms, d.bytes), (1, 5, 50, 500));
    for i in 0..MAX_RECORD + 10 {
        l.did(DID_START, &format!("program {i}"), true, 0, 0);
    }
    let kept = Ledger::at(dir.clone());
    assert_eq!(kept.record().len(), MAX_RECORD);
    assert_eq!(kept.record().last().unwrap().target, format!("program {}", MAX_RECORD + 9));
    let _ = std::fs::remove_dir_all(dir);
}
