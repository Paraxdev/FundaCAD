//! The toast a face drag leaves at the bottom centre: what the drag changed, and one click to flip between editing
//! the feature behind the face and adding a press-pull of that face instead.

#[cfg(test)]
#[path = "drag_chip_tests.rs"]
mod tests;

use fundacad_client::Doc;
use glam::Vec3;
use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Viewport;
use crate::i18n::{self, tr};
use crate::motion::{self, Wash};
use crate::plastic::{pin, Driver, Grip};
use crate::theme::{ActiveTheme, Theme, FLOAT_CHIP_RADIUS, FS_SMALL, S_1, S_2, S_3, W_SEMIBOLD};
use crate::timeline::labels::name_of;

/// One run of merged drags of a face.
pub(super) struct DragChip {
    /// The undo merge key of the run, the chip lives while that step is still open.
    pub key: String,
    /// The document before the run's first drag.
    pub before: Doc,
    pub first: Grip,
    /// The press-pull of the same face, when the drag edited a feature and the face is flat.
    pub alt: Option<Grip>,
    pub value: f64,
    pub flipped: bool,
    /// Where the face sat when the drag was let go.
    pub at: Vec3,
}

impl DragChip {
    fn travel(&self) -> f32 {
        self.first.travel(self.value)
    }

    /// The document with the run done the other way: from `before`, as a press-pull when it edited the original,
    /// and back again.
    pub fn flip_doc(&self) -> Result<Doc, String> {
        let mut doc = self.before.clone();
        match (self.flipped, &self.alt) {
            (true, _) => self.first.apply(&mut doc, self.value)?,
            (false, Some(alt)) => alt.apply(&mut doc, alt.value(self.travel()))?,
            (false, None) => return Err(i18n::t("viewport.chip.noDirect")),
        }
        Ok(doc)
    }

    /// The chip's words, naming features as they are in `now`.
    pub fn text(&self, now: &Doc) -> String {
        let shown = if self.flipped { self.alt.as_ref() } else { None };
        match shown {
            Some(alt) => {
                tr!("viewport.chip.added", feature = name_of(now, &alt.feature), mm = alt.value(self.travel()))
            }
            None if self.first.adds() => {
                tr!("viewport.chip.added", feature = name_of(now, &self.first.feature), mm = self.value)
            }
            None => {
                let (from, to) = self.span(now);
                tr!("viewport.chip.edited", what = self.what(now), from = from, to = to)
            }
        }
    }

    /// The edited number before and after: the face's value, or the parameter an expression rests on.
    fn span(&self, now: &Doc) -> (f64, f64) {
        let Driver::Free { name, .. } = &self.first.driver else { return (self.first.start, self.value) };
        let read = |d: &Doc| d.get("paramDefs").and_then(|p| p.get(name)?.get("value")?.as_f64());
        match (read(&self.before), read(now)) {
            (Some(a), Some(b)) => (a, b),
            _ => (self.first.start, self.value),
        }
    }

    fn what(&self, now: &Doc) -> String {
        match &self.first.driver {
            Driver::Field { feature, field } => format!("{} {field}", name_of(now, feature)),
            Driver::Param(name) | Driver::Pinned { name, .. } | Driver::Free { name, .. } => name.clone(),
        }
    }

    /// What the chip's Pin binds to a new parameter, None when a parameter already drives the size or the drag cut
    /// on past the extrude's start, where no one field holds it.
    pub fn pin_target(&self, now: &Doc) -> Option<pin::Target> {
        let g = if self.flipped { self.alt.as_ref()? } else { &self.first };
        if !self.flipped && self.first.through.is_some() && self.value * self.first.start < 0.0 {
            return None;
        }
        let t = pin::Target::of(now, g);
        t.driven_by(now).is_none().then_some(t)
    }
}

impl Viewport {
    /// After a released drag changed the document: a new chip, or the run's chip updated when the drag merged.
    pub(super) fn chip_after_drag(&mut self, merged: bool, run: DragChip) {
        if let Some(c) = self.chip.as_mut().filter(|c| merged && c.key == run.key && !c.flipped) {
            c.value = run.value;
            c.at = run.at;
            return;
        }
        self.chip = Some(run);
    }

    fn live_chip(&self) -> Option<&DragChip> {
        // A run that added a press-pull and dragged it back to zero has nothing left to name.
        self.chip.as_ref().filter(|c| {
            self.push.is_none()
                && self.undo.open_key() == Some(c.key.as_str())
                && (c.flipped || !c.first.adds() || c.value != 0.0)
        })
    }

    /// Redoes the run the other way, folded into the run's undo step.
    pub(super) fn flip_chip(&mut self, cx: &mut Context<Self>) {
        self.blend_settle();
        if self.blend.is_some() || self.tool.is_some() {
            return;
        }
        let Some(c) = self.live_chip() else { return };
        let doc = match c.flip_doc() {
            Ok(doc) => doc,
            Err(e) => {
                self.refuse(e, cx);
                cx.notify();
                return;
            }
        };
        let key = c.key.clone();
        let Some(session) = self.session.as_mut() else { return };
        let before = session.doc.clone();
        match session.edit(move |d| {
            d.clone_from(&doc);
            Ok(())
        }) {
            Ok(Some(_)) => {
                self.win.changes += 1;
                self.undo.record(before, Some(key), None);
            }
            Ok(None) => {}
            Err(e) => {
                self.refuse(e, cx);
                cx.notify();
                return;
            }
        }
        if let Some(c) = self.chip.as_mut() {
            c.flipped = !c.flipped;
        }
        self.message = None;
        self.follow_edited_faces();
        self.reach = None;
        self.hover = None;
        cx.notify();
    }

    pub(super) fn pin_chip(&mut self, cx: &mut Context<Self>) {
        let t = self.live_chip().zip(self.doc()).and_then(|(c, now)| c.pin_target(now));
        if let Some(t) = t {
            self.pin(&t, cx);
        }
    }

    pub(super) fn chip_text(&self) -> Option<String> {
        Some(self.live_chip()?.text(self.doc()?))
    }

    /// Sits where toasts do, in the free stretch above the status line, so it never covers the face the next drag grabs.
    pub(super) fn chip_layer(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.live_chip()?;
        let t = cx.theme().clone();
        let flip = c.alt.as_ref().map(|_| {
            let label = i18n::t(if c.flipped { "viewport.chip.toOriginal" } else { "viewport.chip.toDirect" });
            let b = button(&t, "drag-chip-flip", "mirror", label)
                .on_click(cx.listener(|this, _, _, cx| this.flip_chip(cx)));
            motion::hover_wash("drag-chip-flip-wash", b, Wash::bg(t.control_edge))
        });
        let win = window.viewport_size();
        let b = self.win.bounds;
        let (left, right) = crate::shell::status::span(crate::shell::stage_w(window));
        let right = right + crate::shell::dock_reserved();
        let clear = crate::shell::tool_chrome::pill::prompt_clear(win.height / px(1.));
        let bottom = px(64.).max(crate::shell::status::reach()).max(px(clear));
        let chip = crate::ui::chip(&t)
            .id("drag-chip")
            .py(px(S_1))
            .pl(px(S_3))
            .pr(px(if flip.is_some() { S_1 } else { S_3 }))
            .flex()
            .items_center()
            .gap(px(S_2))
            .text_size(px(FS_SMALL))
            .text_color(t.text)
            .whitespace_nowrap()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(c.text(self.doc()?))
            .when_some(flip, |d, b| d.child(b));
        Some(
            div()
                .absolute()
                .left(px(left) - b.origin.x)
                .right(px(right) - (win.width - b.origin.x - b.size.width))
                .bottom(bottom - (win.height - b.origin.y - b.size.height))
                .flex()
                .justify_center()
                .child(chip)
                .into_any_element(),
        )
    }
}

fn button(t: &Theme, id: &'static str, glyph: &str, label: String) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(22.))
        .px(px(S_2))
        .flex()
        .items_center()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .bg(t.field_bg)
        .text_color(t.accent)
        .font_weight(W_SEMIBOLD)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .gap(px(S_1))
        .child(crate::ui::icon(glyph, 14., t.accent))
        .child(label)
}
