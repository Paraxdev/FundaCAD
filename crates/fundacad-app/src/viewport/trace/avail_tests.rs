use super::avail::*;

#[test]
fn each_refusal_greys_path_traced_with_its_own_reason() {
    let refused = |class, storage| Avail::Refused { class, storage, text: String::new() };
    assert_eq!(block_of(&Avail::Ready), None);
    assert_eq!(block_of(&Avail::Probing), Some(("viewMode.blocked.probing", None)));
    assert_eq!(block_of(&Avail::Preparing), Some(("viewMode.blocked.preparing", None)));
    assert_eq!(block_of(&Avail::Late), Some(("viewMode.blocked.late", None)));
    assert_eq!(block_of(&Avail::StandIn), Some(("viewMode.blocked.standIn", None)));
    assert!(Avail::Late.starting() && Avail::StandIn.starting() && !Avail::Fault.starting());
    assert!(Avail::Probing.starting() && Avail::Preparing.starting() && !Avail::Ready.starting());
    assert_eq!(block_of(&Avail::Fault), Some(("viewMode.blocked.fault", None)));
    assert_eq!(block_of(&refused(Some("noadapter"), None)), Some(("viewMode.blocked.noAdapter", None)));
    assert_eq!(block_of(&refused(Some("cpu"), None)), Some(("viewMode.blocked.cpu", None)));
    assert_eq!(block_of(&refused(Some("limits"), Some(8))), Some(("viewMode.blocked.limits", Some(8))));
    assert_eq!(block_of(&refused(Some("selfcheck"), None)), Some(("viewMode.blocked.selfCheck", None)));
    assert_eq!(block_of(&refused(Some("warmup"), None)), Some(("viewMode.blocked.warmUp", None)));
    assert_eq!(block_of(&refused(None, None)), Some(("viewMode.blocked.noGpu", None)));
}

#[test]
fn a_notice_is_taken_once() {
    notice("the tracer stopped".into());
    assert!(take_notices().contains(&"the tracer stopped".to_string()));
    assert!(take_notices().is_empty());
}
