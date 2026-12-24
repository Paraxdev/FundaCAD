//! The Printed look of the Environment tab: a way to show the bodies, not a material.

use std::rc::Rc;

use gpui::*;

use super::{edit, head, hint, row, slider, slider_frac, slider_value, Shell};
use crate::i18n::t as t_;
use crate::shell::view_controls::widgets;
use crate::theme::{Theme, S_2};
use crate::viewport::studio::{LAYER_HEIGHT_STEP, MAX_LAYER_HEIGHT, MIN_LAYER_HEIGHT};

impl Shell {
    /// The Printed look: the switch and its layer height.
    pub(super) fn printed_section(&self, t: &Theme, cx: &App) -> AnyElement {
        let studio = self.viewport.read(cx).display().studio;
        let vp = self.viewport.clone();
        let toggle = widgets::toggle(t, "rd-printed", t_("render.printed.toggle"), studio.printed, true)
            .debug_selector(|| "rd-printed".into())
            .mx(-px(S_2))
            .on_click(move |_, _, cx| edit(&vp, cx, |d| d.studio.printed = !d.studio.printed));
        let vp = self.viewport.clone();
        let set_height: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let h = slider_value(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT, LAYER_HEIGHT_STEP, f);
            if (vp.read(cx).display().studio.layer_height - h).abs() > 1e-4 {
                edit(&vp, cx, |d| d.studio.layer_height = h);
            }
        });
        let frac = slider_frac(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT, studio.layer_height);
        let height = row(
            t,
            t_("toolbox.field.layerHeight"),
            slider(t, "rd-layer-height", frac, studio.printed.then_some(set_height)),
            Some(format!("{:.2} mm", studio.layer_height)),
        );
        div()
            .flex()
            .flex_col()
            .child(head(t, t_("render.printed.title")))
            .child(toggle)
            .child(height)
            .child(hint(t, t_("render.printed.hint")))
            .into_any_element()
    }
}
