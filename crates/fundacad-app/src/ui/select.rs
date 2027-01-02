//! FC1 components/ui/Select.vue: the `.sm-select.select-trigger` button in _modals.scss (and `.pref-card
//! .sm-select` in _prefs.scss as the `pref` size), opening a `.select-pop` Popover with a ChoiceList. Focus stays on
//! the trigger, which a Tab reaches, and its keys move the list's active row.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::choice_list::{Choice, ChoiceList};
use super::field::{well, Check};
use super::look::*;
use super::popover::{Kind, Popover};
use super::reach;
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
    l.edge_w = BORDER;
    l.radius = R_LG;
    l.squircle = true;
    l.pad = Pad(S_2, CARET_PAD, S_2, S_3);
    (l.bg, l.edge) = well(t, Check::Fine, s.on.max(if s.focus { 1. } else { 0. }));
    l.bg = lerp(l.bg, t.raised, s.hot());
    l.weight = W_500;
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
    l.focus_ring(t, s.focus)
}

/// useRovingFocus.ts rovingIndex down a list that does not wrap: where `key` moves the active row from `from`, None
/// when the key is not one of the list's or every row is disabled.
pub fn roving(key: &str, from: Option<usize>, disabled: &[bool]) -> Option<usize> {
    let first = disabled.iter().position(|d| !d)?;
    let last = disabled.iter().rposition(|d| !d)?;
    let step: isize = match key {
        "home" => return Some(first),
        "end" => return Some(last),
        "down" => 1,
        "up" => -1,
        _ => return None,
    };
    let Some(from) = from.filter(|&f| f < disabled.len()) else {
        return Some(if step > 0 { first } else { last });
    };
    let mut i = from as isize;
    loop {
        i += step;
        match usize::try_from(i).ok().and_then(|i| disabled.get(i)) {
            None => return Some(from),
            Some(false) => return Some(i as usize),
            Some(true) => {}
        }
    }
}

/// rovingStop: the selected row when it is enabled, else the first enabled one.
pub fn roving_stop(selected: Option<usize>, disabled: &[bool]) -> Option<usize> {
    selected.filter(|&i| disabled.get(i) == Some(&false)).or_else(|| disabled.iter().position(|d| !d))
}

/// Select.vue typeAhead over the typed `buffer`, lower case: a repeated letter cycles through the rows it starts, a
/// word keeps the active row while it still fits.
pub fn type_ahead(buffer: &str, active: Option<usize>, rows: &[(SharedString, bool)]) -> Option<usize> {
    let first = buffer.chars().next()?;
    let cycling = buffer.chars().all(|c| c == first);
    let needle = if cycling { first.to_string() } else { buffer.to_string() };
    let n = rows.len();
    let from = match (cycling, active) {
        (true, Some(a)) => a + 1,
        (_, a) => a.unwrap_or(0),
    };
    (0..n).map(|k| (from + k) % n).find(|&i| !rows[i].1 && rows[i].0.to_lowercase().starts_with(&needle))
}

const TYPE_AHEAD: Duration = Duration::from_millis(500);

/// The keyboard's place in the open list.
#[derive(Default)]
struct Nav {
    active: Option<usize>,
    buffer: String,
    typed: Option<Instant>,
    /// Set when the pointer opened the list outside a dialog.
    back: Option<Back>,
}

/// Who takes the keys when the list closes.
#[derive(Clone)]
enum Back {
    View,
    Focus(WeakFocusHandle),
}

impl Back {
    fn give(back: Option<Back>, window: &mut Window, cx: &mut App) {
        match back {
            None => {}
            Some(Back::View) => window.blur(cx),
            Some(Back::Focus(f)) => match f.upgrade() {
                Some(f) => window.focus(&f, cx),
                None => window.blur(cx),
            },
        }
    }
}

impl Nav {
    fn typed(&mut self, ch: &str, rows: &[(SharedString, bool)]) {
        if self.typed.is_none_or(|at| at.elapsed() > TYPE_AHEAD) {
            self.buffer.clear();
        }
        self.typed = Some(Instant::now());
        self.buffer.push_str(&ch.to_lowercase());
        if let Some(i) = type_ahead(&self.buffer, self.active, rows) {
            self.active = Some(i);
        }
    }

    fn buffering(&self) -> bool {
        !self.buffer.is_empty() && self.typed.is_some_and(|at| at.elapsed() <= TYPE_AHEAD)
    }
}

/// The character a key types into the type-ahead, none for a named key or a chord.
fn typed_char(k: &Keystroke, buffering: bool) -> Option<String> {
    let m = k.modifiers;
    if m.alt || m.control || m.platform || m.function {
        return None;
    }
    let ch = k.key_char.clone().filter(|c| c.chars().count() == 1)?;
    (ch != " " || buffering).then_some(ch)
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

thread_local! {
    static OPEN: RefCell<Option<WeakEntity<bool>>> = const { RefCell::new(None) };
}

/// Closes the open list, if any, so a window's Esc can shut it before closing itself while its trigger is not the
/// focus, after a press elsewhere moved it.
pub fn close_open(cx: &mut App) -> bool {
    let Some(open) = OPEN.with(|o| o.borrow_mut().take()).and_then(|w| w.upgrade()) else { return false };
    let was = *open.read(cx);
    open.update(cx, |o, cx| {
        *o = false;
        cx.notify();
    });
    was
}

/// Whether a list is open, whose Esc then closes it and nothing under it.
pub fn is_open(cx: &App) -> bool {
    OPEN.with(|o| o.borrow().clone()).and_then(|w| w.upgrade()).is_some_and(|o| *o.read(cx))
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

fn trigger(ctl: &Ctl, shown: SharedString, open: bool) -> Stateful<Div> {
    ctl.root()
        .role(Role::ComboBox)
        .aria_label(shown.clone())
        .aria_expanded(open)
        .when(!open && !shown.is_empty(), |d| d.tooltip(super::tooltip::text(shown)))
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Select { mut ctl, options, value, pref, pick } = self;
        let open = window.use_keyed_state(child_id(&ctl.id, 0), cx, |_, _| false);
        let focus = window.use_keyed_state(child_id(&ctl.id, 3), cx, |_, cx| cx.focus_handle().tab_stop(true));
        let focus = focus.read(cx).clone();
        let nav = window.use_keyed_state(child_id(&ctl.id, 4), cx, |_, _| Nav::default());
        let really_open = *open.read(cx);
        ctl.status.focus = !ctl.status.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let (in_dialog, in_section) = (reach::root().is_some(), reach::in_section());
        let is_open = really_open || ctl.forced.is_some_and(|s| s.on > 0.);
        ctl.status = ctl.status.with_on(is_open);
        let shown = options.iter().find(|o| o.value == value).map_or(value.clone(), |o| o.label.clone());
        let mut el = trigger(&ctl, shown.clone(), is_open).relative().flex().items_center().w_full();
        let disabled: Rc<[bool]> = options.iter().map(|o| o.disabled).collect();
        let selected = options.iter().position(|o| o.value == value);
        if !ctl.status.disabled {
            let (open_keys, nav_keys) = (open.clone(), nav.clone());
            let (open, nav, flags) = (open.clone(), nav.clone(), disabled.clone());
            let toggle = move |back: Option<Back>, cx: &mut App| {
                let at = roving_stop(selected, &flags);
                nav.update(cx, |n, _| *n = Nav { active: at, back, ..Nav::default() });
                open.update(cx, |o, cx| {
                    *o = !*o;
                    cx.notify();
                })
            };
            let mut context = KeyContext::default();
            context.add(crate::commands::TYPES_AHEAD);
            context.add(reach::OWNS_TAB);
            if really_open {
                context.add("Input");
            }
            let keys = keys(open_keys, nav_keys, disabled.clone(), &options, selected, pick.clone(), reach::root());
            el = el
                .cursor_pointer()
                .track_focus(&focus)
                .children(reach::probe(&focus))
                .key_context(context)
                .when(!in_dialog, |el| {
                    el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if in_section {
                            window.blur(cx);
                        }
                        window.prevent_default();
                    })
                })
                .on_click(move |e, window, cx| {
                    // Enter and Space reach the trigger as keys, which `keys` takes, not as a click.
                    if !e.is_keyboard() {
                        let back = (!in_dialog).then(|| match window.focused(cx) {
                            Some(f) if !in_section => Back::Focus(f.downgrade()),
                            _ => Back::View,
                        });
                        window.focus(&focus, cx);
                        toggle(back, cx)
                    }
                })
                .on_key_down(keys);
        }
        let trigger = stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = look(&t, pref, s);
            l.apply(d)
                .child(super::row_label(div(), super::row_text(shown.clone())))
                .child(div().absolute().right(px(S_2)).child(super::icon("caretDown", CARET, t.text_dim)))
        });
        let list =
            really_open.then(|| {
                OPEN.with(|o| *o.borrow_mut() = Some(open.downgrade()));
                let close = open.clone();
                let active = nav.read(cx).active;
                let nav = nav.clone();
                let hand_back = Rc::new(move |window: &mut Window, cx: &mut App| {
                    let back = nav.read(cx).back.clone().or(in_section.then_some(Back::View));
                    Back::give(back, window, cx)
                });
                let on_pick = hand_back.clone();
                let list =
                    ChoiceList::new(child_id(&ctl.id, 1), options, value).active(active).on_change(move |v, w, cx| {
                        set_open(&close, false, cx);
                        on_pick(w, cx);
                        if let Some(p) = &pick {
                            p(v, w, cx);
                        }
                    });
                let pop = Popover::new(child_id(&ctl.id, 2)).kind(Kind::Select).child(list);
                let shut = open.clone();
                // A press anywhere else only closes the list, as the native picker does, so it neither reopens
                // it from the trigger nor reaches what is under it.
                let pop = div().child(pop).on_mouse_down_out(move |_, window, cx| {
                    cx.stop_propagation();
                    set_open(&shut, false, cx);
                    hand_back(window, cx);
                });
                div().absolute().top_full().left_0().mt(px(S_1)).child(
                    deferred(anchored().snap_to_window_with_margin(px(S_2)).child(pop)).with_priority(Z_MODAL + 1),
                )
            });
        div().relative().w_full().child(trigger).children(list)
    }
}

type Keys = Box<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

/// Select.vue handleKey on the trigger: closed, Enter, Space, the arrows, Home, End or a letter open the list; open,
/// they move its active row, Enter or Space picks it, Esc closes it and Tab closes it on the way to the next stop.
fn keys(
    open: Entity<bool>,
    nav: Entity<Nav>,
    disabled: Rc<[bool]>,
    options: &[Choice],
    selected: Option<usize>,
    pick: Option<Pick>,
    root: Option<FocusHandle>,
) -> Keys {
    let rows: Rc<[(SharedString, bool)]> = options.iter().map(|o| (o.label.clone(), o.disabled)).collect();
    let values: Rc<[SharedString]> = options.iter().map(|o| o.value.clone()).collect();
    Box::new(move |e, window, cx| {
        let k = &e.keystroke;
        let m = k.modifiers;
        let key = k.key.as_str();
        if key == "tab" && !(m.control || m.alt || m.platform) {
            set_open(&open, false, cx);
            reach::step(root.as_ref(), m.shift, window, cx);
            cx.stop_propagation();
            return;
        }
        if m.control || m.platform {
            return;
        }
        let set = |cx: &mut App, f: &dyn Fn(&mut Nav)| {
            nav.update(cx, |n, cx| {
                f(n);
                cx.notify();
            })
        };
        if !*open.read(cx) {
            let at = match key {
                "home" | "end" => roving(key, None, &disabled),
                "down" | "up" | "enter" | "space" => roving_stop(selected, &disabled),
                _ if typed_char(k, false).is_some() => roving_stop(selected, &disabled),
                _ => return,
            };
            set(cx, &|n| *n = Nav { active: at, ..Nav::default() });
            if let Some(ch) = typed_char(k, false) {
                set(cx, &|n| n.typed(&ch, &rows));
            }
            set_open(&open, true, cx);
            cx.stop_propagation();
            return;
        }
        let buffering = nav.read(cx).buffering();
        let back = nav.read(cx).back.clone();
        let pick_active = (key == "up" && m.alt) || key == "enter" || (key == "space" && !buffering);
        if pick_active {
            set_open(&open, false, cx);
            Back::give(back, window, cx);
            let chosen =
                nav.read(cx).active.filter(|&i| disabled.get(i) == Some(&false)).and_then(|i| values.get(i).cloned());
            if let (Some(v), Some(p)) = (chosen, &pick) {
                p(&v, window, cx);
            }
        } else if key == "escape" {
            set_open(&open, false, cx);
            Back::give(back, window, cx);
        } else if m.alt {
            return;
        } else if let Some(next) = roving(key, nav.read(cx).active, &disabled) {
            set(cx, &|n| n.active = Some(next));
        } else if let Some(ch) = typed_char(k, buffering) {
            set(cx, &|n| n.typed(&ch, &rows));
        } else {
            return;
        }
        cx.stop_propagation();
    })
}

fn set_open(open: &Entity<bool>, on: bool, cx: &mut App) {
    open.update(cx, |o, cx| {
        if *o != on {
            *o = on;
            cx.notify();
        }
    });
}

#[cfg(test)]
#[path = "select_tests.rs"]
mod tests;
