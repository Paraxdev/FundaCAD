//! profileChip.ts on the popup's profile switch: the live section glyph and the value, a drag sideways or the wheel
//! changes the profile, a press that never moved opens the panel under the chip with the typed value, the preset
//! tiles, the slider from chamfer to round and its end words. A press outside it or Esc closes it.

#[cfg(test)]
#[path = "profile_chip_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::blend::{
    describe_profile, format_profile, fraction_from, profile_from, profile_on_track, scrub_fraction, section_points,
    snap_profile, typed_profile, wheel_step, PANEL, PROFILE_DETENT,
};
use crate::i18n::{self, tr};
use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{ActiveTheme, Rgb, Theme, FLOAT_CHIP_RADIUS, R_LG, R_PILL, S_0, S_1, S_2, S_3, S_7};
use crate::ui::field::{self, Check};
use crate::ui::tokens::{FS_10_5, FS_11};

/// profileChip.ts: a press that moves less than this is still a click.
const CLICK_SLOP_PX: f32 = 3.0;
/// profileChip.ts TRACK_PX, the slider's width.
const TRACK_PX: f32 = 196.0;
const THUMB_PX: f32 = 12.0;
const CHIP_GLYPH_PX: f32 = 20.0;
const TILE_GLYPH_PX: f32 = 28.0;
/// `.profile-chip-value` min-width, so the chip keeps its width as the digits change.
const READOUT_W: f32 = 38.0;
const WHEEL_LINE_PX: f32 = 16.0;
const PANEL_GAP_PX: f32 = 6.0;
const BOX_W: f32 = 56.0;
const WORD_W: f32 = 52.0;
const TILE_PB: f32 = 3.0;

pub type SetProfile = Rc<dyn Fn(f64, &mut App)>;

/// A scrub under way: the range fraction it stands at, the last x, whether it has moved past the slop and the
/// profile last written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scrub {
    x0: f32,
    last: f32,
    f: f64,
    moved: bool,
    sent: f64,
}

impl Scrub {
    pub(super) fn new(x: f32, profile: f64) -> Self {
        Scrub { x0: x, last: x, f: fraction_from(profile), moved: false, sent: snap_profile(profile) }
    }

    /// The pointer at `x`: the new profile once the press has moved past the slop, None before and while the
    /// profile stays as last written, so a move inside the detent or past an end writes no edit.
    pub(super) fn to(&mut self, x: f32, fine: bool) -> Option<f64> {
        if !self.moved && (x - self.x0).abs() < CLICK_SLOP_PX {
            return None;
        }
        self.moved = true;
        self.f = scrub_fraction(self.f, x - self.last, fine);
        self.last = x;
        let p = super::blend::catch_round(snap_profile(profile_from(self.f)));
        if p == self.sent {
            return None;
        }
        self.sent = p;
        Some(p)
    }
}

/// The slider's place for a pointer at `x` over a track spanning `left` to `left + width`, 0 to 1.
pub(super) fn track_at(x: f32, left: f32, width: f32) -> f64 {
    if width <= 0.0 {
        return 0.5;
    }
    ((x - left) / width).clamp(0.0, 1.0) as f64
}

#[derive(Default)]
struct State {
    scrub: Option<Scrub>,
    /// The popup whose panel is open.
    open: Option<SharedString>,
    chip: Option<Bounds<Pixels>>,
    track: Option<Bounds<Pixels>>,
    sliding: bool,
    /// The panel's typed value box, made the first time it shows, with what it listens to.
    input: Option<(Entity<InputState>, Subscription)>,
    /// The setter the value box writes through, the one of the popup shown last.
    set: Option<SetProfile>,
    /// Why the typed value was refused, until the next good one.
    invalid: Option<String>,
    /// The box's text was taken, it shows the value in force again on the next frame.
    resync: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Closes an open panel, true when one was open, so Esc closes it before it cancels the tool.
pub fn close() -> bool {
    STATE.with_borrow_mut(|s| {
        s.sliding = false;
        s.invalid = None;
        s.open.take().is_some()
    })
}

/// Drops the panel and any scrub, for a popup that went away or gave way to another.
pub fn forget() {
    STATE.with_borrow_mut(|s| (s.open, s.scrub, s.sliding, s.invalid) = (None, None, false, None));
}

/// profileChip.ts name, what the chip's tooltip reads out.
fn name(p: f64) -> String {
    tr!("fillet.profile.name", value = format_profile(p), word = describe_profile(p))
}

/// profileArcMath.ts sectionPath drawn as profileChip.ts glyph: the dashed sharp corner, the solid the section
/// leaves in `fill`, and the section's edge in the accent.
fn glyph(p: f64, size: f32, fill: Hsla, t: &Theme) -> impl IntoElement {
    let (mute, accent) = (Hsla::from(t.text_mute), Hsla::from(t.accent));
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let k = size / 24.0;
            let at = |(x, y): (f32, f32)| point(b.origin.x + px(x * k), b.origin.y + px(y * k));
            let pts = section_points(p);
            let mut corner = PathBuilder::stroke(px(k)).dash_array(&[px(k * 1.5), px(k * 1.5)]);
            corner.move_to(at((4.0, 4.0)));
            corner.line_to(at((20.0, 4.0)));
            corner.line_to(at((20.0, 20.0)));
            if let Ok(path) = corner.build() {
                window.paint_path(path, mute.opacity(0.7));
            }
            let mut solid = PathBuilder::fill();
            solid.move_to(at(pts[0]));
            for q in &pts[1..] {
                solid.line_to(at(*q));
            }
            solid.line_to(at((1.0, 23.0)));
            solid.line_to(at(pts[0]));
            if let Ok(path) = solid.build() {
                window.paint_path(path, fill.opacity(0.18));
            }
            let mut edge = PathBuilder::stroke(px(k * 2.0));
            edge.move_to(at(pts[0]));
            for q in &pts[1..] {
                edge.line_to(at(*q));
            }
            if let Ok(path) = edge.build() {
                window.paint_path(path, accent);
            }
        },
    )
    .flex_none()
    .size(px(size))
}

/// The chip `d` with the glyph, the scrub, the wheel and the panel, for the popup `id` on a fillet whose profile is
/// `profile`.
pub fn wrap(id: SharedString, profile: f64, set: SetProfile) -> impl Fn(Transition<Stateful<Div>>) -> AnyElement {
    move |d| Chip { d, id: id.clone(), profile, set: set.clone() }.into_any_element()
}

#[derive(IntoElement)]
struct Chip {
    d: Transition<Stateful<Div>>,
    id: SharedString,
    profile: f64,
    set: SetProfile,
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Chip { d, id, profile, set } = self;
        let t = cx.theme().clone();
        let open = STATE.with_borrow(|s| s.open.as_ref() == Some(&id));
        let scrubbing = STATE.with_borrow(|s| s.scrub.is_some_and(|sc| sc.moved));
        let on = profile.abs() >= 1e-6;
        let color = match (on, open || scrubbing) {
            (true, _) => t.accent_hot,
            (false, true) => t.text,
            (false, false) => t.text_dim,
        };
        let readout = if on { format_profile(profile) } else { i18n::t("fillet.profile.round") };
        let tip: SharedString = tr!("fillet.profile.chipTip", name = name(profile)).into();
        let d = d
            .pl(px(S_1))
            .pr(px(S_2))
            .gap(px(S_1))
            .text_size(px(FS_10_5))
            .text_color(color)
            .cursor(CursorStyle::ResizeLeftRight)
            .when(scrubbing, |d| d.bg(t.accent.mix(0.24, t.panel)))
            .child(glyph(profile, CHIP_GLYPH_PX, Hsla::from(color), &t))
            .child(div().min_w(px(READOUT_W)).child(readout))
            .child(super::corner_caret(color))
            .tooltip(crate::ui::tooltip::text(tip))
            .on_mouse_down(MouseButton::Left, move |e, window, cx| {
                cx.stop_propagation();
                STATE.with_borrow_mut(|s| s.scrub = Some(Scrub::new(e.position.x.as_f32(), profile)));
                window.refresh();
            });
        let wheel_set = set.clone();
        let d = d.on_scroll(move |e, window, cx| {
            if e.source == gpui::ScrollSource::Touch {
                return;
            }
            cx.stop_propagation();
            let dy = e.delta.pixel_delta(px(WHEEL_LINE_PX)).y.as_f32();
            if dy == 0.0 {
                return;
            }
            let next = snap_profile(wheel_step(profile, dy > 0.0, e.modifiers.shift));
            if next != profile {
                wheel_set(next, cx);
                window.refresh();
            }
        });
        let (id2, set2) = (id.clone(), set.clone());
        let track = canvas(
            |bounds, _, _| STATE.with_borrow_mut(|s| s.chip = Some(bounds)),
            move |_, _, window, _| {
                if STATE.with_borrow(|s| s.scrub.is_none()) {
                    return;
                }
                let set = set2.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let next =
                        STATE.with_borrow_mut(|s| s.scrub.as_mut()?.to(e.position.x.as_f32(), e.modifiers.shift));
                    if let Some(p) = next {
                        set(p, cx);
                    }
                    window.refresh();
                });
                let id = id2.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, _| {
                    if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                        return;
                    }
                    if STATE.with_borrow_mut(|s| s.scrub.take().is_some_and(|sc| !sc.moved)) {
                        toggle(&id);
                    }
                    window.refresh();
                });
            },
        )
        .absolute()
        .size_full();
        STATE.with_borrow_mut(|s| s.set = Some(set.clone()));
        // profile-panel sits centred under the chip, as `left: 50%; transform: translateX(-50%)`.
        let at = STATE.with_borrow(|s| s.chip).map(|b| {
            let mid = b.left() + b.size.width / 2.0;
            point(mid - px(TRACK_PX / 2.0 + S_3), b.bottom() + px(PANEL_GAP_PX))
        });
        // Note: the popup row stretches its chips, a block wrapper would leave this one at its text height.
        div()
            .relative()
            .flex_none()
            .flex()
            .child(d.relative().child(track))
            .when_some(at.filter(|_| open), |w, at| w.child(Panel { profile, at, set }))
    }
}

fn toggle(id: &SharedString) {
    if STATE.with_borrow(|s| s.open.as_ref() == Some(id)) {
        close();
    } else {
        STATE.with_borrow_mut(|s| (s.open, s.resync, s.invalid) = (Some(id.clone()), true, None));
    }
}

/// profileChip.ts open: the head with the typed value and the value in words, the five presets, the slider and its
/// end words.
#[derive(IntoElement)]
struct Panel {
    profile: f64,
    at: Point<Pixels>,
    set: SetProfile,
}

impl RenderOnce for Panel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Panel { profile, at, set } = self;
        let t = cx.theme().clone();
        let input = typed_box(window, cx);
        let focused = input.focus_handle(cx).is_focused(window);
        let shown = format_profile(profile);
        let resync = STATE.with_borrow_mut(|s| std::mem::take(&mut s.resync));
        if (resync || !focused) && input.read(cx).value().as_ref() != shown.as_str() {
            input.update(cx, |s, cx| s.set_value(shown.clone(), window, cx));
        }
        let invalid = STATE.with_borrow(|s| s.invalid.clone());
        let title = i18n::t("field.profile").to_uppercase();
        let check = if invalid.is_some() { Check::Error } else { Check::Fine };
        let (fill, edge) = field::well(&t, check, if focused { 1. } else { 0. });
        let field = div()
            .id("profile-typed")
            .w(px(BOX_W))
            .px(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .border_1()
            .border_color(edge)
            .bg(fill)
            .text_size(px(FS_11))
            .text_color(t.text)
            .child(Input::new(&input).appearance(false).bordered(false).focus_bordered(false).p_0())
            .map(|d| {
                let why: SharedString = invalid.clone().unwrap_or_else(|| i18n::t("fillet.profile.valueTip")).into();
                d.tooltip(crate::ui::tooltip::text(why))
            });
        let head = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .text_size(px(FS_10_5))
            .child(div().mr_auto().font_weight(FontWeight::BOLD).text_color(t.text_mute).child(title))
            .child(field)
            .child(
                div()
                    .min_w(px(WORD_W))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(describe_profile(profile)),
            );
        let presets = PANEL.iter().map(|(key, value)| {
            let (set, value) = (set.clone(), *value);
            let on = (value - profile).abs() < PROFILE_DETENT / 2.0;
            let label = i18n::t(key);
            let tip: SharedString =
                tr!("fillet.profile.presetTip", label = label.clone(), value = format_profile(value)).into();
            let color = if on { t.accent_hot } else { t.text_dim };
            let wash = if on { Wash::default() } else { Wash::bg(t.hover_wash).fg(t.text) };
            let tile = div().id(ElementId::Name(format!("profile-preset:{key}").into()));
            hover_wash(ElementId::Name(format!("profile-preset-wash:{key}").into()), tile, wash)
                .flex_1()
                .min_w(px(S_7))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(S_0))
                .pt(px(S_1))
                .pb(px(TILE_PB))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .cursor_pointer()
                .text_size(px(FS_10_5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .when(on, |d| d.bg(t.accent.mix(0.24, t.panel)))
                .tooltip(crate::ui::tooltip::text(tip))
                .child(glyph(value, TILE_GLYPH_PX, Hsla::from(color), &t))
                .child(label)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    set(value, cx);
                    STATE.with_borrow_mut(|s| s.resync = true);
                    window.refresh();
                })
        });
        let ends = div()
            .flex()
            .justify_between()
            .text_size(px(FS_10_5))
            .text_color(t.text_mute)
            .child(i18n::t("fillet.profile.endChord"))
            .child(i18n::t("fillet.profile.endSharp"));
        let body = div()
            .w(px(TRACK_PX))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .on_mouse_down_out(|e, window, _| {
                let on_chip = STATE.with_borrow(|s| s.chip.is_some_and(|b| b.contains(&e.position)));
                if !on_chip && close() {
                    window.refresh();
                }
            })
            .on_key_down(|e, window, cx| {
                if e.keystroke.key == "escape" && close() {
                    cx.stop_propagation();
                    window.refresh();
                }
            })
            .child(head)
            .child(div().flex().gap(px(S_1)).children(presets))
            .child(slider(profile, set, &t))
            .child(ends);
        crate::ui::popover::Popover::new("profile-panel").at(at).child(body)
    }
}

/// The panel's value box, made once and kept, its Enter and blur write the typed profile.
fn typed_box(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    if let Some(input) = STATE.with_borrow(|s| s.input.as_ref().map(|(i, _)| i.clone())) {
        return input;
    }
    let input = cx.new(|cx| InputState::new(window, cx));
    let sub = cx.subscribe(&input, move |input, e: &InputEvent, cx| {
        if !matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            return;
        }
        let Some(set) = STATE.with_borrow(|s| s.set.clone().filter(|_| s.open.is_some())) else { return };
        match typed_profile(&input.read(cx).value()) {
            Ok(p) => {
                STATE.with_borrow_mut(|s| (s.invalid, s.resync) = (None, true));
                set(p, cx);
            }
            Err(why) => STATE.with_borrow_mut(|s| s.invalid = Some(why)),
        }
        cx.refresh_windows();
    });
    STATE.with_borrow_mut(|s| s.input = Some((input.clone(), sub)));
    input
}

/// The base slider filled from the chamfer end to the value, a tick at the round.
fn slider(profile: f64, set: SetProfile, t: &Theme) -> impl IntoElement {
    let at = fraction_from(profile) as f32;
    let set2 = set.clone();
    let capture = canvas(
        |bounds, _, _| STATE.with_borrow_mut(|s| s.track = Some(bounds)),
        move |_, _, window, _| {
            if !STATE.with_borrow(|s| s.sliding) {
                return;
            }
            let set = set2.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                if let Some(p) = slid_to(e.position) {
                    set(p, cx);
                    STATE.with_borrow_mut(|s| s.resync = true);
                }
                window.refresh();
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    STATE.with_borrow_mut(|s| s.sliding = false);
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .size_full();
    let bar = |l: f32, w: f32, c: Rgb| {
        div()
            .absolute()
            .top(px((THUMB_PX - 4.0) / 2.0))
            .left(relative(l))
            .w(relative(w))
            .h(px(S_1))
            .rounded(px(R_PILL))
            .bg(c)
    };
    let round_tick = div()
        .absolute()
        .top(px(S_0))
        .left(relative(0.5))
        .ml(px(S_0 * -0.5))
        .w(px(S_0))
        .h(px(THUMB_PX - 2.0 * S_0))
        .rounded_full()
        .bg(t.text_mute);
    let thumb = div()
        .absolute()
        .top_0()
        .left(relative(at))
        .ml(px(THUMB_PX * -at))
        .size(px(THUMB_PX))
        .rounded_full()
        .bg(t.accent_hot)
        .border_1()
        .border_color(t.panel);
    div()
        .id("profile-slider")
        .relative()
        .w(px(TRACK_PX))
        .h(px(THUMB_PX))
        .mt(px(S_0))
        .cursor_pointer()
        .child(bar(0.0, 1.0, t.check_off))
        .child(bar(0.0, at, t.accent))
        .child(round_tick)
        .child(thumb)
        .child(capture)
        .on_mouse_down(MouseButton::Left, move |e, window, cx| {
            cx.stop_propagation();
            STATE.with_borrow_mut(|s| s.sliding = true);
            if let Some(p) = slid_to(e.position) {
                set(p, cx);
                STATE.with_borrow_mut(|s| s.resync = true);
            }
            window.refresh();
        })
}

fn slid_to(at: Point<Pixels>) -> Option<f64> {
    let b = STATE.with_borrow(|s| s.track)?;
    Some(profile_on_track(track_at(at.x.as_f32(), b.left().as_f32(), b.size.width.as_f32())))
}
