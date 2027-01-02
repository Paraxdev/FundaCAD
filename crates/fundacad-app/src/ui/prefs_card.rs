//! FC1 _prefs.scss: `.prefs-panel`, `.prefs-nav`, `.prefs-nav-btn`, `.prefs-pane-title`, `.prefs-grid`, `.pref-card`,
//! `.pref-head`, `.pref-head.pref-sub`, `.pref-title`, `.pref-hint`, `.prefs-readout` and `.pref-warning`.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

/// `.pref-head { min-height: 30px }`, the control height it lines up with.
pub const HEAD_MIN_H: f32 = PREF_CONTROL;
/// `.modal-panel.prefs-panel { width: min(960px, 94vw); height: min(680px, 88vh) }`.
pub const PANEL_W: f32 = 960.;
pub const PANEL_H: f32 = 680.;
pub const PANEL_MAX: (f32, f32) = (0.94, 0.88);
/// `.modal-body.prefs { grid-template-columns: 190px .. }`.
pub const NAV_W: f32 = 190.;
/// `.prefs-grid { grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)) }`.
pub const CARD_MIN_W: f32 = 290.;
/// `.pref-card .sm-select { max-width: 60% }`.
pub const SELECT_MAX_W: f32 = 0.6;

pub fn look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_4, S_4);
    l.edge_w = BORDER;
    l.edge = lerp(t.line, t.line_strong, s.hot());
    l.radius = R_CARD;
    l.squircle = true;
    l.bg = t.panel_2;
    l
}

pub fn title_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_14;
    l.weight = W_600;
    l
}

pub fn hint_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_12_5;
    l.fg = t.text_dim;
    l
}

/// `.prefs-readout`, the value a slider card shows beside its title.
pub fn readout_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_13;
    l.fg = t.text_dim;
    l
}

/// `.pref-warning`: a warn edged note on the warn colour at 10%.
pub fn warning_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_2, S_3);
    l.edge_w = BORDER;
    l.edge = t.warn;
    l.radius = R_ROW;
    l.squircle = true;
    l.bg = t.warn.alpha(t.warn.a * 0.1);
    l.text = FS_13;
    l
}

/// `.prefs-pane-title`.
pub fn pane_title_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_18;
    l.weight = W_600;
    l
}

/// `.prefs-nav-btn`, and `.active` as on.
pub fn nav_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_2, S_3);
    l.edge_w = BORDER;
    l.radius = R_LG;
    l.squircle = true;
    l.text = FS_14;
    l.bg = lerp(lerp(Rgb::TRANSPARENT, t.raised, s.hot()), t.accent_tint, s.on);
    l.edge = lerp(Rgb::TRANSPARENT, t.accent_tint_2, s.on);
    l.fg = lerp(lerp(t.text_dim, t.text, s.hot()), t.accent_hot, s.on);
    if s.on > 0.5 {
        l.weight = W_600;
    }
    if s.focus {
        l.shadow.push(focus_inset(t));
    }
    l
}

fn lh(fs: f32) -> Pixels {
    px((fs * LH_1_5).round())
}

/// A `.pref-hint` paragraph.
pub fn hint(t: &Theme, h: impl Into<SharedString>) -> Div {
    hint_look(t).apply(div()).line_height(lh(FS_12_5)).child(h.into())
}

/// A `.pref-hint` in the error colour, `.prefs-theme-error`.
pub fn error(t: &Theme, h: impl Into<SharedString>) -> Div {
    hint(t, h).text_color(t.error)
}

pub fn readout(t: &Theme, v: impl Into<SharedString>) -> Div {
    readout_look(t).apply(div()).flex_none().child(v.into())
}

pub fn warning(t: &Theme, w: impl Into<SharedString>) -> Div {
    warning_look(t).apply(div()).line_height(lh(FS_13)).child(w.into())
}

pub fn pane_title(t: &Theme, title: impl Into<SharedString>) -> Div {
    pane_title_look(t).apply(div()).child(title.into())
}

/// One `.prefs-nav-btn`.
#[derive(IntoElement)]
pub struct NavButton {
    ctl: Ctl,
    label: SharedString,
}

impl NavButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        NavButton { ctl: Ctl::new(id), label: label.into() }
    }
}

impl Control for NavButton {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for NavButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let NavButton { mut ctl, label } = self;
        let el = ctl.stop(window, cx).flex().items_center();
        let el = el.when(super::compact::on(), |d| d.flex_none().min_h(px(super::compact::TARGET)).whitespace_nowrap());
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            nav_look(&t, s).apply(d).child(div().min_w_0().child(label.clone()))
        })
    }
}

type HeadClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A preferences card: its title with the control beside it, a hint, then any further rows. An empty title with
/// no control leaves the head out.
#[derive(IntoElement)]
pub struct PrefsCard {
    ctl: Ctl,
    title: SharedString,
    hint: Option<SharedString>,
    control: Option<AnyElement>,
    head_click: Option<HeadClick>,
    rows: Vec<AnyElement>,
}

impl PrefsCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        PrefsCard { ctl: Ctl::new(id), title: title.into(), hint: None, control: None, head_click: None, rows: vec![] }
    }
    /// `label.pref-head`: the whole head presses the control, as a switch's label does.
    pub fn on_head_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.head_click = Some(Rc::new(f));
        self
    }
    pub fn hint(mut self, h: impl Into<SharedString>) -> Self {
        self.hint = Some(h.into());
        self
    }
    pub fn control(mut self, c: impl IntoElement) -> Self {
        self.control = Some(c.into_any_element());
        self
    }
}

impl Control for PrefsCard {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl ParentElement for PrefsCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

/// `.pref-head`, and with `sub` the `.pref-sub` rule above a second setting in one card. A control that does not
/// fit beside its title goes under it.
pub fn head(t: &Theme, title: impl Into<SharedString>, sub: bool) -> Div {
    let d =
        div().flex().flex_wrap().items_center().justify_between().gap_x(px(S_3)).gap_y(px(S_2)).min_h(px(HEAD_MIN_H));
    let d = if sub { d.mt(px(S_1)).pt(px(S_3)).border_t(px(BORDER)).border_color(t.line) } else { d };
    d.child(title_look(t).apply(div()).min_w_0().child(title.into()))
}

impl RenderOnce for PrefsCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let PrefsCard { ctl, title, hint, control, head_click, rows } = self;
        let headless = title.is_empty() && control.is_none();
        let head = (!headless).then(|| {
            let d = head(&t, title, false).children(control).id(child_id(&ctl.id, 0));
            d.when_some(head_click, |d, f| d.cursor_pointer().on_click(move |e, w, cx| f(e, w, cx)))
        });
        let body = div().flex().flex_col().gap(px(S_2)).children(head).children(hint.map(|h| self::hint(&t, h)));
        let body = body.children(rows);
        // Only the edge eases, and the children are built once, so the card wraps the eased frame around them.
        let frame = {
            let t = t.clone();
            stateful(ctl.id.clone(), ctl.root().absolute().inset_0(), ctl.status, ctl.forced, move |d, s| {
                let l = look(&t, s);
                d.rounded(px(l.radius)).squircle().border(px(l.edge_w)).border_color(l.edge)
            })
        };
        let l = look(&t, ctl.now());
        Look { edge_w: 0., ..l }.apply(div()).relative().h_full().child(body).child(frame)
    }
}

#[cfg(test)]
#[path = "prefs_card_tests.rs"]
mod tests;
