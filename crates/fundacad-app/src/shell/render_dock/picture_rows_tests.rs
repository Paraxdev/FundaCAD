use gpui::{Modifiers, TestAppContext, VisualTestContext};

use crate::shell::test_app;
use crate::viewport::picture_frame::{store, wanted};

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_shape_brings_its_size_and_a_typed_width_keeps_the_shape(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(1400.)));
    store(None);
    cx.update(|window, cx| crate::commands::run("render-tab-camera", window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("rd-picture-w").is_none());
    click("rd-shape-3", cx);
    assert_eq!(wanted(), Some((1080, 1350)));
    assert_eq!(cx.read(|cx| vp.read(cx).picture_size(1., false)), Some((1080, 1350)));
    let share = cx.read(|cx| vp.read(cx).picture_share());
    assert!(share > 0. && share <= 1.);
    let mut typed = |name: &'static str, text: &str| {
        click(name, cx);
        cx.simulate_keystrokes(text);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        wanted()
    };
    assert_eq!(typed("rd-picture-w", "8 0 0"), Some((800, 1000)));
    assert_eq!(typed("rd-picture-h", "9 0 0"), Some((800, 900)));
    assert_eq!(typed("rd-picture-w", "x"), Some((800, 900)));
    let said = cx.update(|_, cx| crate::overlay::notice(cx));
    assert_eq!(said.map(|(t, _)| t.to_string()), Some(crate::i18n::t("ui.number.notNumber")));
    click("rd-shape-0", cx);
    assert_eq!(wanted(), None);
}
