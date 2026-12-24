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

/// Writes `id` on `faces` of `body`, or on the whole body for None. False and untouched when the library has no
/// such material, since the writers take an unknown id as a removal. A body drop leaves its faces' own materials.
pub fn dress(doc: &mut Doc, body: &str, faces: Option<&[u32]>, id: &str) -> bool {
    if !knows(doc, id) {
        return false;
    }
    match faces {
        None => material::assign(doc, &[body.to_string()], Some(id)),
        Some(faces) => {
            let faces: Vec<(String, u32)> = faces.iter().map(|f| (body.to_string(), *f)).collect();
            material::assign_faces(doc, &faces, Some(id));
        }
    }
    true
}

/// viewport.ts localFaceBand over faceBands.ts: the run of faces the engine found to be one surface that `face` is
/// in, ascending, else `face` alone. A run reaching past the body's faces is ignored, as bandIndex drops it.
pub fn face_band(fields: &serde_json::Map<String, serde_json::Value>, face: u32) -> Vec<u32> {
    let count = fields.get("faceCount").and_then(serde_json::Value::as_u64);
    let runs = fields.get("faceBands").and_then(serde_json::Value::as_array).into_iter().flatten();
    for run in runs.filter_map(serde_json::Value::as_array) {
        let ids: Option<Vec<u32>> =
            run.iter().map(|v| v.as_u64().filter(|&i| count.is_none_or(|c| i < c)).map(|i| i as u32)).collect();
        let Some(mut ids) = ids.filter(|ids| ids.len() >= 2 && ids.contains(&face)) else { continue };
        ids.sort_unstable();
        ids.dedup();
        return ids;
    }
    vec![face]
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
            .squircle()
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
        if !self.win.bounds.contains(&position) {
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
        let faces = (face != WHOLE).then(|| face_band(&b.source.fields, face));
        let (body, id) = (b.source.id.clone(), c.id.clone());
        if !self.doc().is_some_and(|d| knows(d, &id)) {
            return;
        }
        let edited = self.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                dress(d, &body, faces.as_deref(), &id);
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: drop not applied: {e}");
        }
    }
}
