//! What every kit component resolves to: a [`Look`] for a [`Status`], one pure function per component, so a test
//! can read the style of a state and the gallery can force one without a pointer.

use gpui::*;

use super::tokens::*;
use crate::motion;
use crate::theme::{Rgb, Theme};

/// The interaction state of a control. `hover`, `press` and `on` are eased, 0 at rest and 1 fully on, as a CSS
/// `transition` runs them, `focus` and `disabled` switch at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub hover: f32,
    pub press: f32,
    pub on: f32,
    pub focus: bool,
    pub disabled: bool,
}

impl Status {
    pub const REST: Status = Status { hover: 0., press: 0., on: 0., focus: false, disabled: false };
    pub const HOVER: Status = Status { hover: 1., ..Self::REST };
    pub const ACTIVE: Status = Status { hover: 1., press: 1., ..Self::REST };
    pub const FOCUS: Status = Status { focus: true, ..Self::REST };
    pub const ON: Status = Status { on: 1., ..Self::REST };
    pub const DISABLED: Status = Status { disabled: true, ..Self::REST };

    /// Hover as the pointer would give it, nothing while disabled, `:hover:not(:disabled)`.
    pub fn hot(&self) -> f32 {
        if self.disabled {
            0.
        } else {
            self.hover
        }
    }

    pub fn pressed(&self) -> f32 {
        if self.disabled {
            0.
        } else {
            self.press
        }
    }

    pub fn with_on(self, on: bool) -> Self {
        Status { on: if on { 1. } else { 0. }, ..self }
    }

    /// The gallery's states, named as the gallery labels them.
    pub const ALL: [(&'static str, Status); 6] = [
        ("rest", Self::REST),
        ("hover", Self::HOVER),
        ("active", Self::ACTIVE),
        ("focus", Self::FOCUS),
        ("selected", Self::ON),
        ("disabled", Self::DISABLED),
    ];
}

/// `from` blended toward `to` by `p`, exactly `from` at 0 and `to` at 1.
pub fn lerp(from: Rgb, to: Rgb, p: f32) -> Rgb {
    if p <= 0. {
        from
    } else if p >= 1. {
        to
    } else {
        motion::mix(from, to, p).into()
    }
}

/// CSS padding, top, right, bottom, left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad(pub f32, pub f32, pub f32, pub f32);

impl Pad {
    pub const ZERO: Pad = Pad(0., 0., 0., 0.);
    /// `padding: y x`.
    pub const fn yx(y: f32, x: f32) -> Pad {
        Pad(y, x, y, x)
    }
}

/// The resolved style of one component in one state.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub bg: Rgb,
    pub fg: Rgb,
    pub edge: Rgb,
    pub edge_w: f32,
    pub radius: f32,
    pub squircle: bool,
    pub pad: Pad,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub min_w: Option<f32>,
    pub min_h: Option<f32>,
    pub text: f32,
    pub weight: FontWeight,
    pub opacity: f32,
    pub shadow: Vec<BoxShadow>,
    /// The margin a pressed box takes each side, x then y, see [`Look::press`].
    pub inset: (f32, f32),
}

impl Look {
    pub fn new(t: &Theme) -> Look {
        Look {
            bg: Rgb::TRANSPARENT,
            fg: t.text,
            edge: Rgb::TRANSPARENT,
            edge_w: 0.,
            radius: 0.,
            squircle: false,
            pad: Pad::ZERO,
            w: None,
            h: None,
            min_w: None,
            min_h: None,
            text: FS_13,
            weight: W_REGULAR,
            opacity: 1.,
            shadow: vec![],
            inset: (0., 0.),
        }
    }

    /// `:active:not(:disabled) { transform: scale(scale) }`. GPUI has no transform on a div, so the box shrinks inside
    /// a margin that keeps its footprint; an auto sized side gives the inset up from its padding, its content keeps
    /// its size, and an auto width is taken as the height.
    pub fn press(mut self, scale: f32, s: Status) -> Look {
        let k = motion::press_scale(scale, s.pressed());
        if k >= 1. {
            return self;
        }
        let auto_h = self.pad.0 + self.pad.2 + f32::from(line_normal(self.text)) + 2. * self.edge_w;
        let h = self.h.or(self.min_h).unwrap_or(auto_h);
        let (mut dx, mut dy) = motion::press_inset(self.w.unwrap_or(h), h, k);
        match self.w {
            Some(w) => self.w = Some(w - 2. * dx),
            None => {
                dx = dx.min(self.pad.1).min(self.pad.3);
                self.pad.1 -= dx;
                self.pad.3 -= dx;
            }
        }
        match self.h {
            Some(h) => self.h = Some(h - 2. * dy),
            None => {
                dy = dy.min(self.pad.0).min(self.pad.2);
                self.pad.0 -= dy;
                self.pad.2 -= dy;
                self.min_h = self.min_h.map(|h| h - 2. * dy);
            }
        }
        self.inset = (dx, dy);
        self
    }

    /// The `:focus-visible` ring of _base.scss, outside the box.
    pub fn focus_ring(mut self, t: &Theme, on: bool) -> Look {
        if on {
            self.shadow.push(css_shadow(0., 0., 0., FOCUS_GAP, t.bg));
            self.shadow.push(css_shadow(0., 0., 0., FOCUS_RING, t.accent_glow()));
        }
        self
    }

    pub fn apply<E: Styled>(&self, e: E) -> E {
        let mut e = e
            .bg(self.bg)
            .text_color(self.fg)
            .rounded(px(self.radius))
            .text_size(px(self.text))
            .line_height(line_normal(self.text))
            .font_weight(self.weight)
            .pt(px(self.pad.0))
            .pr(px(self.pad.1))
            .pb(px(self.pad.2))
            .pl(px(self.pad.3))
            .opacity(self.opacity)
            .shadow(self.shadow.clone());
        if self.edge_w > 0. {
            e = e.border(px(self.edge_w)).border_color(self.edge);
        }
        if self.squircle {
            e = e.squircle();
        }
        if let Some(w) = self.w {
            e = e.w(px(w)).flex_none();
        }
        if let Some(h) = self.h {
            e = e.h(px(h));
        }
        if let Some(w) = self.min_w {
            e = e.min_w(px(w));
        }
        if let Some(h) = self.min_h {
            e = e.min_h(px(h));
        }
        if self.inset != (0., 0.) {
            e = e.mx(px(self.inset.0)).my(px(self.inset.1));
        }
        e
    }
}

/// Draws `el` through `paint` in its state: `forced` as given, for the gallery and tests, or else eased off the
/// pointer over --t-fast with `status` holding the given on, focus and disabled parts.
pub fn stateful(
    id: ElementId,
    el: Stateful<Div>,
    status: Status,
    forced: Option<Status>,
    paint: impl Fn(Stateful<Div>, Status) -> Stateful<Div> + 'static,
) -> AnyElement {
    if let Some(s) = forced {
        return paint(el, s).into_any_element();
    }
    motion::hover(id, el, move |d, m| paint(d, Status { hover: m.hover, press: m.press, on: m.on, ..status }))
        .on(status.on > 0.5)
        .press()
        .into_any_element()
}

type ClickFn = std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The parts every interactive kit component shares: its id, given state and click handler.
#[derive(Clone)]
pub struct Ctl {
    pub id: ElementId,
    pub status: Status,
    pub forced: Option<Status>,
    pub click: Option<ClickFn>,
    /// The ring of a control Tab reaches, None for one it passes.
    pub ring: Option<Vec<BoxShadow>>,
}

/// Makes `el` a stop for Tab with a focus ring. Note: a press must not take the focus, single key shortcuts would then
/// miss the shell, so it only ends the field typed in.
pub fn tab_stop<E: StatefulInteractiveElement>(el: E, ring: Vec<BoxShadow>) -> E {
    el.tab_index(0).focus_visible(|s| s.shadow(ring)).on_mouse_down(MouseButton::Left, |_, window, cx| {
        window.blur(cx);
        window.prevent_default();
    })
}

pub fn focus_ring(t: &Theme) -> Vec<BoxShadow> {
    vec![css_shadow(0., 0., 0., FOCUS_GAP, t.bg), css_shadow(0., 0., 0., FOCUS_RING, t.accent_glow())]
}

impl Ctl {
    pub fn new(id: impl Into<ElementId>) -> Ctl {
        Ctl { id: id.into(), status: Status::REST, forced: None, click: None, ring: None }
    }

    /// The element the component builds on, clickable unless disabled.
    pub fn root(&self) -> Stateful<Div> {
        let mut d = div().id(self.id.clone());
        #[cfg(test)]
        {
            d = d.debug_selector(|| self.id.to_string());
        }
        if let (Some(f), false) = (self.click.clone(), self.status.disabled) {
            d = d.cursor_pointer().on_click(move |e, w, cx| f(e, w, cx));
            if let Some(ring) = self.ring.clone() {
                d = tab_stop(d, ring);
            }
        }
        d
    }

    /// The state a style function sees when nothing eases it, the given one or the forced one.
    pub fn now(&self) -> Status {
        self.forced.unwrap_or(self.status)
    }
}

/// Vue-style props shared by the interactive components.
pub trait Control: Sized {
    fn ctl(&mut self) -> &mut Ctl;

    /// `:disabled`.
    fn disabled(mut self, v: bool) -> Self {
        self.ctl().status.disabled = v;
        self
    }
    /// `.active`, `.selected` or `.on`, whichever the FC1 class calls it.
    fn selected(mut self, v: bool) -> Self {
        let s = self.ctl().status;
        self.ctl().status = s.with_on(v);
        self
    }
    /// `:focus-visible`, for a caller that tracks the focus handle.
    fn focused(mut self, v: bool) -> Self {
        self.ctl().status.focus = v;
        self
    }
    /// Tab reaches it and Enter or Space presses it.
    fn tab_stop(mut self, t: &Theme) -> Self {
        self.ctl().ring = Some(focus_ring(t));
        self
    }
    /// Draws a fixed state and ignores the pointer, for the gallery.
    fn force(mut self, s: Status) -> Self {
        self.ctl().forced = Some(s);
        self
    }
    fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ctl().click = Some(std::rc::Rc::new(f));
        self
    }
}

/// The id of the `i`th part of a component.
pub fn child_id(id: &ElementId, i: usize) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(id.clone()), i.to_string().into())
}

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;
