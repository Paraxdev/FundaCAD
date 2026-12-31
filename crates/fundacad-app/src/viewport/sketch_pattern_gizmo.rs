//! The pending sketch pattern's gizmo: a circular one's centre, its sweep arc with the handle on its last copy, a
//! rectangular one's spacing arrows, and value chips beside them. A chip's wheel and sideways drag step its count, its
//! field takes typing, a click on its name or its caret opens its menu.

use glam::DVec2;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;
use serde_json::Value;

use super::gizmo::feel;
use super::Viewport;
use crate::i18n;
use crate::motion::{self, Wash};
use crate::shell::value_popup::{self, corner_caret, Field, PILL_PAD};
use crate::sketch::pattern::gizmo::Grip;
use crate::sketch::pattern::{fields, Pending, Unit, CENTRE_GRAB_PX};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_MICRO, FS_TITLE, S_0, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::tokens::FS_10_5;

const SWEEP_GRAB_PX: f32 = 11.;
const ARROW_GRAB_PX: f32 = 7.;
const HANDLE_R: f32 = 6.;
const HANDLE_CORNER: f32 = 3.5;
const HANDLE_RING: f32 = 1.5;
const WHEEL_LINE_PX: f32 = 20.;
const ARC_STEPS: usize = 72;
const ARROW_HEAD: f32 = 11.;
const ARROW_HALF: f32 = 4.;
/// Pixels of sideways drag per count.
const SCRUB_STEP_PX: f32 = 14.;
const SCRUB_SLOP_PX: f32 = 3.;
/// The clear space between a handle's grab reach and a chip beside it.
const CHIP_GAP: f32 = 6.;
const CARET_W: f32 = 14.;
const MENU_GAP: f32 = 34.;
const MENU_W: f32 = 150.;

/// A chip pressed on its name: where the press began, the pattern and the count then, whether it has moved past the
/// slop.
#[derive(Clone, Debug)]
pub(super) struct Scrub {
    name: &'static str,
    x0: f32,
    start: Value,
    from: f64,
    moved: bool,
}

/// The count a scrub at `x` stands at, None inside the slop.
fn scrubbed(s: &mut Scrub, x: f32) -> Option<f64> {
    let dx = x - s.x0;
    if !s.moved && dx.abs() < SCRUB_SLOP_PX {
        return None;
    }
    s.moved = true;
    Some(s.from + (dx / SCRUB_STEP_PX).round() as f64)
}

/// A scrub's count at `x`, or its end once the button is up, since a release outside the window never arrives.
fn scrub_move(scrub: &mut Option<Scrub>, x: f32, pressed: Option<MouseButton>) -> Option<(&'static str, Value, f64)> {
    if pressed != Some(MouseButton::Left) {
        *scrub = None;
        return None;
    }
    let s = scrub.as_mut()?;
    let n = scrubbed(s, x)?;
    Some((s.name, s.start.clone(), n))
}

/// Where a chip `size` goes past `tip` along `d`, its nearest edge `clear` beyond the tip.
fn chip_origin(tip: Point<Pixels>, d: glam::Vec2, size: glam::Vec2, clear: f32) -> Point<Pixels> {
    let d = d.try_normalize().unwrap_or(glam::Vec2::X);
    let c = d * (d.abs().dot(size) / 2. + clear) - size / 2.;
    point(tip.x + px(c.x), tip.y + px(c.y))
}

fn v2(p: Point<Pixels>) -> glam::Vec2 {
    glam::Vec2::new(p.x.as_f32(), p.y.as_f32())
}

/// The handle a press at `p` takes. The centre dot wins over a sweep handle crowding it, and of two arrows in reach the
/// one pointing nearer the press.
fn grip_at(
    p: Point<Pixels>,
    grips: &[(Grip, Point<Pixels>, Point<Pixels>)],
    centre: Option<Point<Pixels>>,
) -> Option<Grip> {
    let at = p;
    let p = v2(p);
    let mut best: Option<(Grip, f32)> = None;
    for (g, b, t) in grips {
        let (base, tip) = (v2(*b), v2(*t));
        let score = match g {
            Grip::Sweep => {
                let d = p.distance(tip);
                let dot = centre.map(|c| p.distance(v2(c)));
                if d > SWEEP_GRAB_PX || dot.is_some_and(|c| c <= CENTRE_GRAB_PX as f32 && c <= d) {
                    continue;
                }
                -d
            }
            Grip::Spacing(_) => {
                if dist_to_segment(at, *b, *t) > ARROW_GRAB_PX {
                    continue;
                }
                let (ab, ap) = (tip - base, p - base);
                match (ab.try_normalize(), ap.try_normalize()) {
                    (Some(u), Some(w)) if ap.length() >= 1. => u.dot(w),
                    _ => -1.,
                }
            }
        };
        if best.is_none_or(|(_, b)| score > b) {
            best = Some((*g, score));
        }
    }
    best.map(|(g, _)| g)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Spread,
    KeepStep,
    Flip,
    Symmetric,
    Sweep(f64),
}

fn menu(name: &str) -> (&'static str, Vec<(&'static str, Pick)>) {
    if name == "angle" {
        let presets = [("sketch.pattern.full", 360.), ("sketch.pattern.half", 180.), ("sketch.pattern.quarter", 90.)];
        let mut items: Vec<_> = presets.iter().map(|(k, a)| (*k, Pick::Sweep(*a))).collect();
        items.push(("sketch.pattern.flipSweep", Pick::Flip));
        return ("sketch.pattern.sweepTitle", items);
    }
    let ring = name == "count";
    let items = vec![
        ("sketch.pattern.spread", Pick::Spread),
        ("sketch.pattern.keepStep", Pick::KeepStep),
        (if ring { "sketch.pattern.flipSweep" } else { "sketch.pattern.flip" }, Pick::Flip),
        ("field.symmetric", Pick::Symmetric),
    ];
    (if ring { "sketch.pattern.copies" } else { "sketch.pattern.spacing" }, items)
}

fn picked(q: &Pending, p: Pick) -> bool {
    match p {
        Pick::Spread => !q.keep_step,
        Pick::KeepStep => q.keep_step,
        Pick::Flip => false,
        Pick::Symmetric => crate::sketch::pattern::symmetric(&q.pat),
        Pick::Sweep(a) => q.value("angle").is_some_and(|v| v.abs() == a),
    }
}

fn dist_to_segment(p: Point<Pixels>, a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    let v = |q: Point<Pixels>| glam::Vec2::new(q.x.as_f32(), q.y.as_f32());
    let (p, a, b) = (v(p), v(a), v(b));
    let ab = b - a;
    let t = if ab.length_squared() < 1e-6 { 0. } else { ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.) };
    p.distance(a + ab * t)
}

fn path(window: &mut Window, pts: &[Point<Pixels>], stroke: Option<f32>, color: Hsla) {
    if pts.len() < 2 {
        return;
    }
    let mut b = match stroke {
        Some(w) => PathBuilder::stroke(px(w)),
        None => PathBuilder::fill(),
    };
    b.move_to(pts[0]);
    for q in &pts[1..] {
        b.line_to(*q);
    }
    if stroke.is_none() {
        b.close();
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, color);
    }
}

impl Viewport {
    fn pattern_screen(&self, p: DVec2) -> Option<Point<Pixels>> {
        let plane = self.sketch.as_ref()?.plane;
        self.to_screen(plane.to_3d(p).as_vec3())
    }

    /// The handles in the window, each with the point it pulls from and its own spot.
    fn pattern_grips_on_screen(&self) -> Vec<(Grip, Point<Pixels>, Point<Pixels>)> {
        let Some(e) = self.sketch.as_ref() else { return Vec::new() };
        e.pattern_grips()
            .into_iter()
            .filter_map(|(g, base, tip)| Some((g, self.pattern_screen(base)?, self.pattern_screen(tip)?)))
            .collect()
    }

    /// A press on a handle grabs it, a press anywhere while a chip's menu is open only closes it.
    pub(super) fn pattern_gizmo_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.sketch_ui.pattern_menu.take().is_some() {
            cx.notify();
            return true;
        }
        let centre = self
            .sketch
            .as_ref()
            .and_then(|e| e.pattern.as_ref())
            .filter(|q| q.kind() == "patternCircular")
            .and_then(|q| self.pattern_screen(q.centre));
        let Some(g) = grip_at(position, &self.pattern_grips_on_screen(), centre) else { return false };
        if let Some(e) = self.sketch.as_mut() {
            e.pattern_grab_grip(g);
        }
        cx.notify();
        true
    }

    /// Esc with a chip's menu open closes it.
    pub(super) fn pattern_menu_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.sketch_ui.pattern_menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// The sweep arc and its handle, or the spacing arrows, over the copies.
    pub(super) fn paint_pattern_gizmo(&self, window: &mut Window) {
        let Some(q) = self.sketch.as_ref().and_then(|e| e.pattern.as_ref()) else { return };
        let Some(src) = self.sketch.as_ref().and_then(|e| e.pattern_anchor()) else { return };
        for (g, _, tip) in self.pattern_grips_on_screen() {
            let held = q.grip == Some(g);
            match g {
                Grip::Sweep => {
                    let (c, arm) = (q.centre, src - q.centre);
                    let a = q.value("angle").unwrap_or(360.).to_radians();
                    let at = |t: f64| self.pattern_screen(c + DVec2::from_angle(a * t).rotate(arm));
                    let arc: Vec<_> = (0..=ARC_STEPS).filter_map(|i| at(i as f64 / ARC_STEPS as f64)).collect();
                    let blue = Hsla::from(rgb(feel::AXIS[2]));
                    path(window, &arc, Some(1.5), blue.opacity(0.55));
                    // The grip is a short thick stretch of the arc either side of its end.
                    let span = (18. / (arm.length() * self.px_per_mm()).max(1.)).min(0.35) / a.abs().max(1e-6);
                    let grip: Vec<_> = (0..=8).filter_map(|i| at(1. - span + 2. * span * i as f64 / 8.)).collect();
                    let color = if held { Hsla::from(rgb(feel::HOT)) } else { blue };
                    path(window, &grip, Some(4.), color);
                    let dot = Bounds::centered_at(tip, size(px(HANDLE_R * 2.), px(HANDLE_R * 2.)));
                    window.paint_shaped_quad(
                        fill(dot, color)
                            .corner_radii(px(HANDLE_CORNER))
                            .border_widths(px(HANDLE_RING))
                            .border_color(rgb(0xffffff)),
                        CornerShape::Squircle,
                    );
                }
                Grip::Spacing(k) => {
                    let Some(base) = self.pattern_screen(src) else { continue };
                    let color = if held { Hsla::from(rgb(feel::HOT)) } else { Hsla::from(rgb(feel::AXIS[k])) };
                    let v = glam::Vec2::new((tip.x - base.x).as_f32(), (tip.y - base.y).as_f32());
                    if v.length() < ARROW_HEAD {
                        continue;
                    }
                    let (u, n) = (v.normalize(), v.normalize().perp());
                    let pt = |w: glam::Vec2| point(tip.x + px(w.x), tip.y + px(w.y));
                    path(window, &[base, pt(-u * ARROW_HEAD)], Some(2.), color);
                    let head = [
                        pt(glam::Vec2::ZERO),
                        pt(-u * ARROW_HEAD + n * ARROW_HALF),
                        pt(-u * ARROW_HEAD - n * ARROW_HALF),
                    ];
                    path(window, &head, None, color);
                }
            }
        }
    }

    /// The pattern's inputs set from its values, after a wheel, a scrub or a menu changed one.
    fn pattern_resync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(q) = self.sketch.as_ref().and_then(|e| e.pattern.as_ref()) else { return };
        let Some((_, inputs)) = self.sketch_ui.pattern_fields.as_ref() else { return };
        for (name, input) in inputs {
            let want = super::sketch_pattern::shown(q, name);
            if input.read(cx).value() != want.as_str() {
                input.update(cx, |i, cx| i.set_value(want, window, cx));
            }
        }
        cx.notify();
    }

    fn pattern_tweak(&mut self, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut Pending) -> bool) {
        if self.sketch.as_mut().and_then(|e| e.pattern.as_mut()).is_some_and(f) {
            self.pattern_resync(window, cx);
        }
    }

    /// The chips of a circular or rectangular pattern, by its centre, its sweep handle and its arrows.
    pub(super) fn pattern_chips(
        &mut self,
        q: &Pending,
        inputs: &[(&'static str, Entity<InputState>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        let grips = self.pattern_grips_on_screen();
        let centre = self.pattern_screen(q.centre);
        let off = |p: Point<Pixels>, d: glam::Vec2| point(p.x + px(d.x), p.y + px(d.y));
        let spot = |name: &str, size: glam::Vec2| -> Option<Point<Pixels>> {
            match name {
                "count" => centre.map(|c| off(c, glam::Vec2::new(14., 14.))),
                "angle" => match grips.iter().find(|(g, ..)| *g == Grip::Sweep) {
                    Some((_, base, tip)) => {
                        Some(chip_origin(*tip, v2(*tip) - v2(*base), size, SWEEP_GRAB_PX + CHIP_GAP))
                    }
                    None => centre.map(|c| off(c, glam::Vec2::new(14., 46.))),
                },
                n => {
                    let k = usize::from(n == "countY");
                    let (_, base, tip) = grips.iter().find(|(g, ..)| *g == Grip::Spacing(k))?;
                    Some(chip_origin(*tip, v2(*tip) - v2(*base), size, ARROW_GRAB_PX + CHIP_GAP))
                }
            }
        };
        let this = cx.entity().downgrade();
        let mut layer = div().id("pattern-gizmo").absolute().top_0().left_0().size_0();
        for (def, (name, input)) in fields(q.kind()).iter().zip(inputs) {
            let count = matches!(def.unit, Unit::Count(_));
            let unit = match def.unit {
                Unit::Count(_) => "",
                Unit::Length => "mm",
                Unit::Angle => "°",
            };
            let cell = value_popup::cell_h(cx);
            let h = cell + 2. * PILL_PAD;
            let w = self.sketch_ui.pattern_chip_w.get(name).copied().unwrap_or_else(|| {
                let said = format!("{}{unit}", input.read(cx).value());
                2. * PILL_PAD + 2. * cell + value_popup::value_w(&said, FS_TITLE, window) + CARET_W
            });
            let Some(at) = spot(name, glam::Vec2::new(w, h)) else { continue };
            let open = self.sketch_ui.pattern_menu == Some(*name);
            let chip = self.pattern_chip(&t, def.label, def.icon, *name, count, open, cx);
            let field = value_popup::field(&t, &Field::new("", unit).input(input.clone()), window, cx);
            let name = *name;
            let wheel = this.clone();
            let measure = this.clone();
            let body = div()
                .id(SharedString::from(format!("pattern-chip:{name}")))
                .relative()
                .flex()
                .items_center()
                .h(px(h))
                .p(px(PILL_PAD))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .bg(t.float_chip_bg)
                .shadow(t.float_shadow.clone())
                // A held handle drags on under the chips.
                .when(q.grip.is_none(), |d| d.occlude())
                .child(chip)
                .child(field)
                .child(corner_caret(if open { t.accent_hot } else { t.text_mute }))
                .child(
                    canvas(
                        move |b, _, cx| {
                            let w = b.size.width.as_f32();
                            let _ = measure.update(cx, |v, cx| {
                                let was = v.sketch_ui.pattern_chip_w.insert(name, w);
                                if was.is_none_or(|was| (was - w).abs() > 0.5) {
                                    cx.notify();
                                }
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .when(count, |d| {
                    d.on_scroll(move |e, window, cx| {
                        if e.source == gpui::ScrollSource::Touch {
                            return;
                        }
                        cx.stop_propagation();
                        let dy = e.delta.pixel_delta(px(WHEEL_LINE_PX)).y.as_f32();
                        if dy == 0. {
                            return;
                        }
                        let _ = wheel.update(cx, |v, cx| {
                            v.pattern_tweak(window, cx, |q| q.step_count(name, if dy > 0. { 1. } else { -1. }))
                        });
                    })
                });
            let problem = super::sketch_pattern::field_problem(q, def, input, cx)
                .map(|why| value_popup::problem_line(&t, why.into(), format!("pattern-chip:{name}"), None));
            let body = div().flex().flex_col().items_start().gap(px(S_1)).child(body).children(problem);
            layer = layer.child(deferred(anchored().position(at).snap_to_window_with_margin(px(S_3)).child(body)));
            if open {
                layer = layer.child(self.pattern_menu(&t, q, name, point(at.x, at.y + px(MENU_GAP)), this.clone()));
            }
        }
        if self.sketch_ui.pattern_scrub.is_some() {
            let this = this.clone();
            layer = layer.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let mv = this.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            let _ = mv.update(cx, |v, cx| {
                                let x = e.position.x.as_f32();
                                match scrub_move(&mut v.sketch_ui.pattern_scrub, x, e.pressed_button) {
                                    Some((name, start, n)) => {
                                        v.pattern_tweak(window, cx, |q| q.scrub_count(&start, name, n))
                                    }
                                    None if v.sketch_ui.pattern_scrub.is_none() => cx.notify(),
                                    None => {}
                                }
                            });
                        });
                        let up = this.clone();
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                            if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                                return;
                            }
                            let _ = up.update(cx, |v, cx| {
                                if let Some(s) = v.sketch_ui.pattern_scrub.take().filter(|s| !s.moved) {
                                    v.toggle_pattern_menu(s.name);
                                }
                                cx.notify();
                            });
                        });
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        layer.into_any_element()
    }

    fn toggle_pattern_menu(&mut self, name: &'static str) {
        let m = &mut self.sketch_ui.pattern_menu;
        *m = if *m == Some(name) { None } else { Some(name) };
    }

    /// The chip's name, which scrubs a count sideways and opens the menu on a click.
    #[allow(clippy::too_many_arguments)]
    fn pattern_chip(
        &self,
        t: &Theme,
        label: &'static str,
        icon: Option<&'static str>,
        name: &'static str,
        count: bool,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scrubbing = self.sketch_ui.pattern_scrub.as_ref().is_some_and(|s| s.name == name && s.moved);
        let color = if open || scrubbing { t.accent_hot } else { t.text_dim };
        let tip: SharedString =
            i18n::t(if count { "sketch.pattern.countTip" } else { "sketch.pattern.sweepTip" }).into();
        let el = div()
            .id(SharedString::from(format!("pattern-chip-name:{name}")))
            .flex()
            .flex_none()
            .items_center()
            .h(px(value_popup::cell_h(cx)))
            .px(px(S_2))
            .rounded(px(value_popup::CELL_R))
            .squircle()
            .text_size(px(FS_MICRO))
            .font_weight(crate::theme::W_MEDIUM)
            .text_color(color)
            .when(open || scrubbing, |d| d.bg(t.accent_tint_2))
            .cursor(if count { CursorStyle::ResizeLeftRight } else { CursorStyle::PointingHand })
            .map(|d| match icon {
                Some(i) => d.child(crate::ui::icon(i, 14., color)),
                None => d.child(i18n::t(label)),
            })
            .tooltip(crate::ui::tooltip::text(tip))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if count {
                        let Some(q) = v.sketch.as_ref().and_then(|s| s.pattern.as_ref()) else { return };
                        let (start, from) = (q.pat.clone(), q.value(name).unwrap_or(0.));
                        let x0 = e.position.x.as_f32();
                        v.sketch_ui.pattern_scrub = Some(Scrub { name, x0, start, from, moved: false });
                    } else {
                        v.toggle_pattern_menu(name);
                    }
                    cx.notify();
                }),
            );
        let wash = if open || scrubbing { Wash::default() } else { Wash::bg(t.hover_wash) };
        motion::hover_wash(SharedString::from(format!("pattern-chip-wash:{name}")), el, wash).into_any_element()
    }

    fn pattern_menu(
        &self,
        t: &Theme,
        q: &Pending,
        name: &'static str,
        at: Point<Pixels>,
        this: WeakEntity<Self>,
    ) -> AnyElement {
        let (title, items) = menu(name);
        // A full turn has no other side to repeat on.
        let items = items.into_iter().filter(|(_, p)| *p != Pick::Symmetric || !q.full_turn());
        let rows = items.map(|(key, pick)| {
            let on = picked(q, pick);
            let this = this.clone();
            let row = div()
                .id(SharedString::from(format!("pattern-menu:{key}")))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(S_2))
                .h(px(crate::ui::compact::press(24.)))
                .px(px(S_2))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .cursor_pointer()
                .text_size(px(FS_10_5))
                .font_weight(W_SEMIBOLD)
                .text_color(if on { t.accent_hot } else { t.text_dim })
                .when(on, |d| d.bg(t.accent.mix(0.24, t.panel)))
                .child(i18n::t(key))
                .when(on, |d| d.child(crate::ui::icon("check", 12., t.accent_hot)))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    let _ = this.update(cx, |v, cx| {
                        v.sketch_ui.pattern_menu = None;
                        v.pattern_tweak(window, cx, |q| match pick {
                            Pick::Spread => !std::mem::replace(&mut q.keep_step, false),
                            Pick::KeepStep => !std::mem::replace(&mut q.keep_step, true),
                            Pick::Flip => q.flip(name),
                            Pick::Symmetric => q.toggle_symmetric(),
                            Pick::Sweep(a) => q.set_sweep(a.copysign(q.value("angle").unwrap_or(1.))),
                        });
                        cx.notify();
                    });
                });
            let wash = if on { Wash::default() } else { Wash::bg(t.hover_wash).fg(t.text) };
            motion::hover_wash(SharedString::from(format!("pattern-menu-wash:{key}")), row, wash)
        });
        let body = div()
            .min_w(px(MENU_W))
            .flex()
            .flex_col()
            .gap(px(S_0))
            .child(
                div()
                    .px(px(S_2))
                    .pb(px(S_1))
                    .text_size(px(FS_10_5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text_mute)
                    .child(i18n::t(title).to_uppercase()),
            )
            .children(rows);
        crate::ui::popover::Popover::new(SharedString::from(format!("pattern-menu:{name}")))
            .at(at)
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "sketch_pattern_gizmo_tests.rs"]
mod tests;
