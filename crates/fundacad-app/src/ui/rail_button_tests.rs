use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn rail_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = tile_look(&t, Status::REST);
    assert_eq!(
        (rest.w, rest.radius, rest.edge, rest.bg),
        (Some(RAIL_TILE), FLOAT_TILE_RADIUS, t.float_line(), t.float_bg)
    );
    assert_ne!(tile_look(&t, Status::HOVER).bg, t.float_bg);
    let on = tile_look(&t, Status::ON);
    assert_eq!((on.edge, on.fg), (t.accent_mix(0.55), t.accent_hot));
    assert_eq!(tile_look(&t, Status::DISABLED).opacity, DISABLED);
    let pill = pill_look(&t, Status::REST);
    assert_eq!((pill.min_h, pill.text, pill.weight), (Some(RAIL_PILL_MIN_H), FS_12_5, W_600));
}
