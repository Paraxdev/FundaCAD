//! A datum tool asking for the planes, edges and faces it follows: the pick under the pointer, the datum it would
//! make drawn before the last click, and Esc giving the last pick back.

#[cfg(test)]
#[path = "datum_refs_tests.rs"]
mod tests;

use glam::Vec3;
use gpui::*;
use serde_json::Value;

use super::datums::geom::Mark;
use super::popup_spot::face_centre;
use super::resolve::resolve;
use super::Viewport;
use crate::i18n;
use crate::selection::{Pick, PickKind};
use crate::sketch::Plane;
use crate::tools::datum::{self, Lies, Made};
use crate::tools::{self, Target};

/// The direction of `line` at its middle.
fn along(line: &[Vec3]) -> Option<Vec3> {
    let mut left = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() / 2.0;
    line.windows(2).find_map(|w| {
        left -= w[0].distance(w[1]);
        (left <= 0.0).then(|| (w[1] - w[0]).try_normalize())?
    })
}

impl Viewport {
    /// The running datum and the reference it asks for.
    fn datum_asks(&self) -> Option<(&Value, Target)> {
        let run = self.tool.as_ref()?;
        let f = tools::feature(self.doc()?, &run.feature)?;
        run.arm.filter(|t| datum::follows(f, t.field)).map(|t| (f, t))
    }

    /// Whether the armed pick of a datum takes a plane, so the planes of the Origin are there to click.
    pub(super) fn datum_asks_plane(&self) -> bool {
        let own = || self.running().zip(self.doc()).and_then(|(r, d)| tools::feature(d, &r.feature)?["type"].as_str());
        self.datum_asks().is_some_and(|(_, t)| t.kind == PickKind::Plane)
            || self.arm_takes_plane() && own() == Some("datumPlane")
    }

    fn datum_lies(&self, pick: &Pick) -> Option<Lies> {
        match pick {
            Pick::Plane { id } => self.plane_of(id).map(|p| Lies::Plane(p.origin, p.n)),
            Pick::Edge { body, edge, mid, .. } => {
                let line = self.picking.lines().get(self.scene.body_index(body)?)?.get(*edge as usize)?;
                Some(Lies::Line(Vec3::from(*mid).as_dvec3(), along(line)?.as_dvec3()))
            }
            Pick::Face { body, face, .. } => {
                if let Some(axis) = self.round_axis(pick) {
                    return Some(axis);
                }
                let b = self.scene.bodies.get(self.scene.body_index(body)?)?;
                let (_, n) = super::popup_spot::face_centre(b, *face)?;
                let at = super::gizmo::face_centre(b, *face)?;
                Some(Lies::Plane(at.as_dvec3(), n.as_dvec3().try_normalize()?))
            }
            _ => None,
        }
    }

    fn round_axis(&self, pick: &Pick) -> Option<Lies> {
        let ((lo, hi), axis, point) = self.round_run(pick)?;
        Some(Lies::Line(point + axis * ((lo + hi) / 2.0), axis))
    }

    /// Why `pick` cannot be what `t` of the datum `f` follows.
    fn datum_refuses(&self, f: &Value, t: &Target, pick: &Pick) -> Option<&'static str> {
        if let Err(why) = datum::takes(f, t, pick) {
            return Some(why);
        }
        let Pick::Face { .. } = pick else { return None };
        match (t.kind, self.flat_face(pick)) {
            (PickKind::Plane, false) => Some("tool.place.flatFace"),
            (PickKind::Face, true) => Some("tool.datum.flatNotRound"),
            (PickKind::Face, false) if self.round_axis(pick).is_none() => Some("tool.datum.notRound"),
            _ => None,
        }
    }

    /// Where the datum `f` lies with `last` for its reference `t`, None while another one is missing.
    fn datum_made(&self, f: &Value, t: &Target, last: &Pick) -> Option<Result<Made, &'static str>> {
        let need = &self.tool.as_ref()?.need;
        let mut on = Vec::new();
        for n in need {
            let held = match n.field == t.field {
                true => last.clone(),
                false => {
                    let held = resolve(&self.scene, self.picking.lines(), tools::at(f, n.field)?)?;
                    if self.same_face(&held, last) {
                        return Some(Err(datum::twice(f)));
                    }
                    held
                }
            };
            on.push(self.datum_lies(&held)?);
        }
        Some(datum::made(f, &on))
    }

    /// Lays the datum `f` on the references the selection gave it, or tells why they give none. Nothing is done while
    /// one of `need` is missing.
    pub fn datum_seat(&self, f: &mut Value, need: &[Target]) -> Result<(), &'static str> {
        if !need.first().is_some_and(|t| datum::follows(f, t.field)) {
            return Ok(());
        }
        let mut on = Vec::new();
        for t in need {
            let held = tools::at(f, t.field).and_then(|held| resolve(&self.scene, self.picking.lines(), held));
            let Some(held) = held else { return Ok(()) };
            if let Some(why) = self.datum_refuses(f, t, &held) {
                return Err(why);
            }
            let Some(lies) = self.datum_lies(&held) else { return Ok(()) };
            on.push(lies);
        }
        let made = datum::made(f, &on)?;
        datum::keep(f, made);
        Ok(())
    }

    /// Takes `pick` for the reference a datum asks for. False when none is asked for.
    pub(super) fn datum_take(&mut self, pick: &Pick, cx: &mut Context<Self>) -> bool {
        let Some((f, t)) = self.datum_asks() else { return false };
        let made = self.datum_made(f, &t, pick);
        let why = self.datum_refuses(f, &t, pick).or_else(|| made.and_then(Result::err));
        if let Some(why) = why {
            self.say(i18n::t(why), cx);
            return true;
        }
        let done = self.run_edit(
            |r, d| {
                let id = r.feature.clone();
                r.pick(d, datum::entry(&t, pick), None)?;
                let f = tools::value_mut(d, &id)?;
                datum::cache(f, &t, pick);
                if let Some(Ok(made)) = made {
                    datum::keep(f, made);
                }
                Ok(())
            },
            cx,
        );
        if let Some(Err(why)) = done {
            self.say(why, cx);
        }
        true
    }

    /// Esc gives back the reference taken last, and leaves the first one to the tool's Cancel.
    pub(super) fn datum_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((_, armed)) = self.datum_asks() else { return false };
        let (Some(run), Some(doc)) = (self.tool.as_ref(), self.doc()) else { return false };
        let Some(last) = datum::before(doc, &run.feature, &run.need, &armed) else { return false };
        self.run_edit(
            |r, d| {
                tools::set_target(d, &r.feature, last.field, Value::Null, false, true)?;
                r.picked.retain(|p| *p != last.field);
                r.set_arm(d, Some(last));
                Ok::<(), String>(())
            },
            cx,
        );
        true
    }

    /// What a click would take now, from the view or a lit row.
    fn datum_under(&self, t: &Target) -> Option<Pick> {
        let plane = |id: &String| Pick::Plane { id: id.clone() };
        let row = self.picking.lit_plane.as_ref().map(plane);
        match t.kind {
            PickKind::Edge => self.picking.lit_edge.or(self.picking.hover_edge).and_then(|(b, e)| self.edge_pick(b, e)),
            _ => {
                row.or_else(|| self.picking.hover_plane.as_ref().map(plane)).or_else(|| self.lit_row()).or_else(|| {
                    let (hit, _) = self.hover.as_ref()?;
                    let body = self.scene.bodies.get(hit.body)?.source.id.clone();
                    let (point, normal) = (hit.point.to_array(), hit.normal.to_array());
                    Some(Pick::Face { body, face: hit.face, point, normal })
                })
            }
        }
    }

    fn lit_row(&self) -> Option<Pick> {
        let (body, face) = self.highlight.clone()?;
        let (point, normal) = face_centre(self.scene.bodies.get(self.scene.body_index(&body)?)?, face)?;
        Some(Pick::Face { body, face, point: point.to_array(), normal: normal.to_array() })
    }

    /// The datum the pick under the pointer would make.
    pub(super) fn datum_ghost(&self) -> Option<Mark> {
        let (f, t) = self.datum_asks()?;
        let pick = self.datum_under(&t)?;
        if self.datum_refuses(f, &t, &pick).is_some() {
            return None;
        }
        let id = f["id"].as_str()?.to_string();
        Some(match self.datum_made(f, &t, &pick)?.ok()? {
            Made::Plane(at, n) => Mark::Plane { id, plane: Plane::from_spec(&datum::spec(at, n))? },
            Made::Axis(origin, dir) => Mark::Axis { id, origin, dir },
        })
    }
}
