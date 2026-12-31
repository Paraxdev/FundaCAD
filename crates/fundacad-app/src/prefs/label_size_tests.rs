use super::*;

#[test]
fn an_unknown_size_is_medium_and_small_text_stays_readable() {
    for (stored, want) in [("xl", 1.5), ("s", 0.85), ("huge", 1.)] {
        crate::settings::write(KEY, &stored);
        assert_eq!(scale(), want, "{stored}");
    }
    crate::settings::write(KEY, &LabelSize::Small.id());
    assert_eq!(font(FS_MICRO), px(FS_MICRO));
    assert_eq!(font(20.), px(17.));
}
