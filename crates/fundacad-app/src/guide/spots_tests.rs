use gpui::{point, px, size, TestAppContext};

use super::*;

fn spot(name: &str, x: f32) -> Spot {
    Spot { name: name.to_string().into(), also: None, at: Bounds::new(point(px(x), px(0.)), size(px(20.), px(20.))) }
}

fn app() -> TestAppContext {
    let app = TestAppContext::single();
    app.update(|cx| {
        crate::settings::init(cx);
        crate::i18n::init(cx);
        crate::commands::bind(cx);
    });
    app
}

#[test]
fn a_tool_folded_into_a_group_is_reached_through_it() {
    let app = app();
    let folded = [spot("rail-tile:Modify", 0.), spot("rail-tile:sketch", 40.)];
    let hit = app.update(|cx| find("pick:fillet", &folded, false, cx));
    assert_eq!((hit.at, &hit.found), (Some(folded[0].at), &Found::Via("family:cat:MODIFY".into())));
    assert!(matches!(hit.first, Some(First::Open(_))));

    let open = [spot("rail-tile:Modify", 0.), spot("rail-row:fillet", 60.)];
    for name in ["pick:fillet", "Fillet", "fillet", "action:fillet"] {
        let hit = app.update(|cx| find(name, &open, false, cx));
        assert_eq!((hit.at, hit.found), (Some(open[1].at), Found::Yes), "{name}");
    }
}

#[test]
fn a_row_of_a_closed_panel_is_reached_through_what_opens_it() {
    let app = app();
    let spots = [spot("view-bg-history", 0.)];
    let hit = app.update(|cx| find("feature:f3", &spots, false, cx));
    assert_eq!((hit.at, hit.found), (Some(spots[0].at), Found::Via("action:history".into())));
}

#[test]
fn a_miss_names_what_is_close() {
    let app = app();
    let hit = app.update(|cx| find("field:fillet-size", &[spot("field:radius", 0.)], false, cx));
    let Found::No { near, .. } = hit.found else { panic!("found") };
    assert!(near.contains(&"field:radius".to_string()) || near.contains(&"pick:fillet".to_string()), "{near:?}");
}
