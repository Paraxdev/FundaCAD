//! profileChip.ts on the popup's profile switch: a drag sideways scrubs the profile, a press that never moved opens
//! the preset panel under the chip, and a press outside it or Esc closes it.

#[cfg(test)]
#[path = "profile_chip_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::blend::{
    describe_profile, format_profile, fraction_from, profile_from, scrub_fraction, snap_profile, PANEL,
};
use crate::i18n::{self, tr};
use crate::theme::{ActiveTheme, S_1, S_2};
use crate::ui::button::{Button, Variant};
use crate::ui::look::Control as _;
use crate::ui::popover::Popover;
use crate::ui::text;
use crate::ui::tokens::FS_11;

/// profileChip.ts: a press that moves less than this is still a click.
const CLICK_SLOP_PX: f32 = 3.0;

pub type SetProfile = Rc<dyn Fn(f64, &mut Window, &mut App)>;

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
        let p = snap_profile(profile_from(self.f));
        if p == self.sent {
            return None;
        }
        self.sent = p;
        Some(p)
    }
}

#[derive(Default)]
struct State {
    scrub: Option<Scrub>,
    /// The popup whose panel is open.
    open: Option<SharedString>,
    chip: Option<Bounds<Pixels>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Closes an open panel, true when one was open, so Esc closes it before it cancels the tool.
pub fn close() -> bool {
    STATE.with_borrow_mut(|s| s.open.take().is_some())
}

/// Drops the panel and any scrub, for a popup that went away or gave way to another.
pub fn forget() {
    STATE.with_borrow_mut(|s| (s.open, s.scrub) = (None, None));
}

/// The chip `d` with the scrub and the panel, for the popup `id` on a fillet whose profile is `profile`.
pub fn wrap(id: SharedString, profile: f64, set: SetProfile) -> impl Fn(Stateful<Div>) -> AnyElement {
    move |d| {
        let open = STATE.with_borrow(|s| s.open.as_ref() == Some(&id));
        let d = d.on_mouse_down(MouseButton::Left, move |e, window, cx| {
            cx.stop_propagation();
            STATE.with_borrow_mut(|s| s.scrub = Some(Scrub::new(e.position.x.as_f32(), profile)));
            window.refresh();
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
                        set(p, window, cx);
                    }
                });
                let id = id2.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, _| {
                    if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                        return;
                    }
                    STATE.with_borrow_mut(|s| {
                        if s.scrub.take().is_some_and(|sc| !sc.moved) {
                            s.open = if s.open.as_ref() == Some(&id) { None } else { Some(id.clone()) };
                        }
                    });
                    window.refresh();
                });
            },
        )
        .absolute()
        .size_full();
        let at = STATE.with_borrow(|s| s.chip).map(|b| point(b.left(), b.bottom() + px(S_1)));
        // Note: the popup row stretches its chips, a block wrapper would leave this one at its text height.
        div()
            .relative()
            .flex_none()
            .flex()
            .child(d.relative().child(track))
            .when_some(at.filter(|_| open), |w, at| w.child(panel(profile, at, set.clone())))
            .into_any_element()
    }
}

/// profileChip.ts open: the head with the value in words and the five presets, the one in force lit.
fn panel(profile: f64, at: Point<Pixels>, set: SetProfile) -> impl IntoElement {
    let head = format!("{} · {}", format_profile(profile), describe_profile(profile));
    let presets = PANEL.iter().map(|(key, value)| {
        let set = set.clone();
        let value = *value;
        Button::new(ElementId::Name(format!("profile-preset:{key}").into()), i18n::t(key))
            .variant(Variant::Accent)
            .selected((value - profile).abs() < super::blend::PROFILE_DETENT / 2.0)
            .on_click(move |_, window, cx| set(value, window, cx))
    });
    let body = div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .on_mouse_down_out(|e, window, _| {
            let on_chip = STATE.with_borrow(|s| s.chip.is_some_and(|b| b.contains(&e.position)));
            if !on_chip && close() {
                window.refresh();
            }
        })
        .child(ProfileHead(head))
        .child(div().flex().gap(px(S_1)).children(presets));
    Popover::new("profile-panel").at(at).child(body)
}

#[derive(IntoElement)]
struct ProfileHead(String);

impl RenderOnce for ProfileHead {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme();
        let title = tr!("fillet.profile.valueTip");
        text(t, FS_11).flex().justify_between().gap(px(S_2)).text_color(t.text_dim).child(title).child(self.0)
    }
}
