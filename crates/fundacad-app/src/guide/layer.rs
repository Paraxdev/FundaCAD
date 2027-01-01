//! The ring around what a step points at and the bubble that says what to do, over everything but toasts. It is
//! placed after all else was laid out, from the spots noted in the same frame.

use std::time::Duration;

use gpui::prelude::*;
use gpui::*;

use super::place::{bubble, caption, ring, Box as At, Keep};
use super::session::{Found, Step, Target};
use super::spots::{self, First};
use super::{Guide, BUBBLE};
use crate::i18n::{t as tr_key, tr};
use crate::shell::value_popup::room::{self, Side};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, S_1, S_2, S_3, S_4, W_SEMIBOLD};
use crate::ui::card::{self, Kind};
use crate::ui::tokens::Z_GUIDE;
use crate::ui::{text, Button, Control, Variant};
use crate::viewport::Viewport;

const WIDTH: f32 = 280.;
const RING: f32 = 2.;
const OUTLINE: f32 = 3.;
const PULSE: Duration = Duration::from_millis(1400);
/// A ring that never rests would keep the whole window drawing.
const PULSES: f32 = 3.;
const FAINT: f32 = 0.55;
const SWELL: f32 = 0.03;

pub fn layer(t: &Theme, viewport: &Entity<Viewport>, cx: &App) -> Option<Deferred> {
    let (step, tour) = super::shown(cx)?;
    let layer = Layer { theme: t.clone(), viewport: viewport.clone(), step, tour };
    Some(deferred(layer).with_priority(Z_GUIDE))
}

struct Layer {
    theme: Theme,
    viewport: Entity<Viewport>,
    step: Step,
    tour: bool,
}

#[derive(Default)]
struct Drawn {
    ring: Option<AnyElement>,
    bubble: Option<AnyElement>,
    outline: Vec<Vec<Point<Pixels>>>,
    view: Bounds<Pixels>,
}

/// What the step points at, as found this frame.
struct Aim {
    at: Option<At>,
    found: Found,
    first: Option<First>,
    outline: Vec<Vec<Point<Pixels>>>,
}

impl Aim {
    fn missing(why: impl Into<String>, near: Vec<String>) -> Aim {
        Aim { at: None, found: Found::No { missing: why.into(), near }, first: None, outline: Vec::new() }
    }

    fn at(at: Option<At>) -> Aim {
        Aim { at, found: Found::Yes, first: None, outline: Vec::new() }
    }
}

fn around(lines: &[Vec<Point<Pixels>>]) -> Option<At> {
    let mut points = lines.iter().flatten();
    let first = Bounds::new(*points.next()?, Size::default());
    Some(points.fold(first, |b, p| b.union(&Bounds::new(*p, Size::default()))))
}

fn aim(target: &Target, viewport: &Entity<Viewport>, cx: &mut App) -> Aim {
    let home = crate::home::is_shown(cx);
    match target {
        Target::None => Aim::at(None),
        Target::Ui(id) if home && !id.starts_with("menu:") => {
            Aim::missing("Home covers the window, ask the user to open or start a document first", Vec::new())
        }
        Target::Ui(id) => {
            let hit = spots::find(id, &spots::seen(), viewport.read(cx).sketching(), cx);
            Aim { at: hit.at, found: hit.found, first: hit.first, outline: Vec::new() }
        }
        _ if home => Aim::missing("Home covers the view, ask the user to open or start a document first", Vec::new()),
        Target::Region([x, y, w, h]) => {
            let v = viewport.read(cx).canvas_box();
            let at = point(v.left() + v.size.width * *x, v.top() + v.size.height * *y);
            Aim::at(Some(Bounds::new(at, size(v.size.width * *w, v.size.height * *h))))
        }
        Target::Model(sel) => {
            let mut kept = std::mem::take(&mut cx.global_mut::<Guide>().outline);
            let v = viewport.read(cx);
            let view = v.canvas_box();
            let lines = v.point_at(sel, &mut kept);
            cx.global_mut::<Guide>().outline = kept;
            let lines = match lines {
                Ok(lines) => lines,
                Err((why, near)) => return Aim::missing(why, near),
            };
            match around(&lines).filter(|b| b.dilate(px(OUTLINE)).intersects(&view)) {
                Some(at) => Aim { outline: lines, ..Aim::at(Some(at.intersect(&view))) },
                None => {
                    Aim::missing(format!("\"{sel}\" is outside the view, ask the user to fit the view"), Vec::new())
                }
            }
        }
    }
}

fn keep(target: &Target, viewport: &Entity<Viewport>, cx: &App) -> Keep {
    let named = |name: &str| spots::seen().into_iter().filter(|s| s.name == name).map(|s| s.at).collect::<Vec<_>>();
    let v = viewport.read(cx);
    let mut avoid = named(spots::DIALOG);
    avoid.extend(room::cards());
    avoid.extend(v.tool_focus());
    // With nothing ringed, the step is about the model itself.
    avoid.extend(v.tool_model().filter(|_| *target == Target::None && v.running().is_some()));
    let chrome = [Side::Left, Side::Right, Side::Middle].into_iter().flat_map(room::boxes).chain(room::cube());
    Keep { menus: named(spots::MENU), avoid, chrome: chrome.collect(), work: v.sketch_facts().and_then(|s| s.at) }
}

impl Layer {
    /// How far through its last pulse the ring is, 0 at rest.
    fn pulse(&self, window: &mut Window, cx: &mut App) -> f32 {
        let now = cx.background_executor().now();
        let key = (self.tour, self.step.seq);
        let since = &mut cx.global_mut::<Guide>().since;
        if since.is_none_or(|(k, _)| k != key) {
            *since = Some((key, now));
        }
        let at = since.map_or(0., |(_, from)| now.duration_since(from).as_secs_f32()) / PULSE.as_secs_f32();
        if cx.reduce_motion() || at >= PULSES {
            return 0.;
        }
        window.request_animation_frame();
        (1. - (at * std::f32::consts::TAU).cos()) / 2.
    }

    fn ring(&self, at: At, window: &mut Window, cx: &mut App) -> AnyElement {
        let p = self.pulse(window, cx);
        let at = ring(at);
        let at = at.dilate(at.size.width.min(at.size.height) * (SWELL * p / 2.));
        let mut el = div()
            .w(at.size.width)
            .h(at.size.height)
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .border(px(RING))
            .border_color(self.theme.accent.alpha(1. - (1. - FAINT) * p))
            .when(matches!(self.step.target, Target::Region(_)), |d| d.border_dashed())
            .debug_selector(|| "guide-ring".into())
            .into_any_element();
        el.prepaint_as_root(at.origin, at.size.map(AvailableSpace::Definite), window, cx);
        el
    }

    fn bubble(&self, aim: &Aim, width: Pixels, cx: &App) -> AnyElement {
        let (t, s, tour) = (&self.theme, &self.step, self.tour);
        let counter = match s.of > 1 {
            true => tr!("guide.counter", step = s.step, of = s.of),
            false => tr_key("guide.title"),
        };
        let hint = match (&aim.first, &aim.found) {
            (Some(First::Open(c)), _) => Some(tr!("guide.openFirst", control = c.to_string())),
            (Some(First::Press(c)), _) => Some(tr!("guide.pressFirst", control = c.to_string())),
            (_, Found::No { .. }) if matches!(s.target, Target::Model(_)) => Some(tr_key("guide.modelMissing")),
            (_, Found::No { .. }) => Some(tr_key("guide.controlMissing")),
            _ => None,
        };
        let hint = hint.or_else(|| super::tour::hint(tour, cx));
        let keys = s.keys.as_ref().map(|k| format!("{} {k}", tr_key("guide.keysLabel")));
        let small = |words: String| text(t, FS_SMALL).text_color(t.text_dim).child(words);
        card::look(t, Kind::Solid)
            .apply(div())
            .flex()
            .flex_col()
            .w(width)
            .p(px(S_3))
            .gap(px(S_2))
            .occlude()
            .id("guide-bubble")
            .role(Role::Group)
            .aria_label(s.caption.clone())
            .debug_selector(|| "guide-bubble".into())
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .child(text(t, FS_MICRO).font_weight(W_SEMIBOLD).text_color(t.text_mute).child(counter))
            .child(text(t, FS_BODY).whitespace_normal().child(s.caption.clone()))
            .children(keys.map(small))
            .children(hint.map(|h| small(h).debug_selector(|| "guide-hint".into())))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(S_2))
                    .pt(px(S_1))
                    .child(
                        Button::new("guide-stop", tr_key("guide.stop"))
                            .variant(Variant::Secondary)
                            .tab_stop()
                            .on_click(move |_, _, cx| super::stop(tour, cx)),
                    )
                    .child(
                        Button::new("guide-next", tr_key("guide.next"))
                            .primary()
                            .tab_stop()
                            .on_click(move |_, _, cx| super::next(tour, cx)),
                    ),
            )
            .into_any_element()
    }
}

impl Element for Layer {
    type RequestLayoutState = ();
    type PrepaintState = Drawn;

    fn id(&self) -> Option<ElementId> {
        Some("guide".into())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style { position: Position::Absolute, ..Style::default() };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Drawn {
        let mut aim = aim(&self.step.target, &self.viewport, cx);
        if !self.tour {
            cx.global_mut::<Guide>().agent.located(aim.found.clone());
        }
        let window_size = window.viewport_size();
        let width = px(WIDTH).min(window_size.width - px(2. * S_4));
        let mut bubble_el = self.bubble(&aim, width, cx);
        let room = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
        let of = bubble_el.layout_as_root(room, window, cx);
        let keep = keep(&self.step.target, &self.viewport, cx);
        let at = match aim.at {
            Some(target) => bubble(target, window_size, of, &keep),
            None => caption(window_size, of, &keep),
        };
        BUBBLE.set(at);
        let outline = std::mem::take(&mut aim.outline);
        let ring = aim.at.filter(|_| outline.is_empty()).map(|b| self.ring(b, window, cx));
        let bubble = at.map(|b| {
            bubble_el.prepaint_at(b.origin, window, cx);
            bubble_el
        });
        Drawn { ring, bubble, outline, view: self.viewport.read(cx).canvas_box() }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Drawn,
        window: &mut Window,
        cx: &mut App,
    ) {
        let accent = Hsla::from(self.theme.accent);
        window.with_content_mask(Some(ContentMask { bounds: drawn.view }), |window| {
            for line in &drawn.outline {
                let mut path = PathBuilder::stroke(px(OUTLINE));
                for (i, p) in line.iter().enumerate() {
                    match i {
                        0 => path.move_to(*p),
                        _ => path.line_to(*p),
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, accent);
                }
            }
        });
        for el in [&mut drawn.ring, &mut drawn.bubble].into_iter().flatten() {
            el.paint(window, cx);
        }
    }
}
