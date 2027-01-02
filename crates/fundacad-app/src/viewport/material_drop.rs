//! FC1's materialDrag.ts: a library tile dragged onto the model dresses what it lands on.

#[cfg(test)]
#[path = "material_drop_tests.rs"]
mod tests;

use std::time::Duration;

use fundacad_client::Doc;
use gpui::*;

use super::renderer::WHOLE;
use super::{material, Hit, Viewport};
use crate::i18n::{t as t_, t_with};
use crate::overlay::{self, Toast};
use crate::theme::{ActiveTheme as _, FLOAT_CHIP_RADIUS, FS_SMALL, R_PILL, S_0, S_1, S_2, S_3, S_4};
use crate::ui::{icon, text};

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
    face_bands(fields).find(|ids| ids.contains(&face)).unwrap_or_else(|| vec![face])
}

/// Every such run of a body.
pub(super) fn face_bands(fields: &serde_json::Map<String, serde_json::Value>) -> impl Iterator<Item = Vec<u32>> + '_ {
    let count = fields.get("faceCount").and_then(serde_json::Value::as_u64);
    let runs = fields.get("faceBands").and_then(serde_json::Value::as_array).into_iter().flatten();
    runs.filter_map(serde_json::Value::as_array).filter_map(move |run| {
        let ids: Option<Vec<u32>> =
            run.iter().map(|v| v.as_u64().filter(|&i| count.is_none_or(|c| i < c)).map(|i| i as u32)).collect();
        let mut ids = ids.filter(|ids| ids.len() >= 2)?;
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    })
}

pub fn knows(doc: &Doc, id: &str) -> bool {
    material::holds(doc, id)
}

/// Writes `id` on every face of `bodies`, their faces' own materials cleared.
pub fn whole_body(doc: &mut Doc, bodies: &[String], id: &str) {
    if knows(doc, id) {
        material::assign(doc, bodies, Some(id));
        material::clear_faces(doc, bodies);
    }
}

/// Whether a face of `bodies` that `exists` has a material of its own that `id` on the body will not cover.
/// Note: a rebuild can leave materials on face numbers the body no longer has.
pub fn keeps_own(doc: &Doc, bodies: &[String], id: &str, exists: impl Fn(&str, u32) -> bool) -> bool {
    let faces = doc.get(material::FACE_KEY).and_then(serde_json::Value::as_object);
    let worn = material::Worn::new(doc);
    faces
        .into_iter()
        .flatten()
        .filter_map(|(k, _)| material::parse_face_key(k))
        .filter(|&(b, f)| bodies.iter().any(|x| x == b) && exists(b, f))
        .any(|(b, f)| worn.face(b, f).is_some_and(|own| own != id))
}

/// How often the ghost looks at Shift and Alt, a key alone redraws nothing while a drag runs.
const KEY_POLL: Duration = Duration::from_millis(40);

pub struct Ghost {
    pub carried: MaterialCarried,
    pub scope: DropScope,
    watching: bool,
}

impl Ghost {
    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.watching, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(KEY_POLL).await;
            let looked = this.update_in(cx, |g, window, _| {
                if scope_for(&window.modifiers()) != g.scope {
                    window.refresh();
                }
            });
            if looked.is_err() {
                break;
            }
        })
        .detach();
    }
}

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.watch(window, cx);
        self.scope = scope_for(&window.modifiers());
        let t = cx.theme();
        let (glyph, words) = match self.scope {
            DropScope::Face => ("face", t_("selectionTarget.face")),
            DropScope::Body => ("body", t_with("render.mat.wholeBody", &[("n", 1.into())])),
        };
        div()
            .debug_selector(|| format!("material-ghost-{glyph}"))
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
            .child(div().size(px(S_3 + S_0)).flex_none().rounded(px(R_PILL)).bg(rgb(self.carried.color)))
            .child(text(t, FS_SMALL).child(self.carried.name.clone()))
            .child(div().flex_none().ml(px(S_1)).child(icon(glyph, S_4, t.text_dim)))
            .child(text(t, FS_SMALL).text_color(t.text_dim).child(words))
    }
}

thread_local! {
    /// The active drag holds the only strong handle, so this upgrades exactly while a material drag runs.
    static IN_FLIGHT: std::cell::RefCell<Option<WeakEntity<Ghost>>> = const { std::cell::RefCell::new(None) };
}

pub fn ghost(c: &MaterialCarried, cx: &mut App) -> Entity<Ghost> {
    let g = cx.new(|_| Ghost { carried: c.clone(), scope: DropScope::Face, watching: false });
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
        match self.prop_on_ray(origin, dir) {
            Some(prop) => Some((self.scene.bodies.len() + prop, WHOLE)),
            None => drop_target(self.pick_ray(origin, dir).as_ref(), scope_for(m)),
        }
    }

    pub(super) fn material_over(&mut self, position: Point<Pixels>, m: &Modifiers, cx: &mut Context<Self>) {
        let aim = self.material_aim_at(position, m);
        if aim != self.material_aim {
            self.material_aim = aim;
            cx.notify();
        }
    }

    /// Shift or Alt pressed or let go with the pointer at rest.
    pub(super) fn material_reaim(&mut self, position: Point<Pixels>, m: &Modifiers, cx: &mut Context<Self>) {
        let other = |(_, face): (usize, u32)| (face == WHOLE) != (scope_for(m) == DropScope::Body);
        if self.material_aim.is_some_and(other) {
            self.material_over(position, m, cx);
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
        let Some(b) = super::props::body_at(&self.scene, &self.win.props, body) else { return };
        let faces = (face != WHOLE).then(|| face_band(&b.source.fields, face));
        let written = faces.clone();
        let (body, id) = (b.source.id.clone(), c.id.clone());
        if !self.doc().is_some_and(|d| knows(d, &id)) {
            return;
        }
        let (on, put) = (body.clone(), id.clone());
        let edited = self.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                dress(d, &on, faces.as_deref(), &put);
                Ok(())
            },
            cx,
        );
        match (edited, written) {
            (Err(e), _) => log::warn!("material: drop not applied: {e}"),
            (Ok(_), Some(faces)) => {
                let faces: Vec<(String, u32)> = faces.into_iter().map(|f| (body.clone(), f)).collect();
                self.say_on_faces(&faces, &id, cx);
            }
            (Ok(_), None) => self.say_faces_kept(&[body], &id, cx),
        }
    }

    fn face_count(&self, body: &str) -> Option<u64> {
        self.bodies().iter().find(|b| b.id == body)?.fields.get("faceCount")?.as_u64()
    }

    /// Whether `body` is on the model and has a face of that number.
    pub fn has_face(&self, body: &str, face: u32) -> bool {
        self.bodies().iter().any(|b| b.id == body) && self.face_count(body).is_none_or(|n| u64::from(face) < n)
    }

    /// Says a material went on part of a body, with the way to the whole body. False when no body was only partly
    /// dressed, so nothing was said.
    pub fn say_on_faces(&mut self, faces: &[(String, u32)], id: &str, cx: &mut Context<Self>) -> bool {
        let mut bodies: Vec<String> = Vec::new();
        for (b, _) in faces {
            if !bodies.contains(b) {
                bodies.push(b.clone());
            }
        }
        let part = bodies.iter().any(|body| {
            self.face_count(body).is_none_or(|n| (faces.iter().filter(|f| &f.0 == body).count() as u64) < n)
        });
        let Some(entry) = material::entry(self.doc(), id).filter(|_| part) else { return false };
        let name = material::name_of(&entry).to_string();
        let message = t_with("render.mat.wentOn", &[("n", faces.len().into()), ("name", name.into())]);
        let label = t_with("render.mat.wholeBody", &[("n", bodies.len().into())]);
        let (view, document, id) = (cx.weak_entity(), self.document_identity(), id.to_string());
        let toast = Toast::info(message).with_action("body", label, move |_, cx| {
            view.update(cx, |v, cx| {
                if v.document_identity() != document {
                    return;
                }
                let id = id.clone();
                v.material_step(bodies.clone(), move |d, bodies| whole_body(d, bodies, &id), cx);
            })
            .ok();
        });
        overlay::toast(cx, toast);
        true
    }

    /// Says a material put on `bodies` left faces wearing their own, with the way to clear them.
    pub fn say_faces_kept(&mut self, bodies: &[String], id: &str, cx: &mut Context<Self>) {
        if !self.doc().is_some_and(|d| keeps_own(d, bodies, id, |b, f| self.has_face(b, f))) {
            return;
        }
        let (view, document, bodies) = (cx.weak_entity(), self.document_identity(), bodies.to_vec());
        let toast =
            Toast::info(t_("render.mat.facesKeep")).with_action("minus", t_("render.mat.clearFaces"), move |_, cx| {
                view.update(cx, |v, cx| {
                    if v.document_identity() == document {
                        v.material_step(bodies.clone(), material::clear_faces, cx);
                    }
                })
                .ok();
            });
        overlay::toast(cx, toast);
    }

    fn material_step(
        &mut self,
        mut bodies: Vec<String>,
        f: impl Fn(&mut Doc, &[String]) + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        let props = self.prop_ids();
        bodies.retain(|id| props.contains(id) || self.bodies().iter().any(|b| &b.id == id));
        if bodies.is_empty() {
            return;
        }
        let edited = self.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                f(d, &bodies);
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: not applied to the body: {e}");
        }
    }
}
