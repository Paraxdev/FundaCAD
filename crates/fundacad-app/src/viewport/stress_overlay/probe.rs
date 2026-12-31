//! The Stress panel's marks in the view, from FundaCAD 1's stressGlyphs.ts: the hover readout and pinned points on the
//! coloured body, the weakest spot's pin, the spots of supports and loads as rings, and the ring that follows the
//! cursor while a spot is placed. A click in probe or placing mode is the panel's, queued for it to take.

use glam::{Vec2, Vec3};
use gpui::*;

use super::pick::{self, Reading, SurfacePoint};
use crate::selection::Mods;
use crate::theme::Theme;
use crate::viewport::{OverlayKind, Viewport};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Off,
    /// Hover reads the coloured body, a click pins the point.
    Probe,
    /// A click on a body places a spot of `radius` mm, drawn in `color`.
    Placing { color: u32, radius: f64 },
}

/// A pinned point, or the weakest spot.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: SurfacePoint,
    pub label: String,
    pub weak: bool,
}

/// A support's or a load's spot, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub at: [f64; 3],
    pub normal: [f64; 3],
    pub radius: f64,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Pin(SurfacePoint),
    /// A click on body `body` while placing, `more` with Shift held to place another after it.
    Place {
        body: String,
        at: [f64; 3],
        normal: [f64; 3],
        more: bool,
    },
}

#[derive(Default)]
pub struct Probing {
    mode: Mode,
    /// Words a reading for the hover readout.
    label: Option<fn(Reading) -> String>,
    marks: Vec<Mark>,
    spots: Vec<Spot>,
    /// The hover readout and where the cursor is, in view pixels.
    cursor: Option<(Vec2, String)>,
    /// Where a spot would land: point and normal.
    preview: Option<(Vec3, Vec3)>,
    events: Vec<Event>,
}

impl Probing {
    pub(super) fn spots(&self) -> &[Spot] {
        &self.spots
    }

    pub(super) fn mode(&self) -> Mode {
        self.mode
    }
}

const PIN_R: f32 = 3.5;
const RING_SIDES: usize = 40;

/// Points of a circle of `radius` about `at` across `normal`.
pub fn ring(at: Vec3, normal: Vec3, radius: f32) -> Vec<Vec3> {
    let n = normal.try_normalize().unwrap_or(Vec3::Z);
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let mut pts: Vec<Vec3> = (0..RING_SIDES)
        .map(|k| {
            let a = k as f32 / RING_SIDES as f32 * std::f32::consts::TAU;
            at + (u * a.cos() + v * a.sin()) * radius
        })
        .collect();
    pts.push(pts[0]);
    pts
}

fn v3(a: [f64; 3]) -> Vec3 {
    Vec3::new(a[0] as f32, a[1] as f32, a[2] as f32)
}

fn hex(c: u32) -> Hsla {
    Hsla::from(rgb(c))
}

/// Four decimals, so a spot saved from a click reads back the same.
fn round4(v: f32) -> f64 {
    (f64::from(v) * 1e4).round() / 1e4 + 0.
}

pub(super) fn pill(t: &Theme, text: String) -> Div {
    div()
        .absolute()
        .px_1()
        .rounded(px(crate::theme::R_SM))
        .squircle()
        .bg(t.float_bg_solid.fade(0.85))
        .text_size(crate::prefs::label_size::font(crate::theme::FS_SMALL))
        .text_color(t.text)
        .whitespace_nowrap()
        .child(text)
}

impl Viewport {
    pub fn set_stress_mode(&mut self, mode: Mode, label: fn(Reading) -> String, cx: &mut Context<Self>) {
        let p = &mut self.stress.probe;
        p.label = Some(label);
        if p.mode != mode {
            p.mode = mode;
            p.cursor = None;
            p.preview = None;
            cx.notify();
        }
    }

    pub fn set_stress_marks(&mut self, marks: Vec<Mark>, cx: &mut Context<Self>) {
        if self.stress.probe.marks != marks {
            self.stress.probe.marks = marks;
            cx.notify();
        }
    }

    pub fn set_stress_spots(&mut self, spots: Vec<Spot>, cx: &mut Context<Self>) {
        if self.stress.probe.spots != spots {
            self.stress.probe.spots = spots;
            self.rims_follow_spots();
            cx.notify();
        }
    }

    /// The clicks made for the panel since it last asked.
    pub fn take_stress_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.stress.probe.events)
    }

    /// Takes the hover readout off, true when there was one.
    pub(in crate::viewport) fn stress_readout_off(&mut self) -> bool {
        self.stress.probe.cursor.take().is_some()
    }

    pub(in crate::viewport) fn stress_takes_click(&self) -> bool {
        self.stress.probe.mode != Mode::Off
    }

    fn stress_point(&self, position: Point<Pixels>) -> Option<SurfacePoint> {
        let (mesh, scale) = self.stress_shown()?;
        let (origin, dir) = self.ray_at(position);
        pick::pick_surface(mesh, scale, origin, dir, |q| !self.clipped(q)).map(|(_, p)| p)
    }

    /// Updates the readout or the spot preview under the cursor, false when neither is wanted.
    pub(in crate::viewport) fn stress_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        match self.stress.probe.mode {
            Mode::Off => return false,
            Mode::Probe => {
                let label = self.stress.probe.label.unwrap_or(|_| String::new());
                let read = self
                    .stress_point(position)
                    .and_then(|p| pick::reading(self.stress_shown()?.0, p))
                    .map(|r| (self.local(position), label(r)));
                self.stress.probe.cursor = read;
            }
            Mode::Placing { .. } => {
                let (origin, dir) = self.ray_at(position);
                self.stress.probe.preview = self.pick_ray(origin, dir).map(|h| (h.point, h.normal));
            }
        }
        self.hover = None;
        cx.notify();
        true
    }

    /// A click in probe or placing mode, queued for the panel. False when neither is on.
    pub(in crate::viewport) fn stress_click(
        &mut self,
        position: Point<Pixels>,
        mods: Mods,
        cx: &mut Context<Self>,
    ) -> bool {
        let event = match self.stress.probe.mode {
            Mode::Off => return false,
            Mode::Probe => self.stress_point(position).map(Event::Pin),
            Mode::Placing { .. } => {
                let (origin, dir) = self.ray_at(position);
                self.pick_ray(origin, dir).map(|h| Event::Place {
                    body: self.scene.bodies[h.body].source.id.clone(),
                    at: h.point.to_array().map(round4),
                    normal: h.normal.to_array().map(round4),
                    more: mods.shift,
                })
            }
        };
        if let Some(e) = event {
            self.stress.probe.events.push(e);
            cx.notify();
        }
        true
    }

    pub(in crate::viewport) fn paint_stress(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let p = &self.stress.probe;
        let project = self.screen();
        let at = |q: Vec3| project(q).map(|s| point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)));
        let stroke = |pts: Vec<Point<Pixels>>, color: Hsla, window: &mut Window| {
            if pts.len() < 2 {
                return;
            }
            let mut path = PathBuilder::stroke(px(2.));
            path.move_to(pts[0]);
            pts[1..].iter().for_each(|q| path.line_to(*q));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        self.paint_stress_lit(bounds, window);
        let glyphs = self.win.display.shows(OverlayKind::Stress);
        for s in p.spots.iter().filter(|_| glyphs) {
            stroke(
                ring(v3(s.at), v3(s.normal), s.radius as f32).into_iter().filter_map(&at).collect(),
                hex(s.color),
                window,
            );
        }
        if let (Mode::Placing { color, radius }, Some((q, n))) = (p.mode, p.preview) {
            stroke(
                ring(q, n, radius as f32).into_iter().filter_map(&at).collect(),
                Hsla { a: 0.7, ..hex(color) },
                window,
            );
        }
        if glyphs {
            self.paint_stress_pins(bounds, window);
            self.paint_stress_arrows(bounds, window);
            self.paint_stress_rims(bounds, window);
        }
        let Some((mesh, scale)) = self.stress_shown() else { return };
        let dot = |c: Point<Pixels>, r: f32, color: Hsla, window: &mut Window| {
            let mut path = PathBuilder::fill();
            for k in 0..12 {
                let a = k as f32 / 12. * std::f32::consts::TAU;
                let q = point(c.x + px(r * a.cos()), c.y + px(r * a.sin()));
                if k == 0 {
                    path.move_to(q);
                } else {
                    path.line_to(q);
                }
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        for m in &p.marks {
            if let Some(c) = pick::point_at(mesh, scale, m.at).filter(|q| !self.clipped(*q)).and_then(&at) {
                dot(c, PIN_R + 1.2, hex(0x1b1f24), window);
                dot(c, PIN_R, hex(0xffffff), window);
            }
        }
    }

    /// The labels of the pins and of the readout beside the cursor.
    pub(in crate::viewport) fn stress_layer(&self, t: &Theme) -> Option<AnyElement> {
        let p = &self.stress.probe;
        let shown = self.stress_shown();
        if p.cursor.is_none() && (p.marks.is_empty() || shown.is_none()) {
            return None;
        }
        let mut layer = div().absolute().top_0().left_0().size_full();
        if let Some((mesh, scale)) = shown {
            let project = self.screen();
            let mut n = 0;
            for m in &p.marks {
                if !m.weak {
                    n += 1;
                }
                let Some(s) = pick::point_at(mesh, scale, m.at).filter(|q| !self.clipped(*q)).and_then(&project) else {
                    continue;
                };
                let text = if m.weak { m.label.clone() } else { format!("{n}  {}", m.label) };
                let label = pill(t, text).left(px(s.x + 8.)).top(px(s.y - 8.));
                layer = layer.child(if m.weak { label.font_weight(FontWeight::SEMIBOLD) } else { label });
            }
        }
        if let Some((c, text)) = &p.cursor {
            layer = layer.child(pill(t, text.clone()).left(px(c.x + 14.)).top(px(c.y + 14.)));
        }
        Some(layer.into_any_element())
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
