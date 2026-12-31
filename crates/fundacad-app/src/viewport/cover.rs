//! What a page over the model has to end first, and what ends the page.

use gpui::Context;

use super::inspecting::Card;
use super::Viewport;
use crate::i18n;

impl Viewport {
    /// Whether something is under way that is picked or shown on the model.
    pub fn uses_model(&self) -> bool {
        self.tool.is_some() || self.section_blocked() || self.section_aiming() || self.section_editing()
    }

    /// Ends every wait for a pick on the model, or says what the person has to finish first.
    pub fn leave_model(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.sketching() {
            return Err(i18n::t("geometry.browser.finishSketch"));
        }
        if self.push.as_ref().is_some_and(|p| !p.released) {
            return Err(i18n::t("viewport.pushing"));
        }
        if self.tool.as_ref().is_some_and(|t| t.ambient) {
            self.finish(true, cx);
        }
        if self.tool.is_some() {
            return Err(i18n::t("geometry.browser.finishTool"));
        }
        self.blend_before_step(cx);
        self.finish_key_aim(cx);
        self.cancel_cube_pick(cx);
        self.len_close();
        self.end_section_aim();
        self.end_plane_pick();
        if self.mechanism_picking() {
            self.light(None, cx);
        }
        self.freeform_finish(cx);
        self.end_pick_run();
        self.keep_section(cx);
        if self.inspect.card == Some(Card::Measure) {
            self.open_card(None, cx);
        }
        cx.notify();
        Ok(())
    }
}
