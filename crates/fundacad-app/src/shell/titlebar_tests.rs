use super::wip_label;

#[test]
fn only_an_unfinished_build_has_a_chip() {
    let labels = [
        "2.0.0-indev.412",
        "2.1.0-beta.1",
        "not a version",
        "2.0.0-rc.1",
        "v2.1.0-rc.12+build.3",
        "2.0.0",
        "2.0.1+rc.1",
    ]
    .map(wip_label);
    let (dev, rc) = (Some("UNFINISHED".to_string()), Some("Release Candidate".to_string()));
    assert_eq!(labels, [dev.clone(), dev.clone(), dev, rc.clone(), rc, None, None]);
}
