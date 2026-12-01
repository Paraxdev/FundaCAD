//! FundaCAD 1's probe and placing in panels.ts: "Read a point" and its pins on the coloured body, the weakest spot's
//! pin, and spots placed on the body by a click for supports and loads.

use std::sync::Arc;

use fundacad_client::Body;
use serde_json::{json, Value};

use super::arrows::load_arrows;
use super::model::{defaults, Setup, LOAD_COLOR};
use super::pins::pin_axes;
use super::verdict::{probe_label, weak_spot_label};
use super::view::Colours;
use super::{StressPanel, Target};
use crate::shell::view_controls::units::unit;
use crate::viewport::scene::bodies_box;
use crate::viewport::stress_overlay::arrows::LoadArrow;
use crate::viewport::stress_overlay::pick::{reading, Reading, SurfacePoint};
use crate::viewport::stress_overlay::pins::PinAxis;
use crate::viewport::stress_overlay::probe::{Event, Mark, Mode, Spot};
use crate::viewport::stress_overlay::round_sig;
use gpui::Context;

/// A point pinned on the coloured body and the readout taken there.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub id: u32,
    pub at: SurfacePoint,
    pub label: String,
}

fn label(r: Reading) -> String {
    probe_label(r.von_mises, r.deflection, unit())
}

/// A new spot's radius on a body with this bounding box diagonal, mm.
pub fn default_spot_radius(diagonal: f64) -> f64 {
    if !diagonal.is_finite() || diagonal <= 0. {
        return defaults::RADIUS;
    }
    round_sig(diagonal / 20., 2).max(0.5)
}

/// The radius of the last spot placed, as the next is usually meant the same size.
pub fn last_radius(s: &Setup) -> Option<f64> {
    let spots = s.supports.iter().flat_map(|x| &x.spots).chain(s.loads.iter().flat_map(|l| &l.spots));
    spots.filter_map(|v| v.get("radius").and_then(Value::as_f64)).filter(|r| r.is_finite() && *r > 0.).last()
}

pub fn row_spots(s: &mut Setup, target: Target) -> Option<&mut Vec<Value>> {
    match target {
        Target::Support(id) => s.supports.iter_mut().find(|x| x.id == id).map(|x| &mut x.spots),
        Target::Load(id) => s.loads.iter_mut().find(|l| l.id == id).map(|l| &mut l.spots),
    }
}

fn color(s: &Setup, target: Target) -> u32 {
    match target {
        Target::Support(id) => s.supports.iter().find(|x| x.id == id).map_or(LOAD_COLOR, |x| x.kind.color()),
        Target::Load(_) => LOAD_COLOR,
    }
}

fn v3(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    let n: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
    (n.len() == 3).then(|| [n[0], n[1], n[2]])
}

/// Every spot of the setup as the view rings it, a spot without a normal facing up, with its row and place there.
fn placed(s: &Setup) -> Vec<(Target, usize, Spot)> {
    let rows = s
        .supports
        .iter()
        .map(|x| (Target::Support(x.id), x.kind.color(), &x.spots))
        .chain(s.loads.iter().map(|l| (Target::Load(l.id), LOAD_COLOR, &l.spots)));
    let mut out = Vec::new();
    for (target, color, spots) in rows {
        for (i, v) in spots.iter().enumerate() {
            let (Some(at), Some(radius)) = (v3(v.get("at")), v.get("radius").and_then(Value::as_f64)) else {
                continue;
            };
            if radius.is_finite() && radius > 0. {
                out.push((target, i, Spot { at, normal: v3(v.get("normal")).unwrap_or([0., 0., 1.]), radius, color }));
            }
        }
    }
    out
}

pub fn spot_rings(s: &Setup) -> Vec<Spot> {
    placed(s).into_iter().map(|p| p.2).collect()
}

/// Whose each of `spot_rings` is, in the same order.
pub fn spot_owners(s: &Setup) -> Vec<(Target, usize)> {
    placed(s).into_iter().map(|p| (p.0, p.1)).collect()
}

/// The analysed body among the bodies `shown`, which the spots, their rims and the arrows stand on. None while it is
/// hidden or gone, which hides them all as panels.ts glyphModel does.
pub fn analysed(s: &Setup, shown: Vec<Arc<Body>>) -> Option<Arc<Body>> {
    let id = s.body.as_deref()?;
    shown.into_iter().find(|b| b.id == id)
}

/// What the view draws for the setup on the analysed body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyphs {
    pub arrows: Vec<LoadArrow>,
    pub pins: Vec<PinAxis>,
}

/// The load arrows and pinned axes on `body` as the model last built it, worked out again only when the setup or the
/// body changes, as the view's every redraw asks for them.
pub fn glyphs_of(cache: &mut Option<(Setup, Arc<Body>, Glyphs)>, s: &Setup, body: Arc<Body>) -> Glyphs {
    if let Some((setup, on, glyphs)) = cache {
        if setup == s && Arc::ptr_eq(on, &body) {
            return glyphs.clone();
        }
    }
    let glyphs = Glyphs { arrows: load_arrows(s, Some(&body)), pins: pin_axes(s, Some(&body)) };
    *cache = Some((s.clone(), body, glyphs.clone()));
    glyphs
}

impl StressPanel {
    /// Whether the weakest spot's pin is in the view, which the verdict then points at.
    pub(super) fn weak_marked(&self) -> bool {
        self.open && self.drawn.colours == Colours::Shown && self.drawn.weak.is_some() && self.result.is_some()
    }

    /// Hands the view the mode, the pins and the spots for the panel as it is.
    pub(super) fn sync_marks(&mut self, cx: &mut Context<Self>) {
        if self.drawn.colours == Colours::None {
            self.pins.clear();
            self.probe = false;
        }
        let setup = self.setup.as_ref();
        let mode = match (self.open, self.probe, self.placing, setup) {
            (true, true, _, _) => Mode::Probe,
            (true, false, Some(t), Some(s)) => {
                Mode::Placing { color: color(s, t), radius: self.spot_radius(s.body.as_deref(), cx) }
            }
            _ => Mode::Off,
        };
        let mut marks = Vec::new();
        if self.open && self.drawn.colours == Colours::Shown {
            marks.extend(self.pins.iter().map(|p| Mark { at: p.at, label: p.label.clone(), weak: false }));
            if let (Some(at), true) = (self.drawn.weak, self.weak_marked()) {
                let sf = self.result.as_ref().and_then(|r| r.safety);
                marks.push(Mark { at, label: weak_spot_label(sf), weak: true });
            }
        }
        let shown =
            setup.filter(|_| self.open).and_then(|s| Some((s, analysed(s, self.viewport.read(cx).shown_bodies())?)));
        let spots = shown.as_ref().map(|(s, _)| spot_rings(s)).unwrap_or_default();
        let glyphs = shown.map_or_else(Glyphs::default, |(s, body)| glyphs_of(&mut self.glyphs_for, s, body));
        self.viewport.update(cx, |v, cx| {
            v.set_stress_mode(mode, label, cx);
            v.set_stress_marks(marks, cx);
            v.set_stress_spots(spots, cx);
            v.set_stress_arrows(glyphs.arrows, cx);
            v.set_stress_pins(glyphs.pins, cx);
        });
    }

    fn say(&self, line: &str, cx: &mut Context<Self>) {
        let line = line.to_string();
        self.viewport.update(cx, |v, cx| v.say(line, cx));
    }

    /// Probe mode needs the colours, so turning it on puts them back and stops placing.
    pub(super) fn set_probe(&mut self, on: bool, cx: &mut Context<Self>) {
        if on && !self.open {
            return;
        }
        if on && self.drawn.colours == Colours::None {
            return self.say("Stress: run the analysis first, then probe its result", cx);
        }
        if on {
            self.placing = None;
            if self.drawn.colours != Colours::Shown {
                self.set_colours(true, cx);
            }
        }
        self.probe = on;
        self.sync_marks(cx);
        cx.notify();
    }

    /// The next click on the body puts a spot there for `target`, placing it again stops. The colours come off first,
    /// as the click is on the body.
    pub(super) fn place(&mut self, target: Target, cx: &mut Context<Self>) {
        if self.placing == Some(target) {
            return self.stop_placing(cx);
        }
        if !self.open {
            return;
        }
        let Some(s) = self.setup.as_mut() else { return };
        if row_spots(s, target).is_none() {
            return;
        }
        self.probe = false;
        if self.drawn.colours == Colours::Shown {
            self.set_colours(false, cx);
        }
        self.placing = Some(target);
        self.sync_marks(cx);
        cx.notify();
    }

    pub(super) fn stop_placing(&mut self, cx: &mut Context<Self>) {
        if self.placing.take().is_some() {
            self.sync_marks(cx);
            cx.notify();
        }
    }

    pub(super) fn remove_pin(&mut self, id: u32, cx: &mut Context<Self>) {
        self.pins.retain(|p| p.id != id);
        self.sync_marks(cx);
        cx.notify();
    }

    pub(super) fn remove_spot(&mut self, target: Target, index: usize, cx: &mut Context<Self>) {
        self.fields.retain(|k, _| !matches!(k, super::Key::Radius(t, _) if *t == target));
        self.edit(
            move |s| {
                if let Some(spots) = row_spots(s, target).filter(|v| index < v.len()) {
                    spots.remove(index);
                }
            },
            cx,
        );
    }

    /// The radius a new spot gets on `body`: the last one placed, else one in proportion to the body.
    fn spot_radius(&self, body: Option<&str>, cx: &Context<Self>) -> f64 {
        let Some(s) = &self.setup else { return defaults::RADIUS };
        if let Some(r) = last_radius(s) {
            return r;
        }
        let v = self.viewport.read(cx);
        let body = body.and_then(|id| v.bodies().iter().find(|b| b.id == id));
        let diagonal = body
            .and_then(|b| bodies_box(std::iter::once(b.as_ref())))
            .map_or(f64::NAN, |(lo, hi)| f64::from(lo.distance(hi)));
        default_spot_radius(diagonal)
    }

    /// Takes the clicks the view queued for the panel.
    pub(super) fn take_events(&mut self, cx: &mut Context<Self>) {
        let events = self.viewport.update(cx, |v, _| v.take_stress_events());
        if events.is_empty() {
            return;
        }
        for e in events {
            match e {
                Event::Pin(at) if self.probe => {
                    let Some(r) = self.drawn.mesh().and_then(|m| reading(m, at)) else { continue };
                    let id = self.pins.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                    self.pins.push(Pin { id, at, label: label(r) });
                }
                Event::Place { body, at, normal, more } => self.place_at(body, at, normal, more, cx),
                Event::Pin(_) => {}
            }
        }
        self.sync_marks(cx);
        cx.notify();
    }

    fn place_at(&mut self, body: String, at: [f64; 3], normal: [f64; 3], more: bool, cx: &mut Context<Self>) {
        let (Some(target), Some(s)) = (self.placing, self.setup.as_ref()) else { return };
        if let Some(analysed) = s.body.as_ref().filter(|b| **b != body) {
            let on_model = self.viewport.read(cx).bodies().iter().any(|b| &b.id == analysed);
            return self.say(
                if on_model {
                    "Stress: that is another body than the one analysed, click the analysed body"
                } else {
                    "Stress: the body analysed is not on the current model, pick another body first"
                },
                cx,
            );
        }
        let radius = self.spot_radius(Some(&body), cx);
        self.edit(
            move |s| {
                s.body.get_or_insert(body);
                if let Some(spots) = row_spots(s, target) {
                    spots.push(json!({"at": at, "radius": radius, "normal": normal}));
                }
            },
            cx,
        );
        if !more {
            self.placing = None;
        }
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
