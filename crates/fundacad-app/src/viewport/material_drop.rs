//! FC1's materialDrag.ts: a library tile dragged onto the model dresses what it lands on.

#[cfg(test)]
#[path = "material_drop_tests.rs"]
mod tests;

use fundacad_client::Doc;
use gpui::*;

use super::renderer::WHOLE;
use super::{material, Hit, Viewport};
use crate::i18n::t as t_;
use crate::theme::{ActiveTheme as _, FLOAT_CHIP_RADIUS, FS_SMALL, R_PILL, S_0, S_1, S_2, S_3};
use crate::ui::text;

#[derive(Clone, Debug, PartialEq)]
pub struct MaterialCarried {
    pub id: String,
    pub name: SharedString,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropScope {
    Face,
    Body,
}

pub fn scope_for(m: &Modifiers) -> DropScope {
    if m.shift || m.alt {
        DropScope::Body
    } else {
        DropScope::Face
    }
}

/// The (body, face) a drop would dress, the face `WHOLE` for the body.
pub fn drop_target(hit: Option<&Hit>, scope: DropScope) -> Option<(usize, u32)> {
    let hit = hit?;
    Some((hit.body, if scope == DropScope::Face { hit.face } else { WHOLE }))
}

/// Writes `id` on `body`, or on its face `face` unless that is `WHOLE`. False and untouched when the library has no
/// such material, since the writers take an unknown id as a removal. A body drop leaves its faces' own materials.
pub fn dress(doc: &mut Doc, body: &str, face: u32, id: &str) -> bool {
    if !knows(doc, id) {
        return false;
    }
    if face == WHOLE {
        material::assign(doc, &[body.to_string()], Some(id));
    } else {
        material::assign_faces(doc, &[(body.to_string(), face)], Some(id));
    }
    true
}

pub fn knows(doc: &Doc, id: &str) -> bool {
    material::library(Some(doc)).iter().any(|m| material::id_of(m) == Some(id))
}

pub struct Ghost(pub MaterialCarried);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme();
        div()
            .flex()
            .items_center()
            .gap(px(S_1))
            .px(px(S_2))
            .py(px(S_1))
            .border_1()
            .border_color(t.line)
            .rounded(px(FLOAT_CHIP_RADIUS))
            .bg(t.panel_2)
            .child(div().size(px(S_3 + S_0)).flex_none().rounded(px(R_PILL)).bg(rgb(self.0.color)))
            .child(text(t, FS_SMALL).child(self.0.name.clone()))
    }
}

thread_local! {
    /// The active drag holds the only strong handle, so this upgrades exactly while a material drag runs.
    static IN_FLIGHT: std::cell::RefCell<Option<WeakEntity<Ghost>>> = const { std::cell::RefCell::new(None) };
}

pub fn ghost(c: &MaterialCarried, cx: &mut App) -> Entity<Ghost> {
    let g = cx.new(|_| Ghost(c.clone()));
    IN_FLIGHT.set(Some(g.downgrade()));
    g
}

pub fn in_flight() -> bool {
    IN_FLIGHT.with_borrow(|w| w.as_ref().is_some_and(|w| w.upgrade().is_some()))
}

/// Esc drops a material drag in flight; keys go to the focused dock, not the view, so this listens app wide.
pub fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    let v = viewport.downgrade();
    cx.intercept_keystrokes(move |e, window, cx| {
        if e.keystroke.key == "escape" && in_flight() && cx.stop_active_drag(window) {
            cx.stop_propagation();
            v.update(cx, |v, cx| v.material_aim_clear(cx)).ok();
            window.refresh();
        }
    })
    .detach();
}

impl Viewport {
    fn material_aim_at(&self, position: Point<Pixels>, m: &Modifiers) -> Option<(usize, u32)> {
        if !self.bounds.contains(&position) {
            return None;
        }
        let (origin, dir) = self.ray_at(position);
        drop_target(self.pick_ray(origin, dir).as_ref(), scope_for(m))
    }

    pub(super) fn material_over(&mut self, position: Point<Pixels>, m: &Modifiers, cx: &mut Context<Self>) {
        let aim = self.material_aim_at(position, m);
        if aim != self.material_aim {
            self.material_aim = aim;
            cx.notify();
        }
    }

    pub(super) fn material_aim_clear(&mut self, cx: &mut Context<Self>) {
        if self.material_aim.take().is_some() {
            cx.notify();
        }
    }

    /// Lands on the aim the drag moves last lit, so what the drop dresses is what the highlight showed.
    pub(super) fn material_drop(&mut self, c: &MaterialCarried, cx: &mut Context<Self>) {
        let aim = self.material_aim;
        self.material_aim_clear(cx);
        let Some((body, face)) = aim else { return };
        let Some(b) = self.scene.bodies.get(body) else { return };
        let (body, id) = (b.source.id.clone(), c.id.clone());
        if !self.doc().is_some_and(|d| knows(d, &id)) {
            return;
        }
        let edited = self.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                dress(d, &body, face, &id);
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: drop not applied: {e}");
        }
    }
}
