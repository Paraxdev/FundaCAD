use super::*;

fn range(field: &'static str, ends: [(f64, End); 2], limits: [Option<f64>; 2]) -> Range {
    Range { field, ends, failed: false, limits }
}

#[test]
fn it_waits_for_the_search_and_ends_at_a_contact_or_a_limit_before_it() {
    let touch = || End::Contact("arm".into(), "post".into());
    let r = range("angle", [(-20.0, touch()), (50.0, End::Open)], [None, None]);
    assert_eq!(next(&r, 48.0, 1.0, false), Next::Go(49.0));
    assert_eq!(next(&r, 49.5, 1.0, false), Next::Go(50.0));
    assert_eq!(next(&r, 50.0, 1.0, false), Next::Wait);
    assert_eq!(next(&r, -19.5, 1.0, true), Next::Stop(-20.0, 0));
    let r = range("angle", [(-20.0, touch()), (50.0, End::Open)], [Some(-30.0), Some(30.0)]);
    assert_eq!(next(&r, 29.5, 1.0, false), Next::Stop(30.0, 1));
    assert_eq!(next(&r, -19.5, 1.0, true), Next::Stop(-20.0, 0), "the contact comes before the limit");
}

#[test]
fn a_free_turn_goes_round_and_a_free_slide_ends() {
    let free = |field, limits| range(field, [(-350.0, End::Free), (370.0, End::Free)], limits);
    assert_eq!(next(&free("angle", [None, None]), 369.5, 1.0, false), Next::Go(10.0));
    assert_eq!(next(&free("angle", [None, None]), -349.5, 1.0, true), Next::Go(10.0));
    assert_eq!(next(&free("angle", [Some(0.0), None]), 369.5, 1.0, false), Next::Stop(370.0, 1));
    assert_eq!(next(&free("offset", [None, None]), 369.5, 1.0, false), Next::Stop(370.0, 1));
}
