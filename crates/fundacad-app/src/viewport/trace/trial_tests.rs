use super::*;

#[test]
fn a_crash_of_the_trial_can_be_tried_again_and_a_wrong_picture_cannot() {
    assert_eq!(verdict(Some(0), ""), Ok(()));
    let drew = verdict(Some(3), "all black").unwrap_err();
    assert_eq!((drew.text().as_str(), drew.avail().can_retry()), ("all black", false));
    for code in [Some(0xC000_0005_u32 as i32), None] {
        let crash = verdict(code, "").unwrap_err();
        assert!(crash.avail().can_retry() && crash.text().contains("crashed"), "{crash:?}");
    }
    assert!(verdict(Some(0xC000_0005_u32 as i32), "").unwrap_err().text().contains("0xc0000005"));
}
