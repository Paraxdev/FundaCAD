use gpui::TestAppContext;
use std::prelude::v1::test;

use super::{current, set, Rotation, KEY};
use crate::settings;

#[test]
fn the_screen_turns_as_chosen_and_keeps_it() {
    let app = TestAppContext::single();
    app.update(|cx| {
        settings::init(cx);
        assert_eq!(current(), Rotation::Automatic);
        for r in [Rotation::Portrait, Rotation::Device, Rotation::Landscape, Rotation::Automatic] {
            set(r, cx);
            assert_eq!((current(), settings::read::<String>(KEY)), (r, Some(r.id().to_string())));
        }
        settings::write(KEY, &"upsideDown");
        assert_eq!(current(), Rotation::Automatic, "an unknown choice turns as the default does");
    });
}
