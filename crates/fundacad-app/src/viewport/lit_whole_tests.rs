use gpui::TestAppContext;

use super::leave_hover_tests::{face_middle, hover};
use crate::selection::{Filter, PickKind};
use crate::tools::Target;
use crate::viewport::renderer::WHOLE;
use crate::viewport::section_tool::tests::mounted;
use crate::viewport::ToolRun;

#[gpui::test]
fn what_lights_is_the_whole_body_when_the_click_takes_the_body(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let at = cx.update(|_, cx| face_middle(v.read(cx)));
    cx.update(|_, cx| v.update(cx, |v, _| v.picking.filter = Filter::Bodies));
    hover(cx, at);
    assert_eq!(cx.update(|_, cx| v.read(cx).hover_key()), Some((0, WHOLE, false)));

    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            v.picking.filter = Filter::Auto;
            let body = Target { field: "body", kind: PickKind::Body, many: false };
            let mut run = ToolRun::new(Default::default(), "Shell".into(), "Shell".into(), "f1".into(), vec![body]);
            run.arm = Some(body);
            v.tool = Some(run);
        })
    });
    assert_eq!(cx.update(|_, cx| v.read(cx).hover_key()), Some((0, WHOLE, false)));
}
