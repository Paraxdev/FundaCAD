use gpui::{Modifiers, TestAppContext, VisualTestContext};

use crate::shell::test_app;
use crate::viewport::studio::Ground;

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn the_shadow_catcher_is_placed_by_typing_and_each_change_is_one_undo_step(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    cx.update(|window, cx| crate::commands::run("render-tab-environment", window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("rd-catcher-placed").is_none(), "no floor, nothing to place");
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            let mut d = v.display().clone();
            d.studio.ground = Ground::Shadow;
            v.set_display(d, cx);
        })
    });
    cx.run_until_parked();
    click("rd-catcher-placed", cx);
    let start = cx.read(|cx| vp.read(cx).catcher()).expect("it starts where the floor was");
    click("rd-catcher-z", cx);
    cx.simulate_input("-12.5");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let z = |cx: &mut VisualTestContext| cx.read(|cx| vp.read(cx).catcher().map(|c| c.position[2]));
    assert_eq!(z(cx), Some(-12.5));
    click("rd-catcher-z", cx);
    cx.simulate_input("low");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(z(cx), Some(-12.5), "text that is no number changes nothing");
    for left in [Some(start.position[2]), None] {
        cx.update(|window, cx| crate::commands::run("undo", window, cx));
        cx.run_until_parked();
        assert_eq!(z(cx), left);
    }
}
