//! The dock in a window of the whole shell, driven by commands, clicks and keys.

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{tab_now, Tab};
use crate::shell::test_app;
use crate::viewport::studio::Workspace;
use crate::viewport::Viewport;

fn open(app: &mut TestAppContext) -> Option<(Entity<Viewport>, &mut VisualTestContext)> {
    let (_files, vp, cx) = test_app::open(app, None)?;
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(1000.)));
    Some((vp, cx))
}

fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn materials_lands_on_the_material_tab_from_any_other(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    for before in ["workspace-model", "render-tab-camera"] {
        run(before, cx);
        run("materials", cx);
        assert_eq!(cx.read(tab_now), Tab::Material);
        assert_eq!(cx.read(|cx| vp.read(cx).display().workspace), Workspace::Render);
    }
}
