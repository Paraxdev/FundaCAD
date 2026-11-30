use std::sync::Arc;

use serde_json::json;

use super::shown;
use crate::viewport::scene::Body;

#[test]
fn a_hidden_body_leaves_the_scene_and_the_rest_keep_their_order() {
    let body = |id: &str| Arc::new(Body { id: id.into(), ..Default::default() });
    let bodies = [body("body1"), body("body2"), body("body3")];
    let doc = json!({"bodyVisibility": {"body2": false, "body3": true}}).as_object().unwrap().clone();
    let ids: Vec<_> = shown(Some(&doc), &bodies).iter().map(|b| b.id.clone()).collect();
    assert_eq!(ids, ["body1", "body3"]);
    assert_eq!(shown(None, &bodies).len(), 3);
}

mod viewport {
    use std::sync::Arc;

    use glam::Vec3;
    use gpui::{AppContext as _, TestAppContext};

    use crate::selection::Pick;
    use crate::viewport::renderer::WHOLE;
    use crate::viewport::scene::tests::block;
    use crate::viewport::Viewport;

    #[test]
    fn a_body_row_lights_its_whole_body_and_clearing_it_puts_it_out() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.show(&[Arc::new(block(Vec3::ZERO, Vec3::ONE, "ex1"))]);
                v.light(Some(Pick::Body { body: "body1".into() }), cx);
                assert_eq!(v.hover_key(), Some((0, WHOLE, false)));
                v.light(None, cx);
                assert_eq!(v.hover_key(), None);
            })
        });
    }
}
