use gpui::TestAppContext;

use super::polish_tests::{click_on, corner, editor, keys, read, run, shapes, sketch_on_xy, type_size};
use crate::i18n;
use crate::shell::test_app::open;

#[gpui::test]
fn a_chamfer_typed_in_inches_is_set_in_inches(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    crate::settings::write("unit", &"in");
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = editor(&v, cx, |e| e.entities.clone());
    let pick = |cx: &mut gpui::VisualTestContext| {
        run(cx, "chamfer-sketch");
        click_on(&v, cx, -14.0, -1.5);
        click_on(&v, cx, 15.0, -3.5);
    };
    pick(cx);
    keys(cx, "0 , 5 escape");
    assert_eq!(editor(&v, cx, |e| (e.entry.clone(), e.entities.clone())), (None, drawn.clone()));
    pick(cx);
    type_size(cx, "0,5");
    let at = |i: usize, x: &str, y: &str, cx: &mut gpui::VisualTestContext| {
        editor(&v, cx, |e| glam::DVec2::new(e.entities[i][x].as_f64().unwrap(), e.entities[i][y].as_f64().unwrap()))
    };
    let was = glam::DVec2::new(drawn[0]["x2"].as_f64().unwrap(), drawn[0]["y2"].as_f64().unwrap());
    let cut = at(0, "x2", "y2", cx).distance(was);
    assert!((cut - 12.7).abs() < 1e-6, "{cut}");
    assert_eq!(shapes(&v, cx), 3);
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.entities.clone()), drawn);

    pick(cx);
    keys(cx, "1 . 2 . 3 enter");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("field.problem.notMeasurement")));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| v.sketch.is_none() && !v.sketch_typing()));
    crate::settings::write("unit", &"mm");
}
