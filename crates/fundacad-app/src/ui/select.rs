//! FC1 components/ui/Select.vue: the `.sm-select.select-trigger` button in _modals.scss (and `.pref-card
//! .sm-select` in _prefs.scss as the `pref` size), opening a `.select-pop` Popover with a ChoiceList.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::*;

use super::choice_list::{Choice, ChoiceList};
use super::look::*;
use super::popover::{Kind, Popover};
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

/// `.sm-select`'s right padding, which clears its drawn caret.
pub const CARET_PAD: f32 = 26.;
/// `.sm-select`'s caret, two 5px halves set 9 and 14px in from the right edge.
pub const CARET: f32 = 10.;
/// `.pref-card .sm-select { min-width: 150px }`.
pub const PREF_MIN_W: f32 = 150.;

pub fn look(t: &Theme, pref: bool, s: Status) -> Look {
    let mut l = Look::new(t);
    l.bg = t.panel_2;
    l.edge_w = BORDER;
    l.edge = lerp(lerp(t.line_strong, t.edge_hover(), s.hot()), t.accent, s.on.max(if s.focus { 1. } else { 0. }));
    l.pad = Pad(S_2, CARET_PAD, S_2, S_3);
    super::field::glass_input(t, &mut l, s);
    // A `<button>`: _layout.scss `button:hover` outranks the glass wash, and gives it weight 500.
    l.bg = lerp(l.bg, t.raised, s.hot());
    l.weight = W_500;
    if s.on > 0. {
        l.edge = lerp(l.edge, t.accent, s.on);
    }
    l.text = FS_11;
    if pref {
        l.h = Some(t.hit(PREF_CONTROL));
        l.min_w = Some(PREF_MIN_W);
        l.text = FS_13;
        l.pad = Pad(0., CARET_PAD, 0., S_3);
    }
    if s.disabled {
        l.opacity = DISABLED_SELECT;
    }
    l
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

thread_local! {
    static OPEN: RefCell<Option<WeakEntity<bool>>> = const { RefCell::new(None) };
}

/// Closes the open list, if any, so a window's Esc can shut it before closing itself. The list holds no focus,
/// so its own key handler would never see the key.
pub fn close_open(cx: &mut App) -> bool {
    let Some(open) = OPEN.with(|o| o.borrow_mut().take()).and_then(|w| w.upgrade()) else { return false };
    let was = *open.read(cx);
    open.update(cx, |o, cx| {
        *o = false;
        cx.notify();
    });
    was
}

/// `<Select v-model :options :disabled />`. The open state is kept per id.
#[derive(IntoElement)]
pub struct Select {
    ctl: Ctl,
    options: Vec<Choice>,
    value: SharedString,
    pref: bool,
    pick: Option<Pick>,
}

impl Select {
    pub fn new(id: impl Into<ElementId>, options: Vec<Choice>, value: impl Into<SharedString>) -> Self {
        Select { ctl: Ctl::new(id), options, value: value.into(), pref: false, pick: None }
    }
    /// The 30px select of a preferences card.
    pub fn pref(mut self) -> Self {
        self.pref = true;
        self
    }
    pub fn on_change(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(f));
        self
    }
}

impl Control for Select {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Select { mut ctl, options, value, pref, pick } = self;
        let open = window.use_keyed_state(child_id(&ctl.id, 0), cx, |_, _| false);
        let really_open = *open.read(cx);
        let is_open = really_open || ctl.forced.is_some_and(|s| s.on > 0.);
        ctl.status = ctl.status.with_on(is_open);
        let shown = options.iter().find(|o| o.value == value).map_or(value.clone(), |o| o.label.clone());
        let mut el = ctl.root().relative().flex().items_center().w_full();
        if !ctl.status.disabled {
            let open = open.clone();
            el = el.cursor_pointer().on_click(move |_, _, cx| {
                open.update(cx, |o, cx| {
                    *o = !*o;
                    cx.notify();
                })
            });
        }
        let trigger = stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = look(&t, pref, s);
            l.apply(d)
                .child(
                    div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(shown.clone()),
                )
                .child(div().absolute().right(px(S_2)).child(super::icon("caretDown", CARET, t.text_dim)))
        });
        let list =
            really_open.then(|| {
                OPEN.with(|o| *o.borrow_mut() = Some(open.downgrade()));
                let close = open.clone();
                let list = ChoiceList::new(child_id(&ctl.id, 1), options, value).on_change(move |v, w, cx| {
                    close.update(cx, |o, cx| {
                        *o = false;
                        cx.notify();
                    });
                    if let Some(p) = &pick {
                        p(v, w, cx);
                    }
                });
                let pop = Popover::new(child_id(&ctl.id, 2)).kind(Kind::Select).child(list);
                let shut = open.clone();
                // A press anywhere else only closes the list, as the native picker does, so it neither reopens
                // it from the trigger nor reaches what is under it.
                let pop = div().child(pop).on_mouse_down_out(move |_, _, cx| {
                    cx.stop_propagation();
                    shut.update(cx, |o, cx| {
                        *o = false;
                        cx.notify();
                    })
                });
                div().absolute().top_full().left_0().mt(px(S_1)).child(
                    deferred(anchored().snap_to_window_with_margin(px(S_2)).child(pop)).with_priority(Z_MODAL + 1),
                )
            });
        div().relative().w_full().child(trigger).children(list)
    }
}

#[cfg(test)]
#[path = "select_tests.rs"]
mod tests;
