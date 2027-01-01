//! Keyboard reach inside a dialog or a [`section`], whose kit controls are Tab stops. Outside one they take no focus,
//! so a press on the rail or a toolbar leaves the keys with the view.

use std::cell::RefCell;

use gpui::*;

use super::select::roving_stop;
use super::tokens::*;
use crate::theme::ActiveTheme as _;

/// The key context of an element that hears Tab as a key, for [`step`].
pub const OWNS_TAB: &str = "OwnsTab";

/// The key context of an element that hears Esc as a key, for [`leave`].
pub const OWNS_ESC: &str = "OwnsEsc";

/// The window root binds Tab to a focus walk of its own and the shell Esc to its command, which would take the keys
/// before any key listener.
pub fn init(cx: &mut App) {
    crate::shell::numpad::select_on_tab(cx);
    cx.bind_keys([KeyBinding::new("escape", NoAction, Some(OWNS_ESC))]);
    cx.bind_keys(["tab", "shift-tab"].map(|k| KeyBinding::new(k, NoAction, Some(OWNS_TAB))));
}

#[derive(Clone)]
struct Scope {
    /// The dialog's focus, None in a section.
    root: Option<FocusHandle>,
    panes: Vec<ScrollHandle>,
}

thread_local! {
    static SCOPES: RefCell<Vec<Scope>> = const { RefCell::new(Vec::new()) };
    /// The panes outside every scope, whose controls keep their own Tab order.
    static LOOSE: RefCell<Vec<ScrollHandle>> = const { RefCell::new(Vec::new()) };
    /// The control the last Tab reached, until its bounds are known.
    static REVEAL: RefCell<Option<WeakFocusHandle>> = const { RefCell::new(None) };
    /// Where the focused control was last drawn, for tests.
    #[cfg(test)]
    static DRAWN: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
}

enum Part {
    Dialog(FocusHandle),
    Section,
    Pane(ScrollHandle),
}

/// Lays its child out with the scope set, which is when the components under it render.
pub struct Reach {
    part: Part,
    child: AnyElement,
}

/// The controls of `child`, the element tracking `root`, are the dialog's Tab stops.
pub fn dialog(root: &FocusHandle, child: impl IntoElement) -> Reach {
    Reach { part: Part::Dialog(root.clone()), child: child.into_any_element() }
}

/// The controls of `child` are Tab stops of the window it shares with the view, where Tab goes on past the last one and
/// a press with the pointer leaves the keys with the view.
pub fn section(child: impl IntoElement) -> Reach {
    Reach { part: Part::Section, child: child.into_any_element() }
}

/// `child` scrolls by `scroll`, which follows the control Tab reaches in it.
pub fn pane(scroll: &ScrollHandle, child: impl IntoElement) -> Reach {
    Reach { part: Part::Pane(scroll.clone()), child: child.into_any_element() }
}

enum Entered {
    Scope,
    Loose,
}

impl Drop for Entered {
    fn drop(&mut self) {
        match self {
            Entered::Scope => drop(SCOPES.with(|s| s.borrow_mut().pop())),
            Entered::Loose => drop(LOOSE.with(|l| l.borrow_mut().pop())),
        }
    }
}

impl Reach {
    fn enter(&self) -> Entered {
        SCOPES.with(|s| {
            let mut s = s.borrow_mut();
            let next = match (&self.part, s.last()) {
                (Part::Dialog(root), _) => Scope { root: Some(root.clone()), panes: vec![] },
                (Part::Section, _) => Scope { root: None, panes: vec![] },
                (Part::Pane(p), None) => {
                    LOOSE.with(|l| l.borrow_mut().push(p.clone()));
                    return Entered::Loose;
                }
                (Part::Pane(p), Some(top)) => {
                    let mut next = top.clone();
                    next.panes.push(p.clone());
                    next
                }
            };
            s.push(next);
            Entered::Scope
        })
    }
}

impl Element for Reach {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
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
        let _scope = self.enter();
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let _scope = self.enter();
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// The focus of the dialog being laid out, None outside one.
pub fn root() -> Option<FocusHandle> {
    SCOPES.with(|s| s.borrow().last().and_then(|s| s.root.clone()))
}

pub fn active() -> bool {
    SCOPES.with(|s| !s.borrow().is_empty())
}

pub fn in_section() -> bool {
    SCOPES.with(|s| s.borrow().last().is_some_and(|s| s.root.is_none()))
}

/// `el` holding `focus`, which a press takes in a dialog. In a section the press only ends the field typed in, as
/// single key shortcuts would miss the shell.
pub fn tracked<E: InteractiveElement + ParentElement>(el: E, focus: &FocusHandle) -> E {
    let el = el.track_focus(focus).children(probe(focus));
    if !in_section() {
        return el;
    }
    el.on_mouse_down(MouseButton::Left, |_, window, cx| {
        window.blur(cx);
        window.prevent_default();
    })
}

/// The focus the control `id` keeps between frames.
pub fn handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    let key = ElementId::NamedChild(std::sync::Arc::new(id.clone()), "focus".into());
    window.use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone()
}

/// `:focus-visible`.
pub fn ringed(focus: &FocusHandle, window: &Window) -> bool {
    focus.is_focused(window) && window.last_input_was_keyboard()
}

/// Moves to the next Tab stop, or the previous one, wrapping inside `root` when there is one.
pub fn step(root: Option<&FocusHandle>, back: bool, window: &mut Window, cx: &mut App) {
    let mut first = None;
    loop {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        let Some(now) = window.focused(cx) else { return };
        let Some(root) = root else { break };
        if now != *root && root.contains(&now, window) {
            break;
        }
        if first.as_ref() == Some(&now) {
            return window.focus(root, cx);
        }
        first.get_or_insert(now);
    }
    arrived(window, cx);
}

/// The control that has the keys now was reached by Tab, so the panes round it scroll to it when it is next drawn.
pub fn arrived(window: &Window, cx: &App) {
    REVEAL.with(|r| *r.borrow_mut() = window.focused(cx).map(|f| f.downgrade()));
}

/// Whether `e` is a plain Tab, and then whether it goes back.
pub fn tab(e: &KeyDownEvent) -> Option<bool> {
    let m = e.keystroke.modifiers;
    (e.keystroke.key == "tab" && !(m.control || m.platform || m.alt)).then_some(m.shift)
}

/// Esc on a control of a [`section`] gives the keys back to the view, true when `e` is that.
pub fn leave(e: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    let out = e.keystroke.key == "escape" && !e.keystroke.modifiers.modified();
    if out {
        window.blur(cx);
    }
    out
}

/// How far a pane moves so that `item` shows whole with `margin` round it, its top first when it is too tall.
pub fn reveal_by(pane: (f32, f32), item: (f32, f32), margin: f32) -> f32 {
    let (top, bottom) = (pane.0 + margin - item.0, pane.1 - margin - item.1);
    if top > 0. {
        top
    } else {
        bottom.min(0.).max(top)
    }
}

/// A child of the control with `focus`, which scrolls the panes round it when Tab has just reached it.
pub fn probe(focus: &FocusHandle) -> Option<impl IntoElement> {
    let loose = || LOOSE.with(|l| Some(l.borrow().clone()).filter(|l| !l.is_empty()));
    let panes = SCOPES.with(|s| s.borrow().last().map(|s| s.panes.clone())).or_else(loose)?;
    let reached = REVEAL.with(|r| r.borrow().as_ref().and_then(|r| r.upgrade())).as_ref() == Some(focus);
    if !reached && cfg!(not(test)) {
        return None;
    }
    #[cfg(test)]
    let focus = focus.clone();
    let show = move |b: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        #[cfg(test)]
        if focus.is_focused(window) {
            DRAWN.with(|d| *d.borrow_mut() = Some(b));
        }
        if !reached {
            return;
        }
        REVEAL.with(|r| r.borrow_mut().take());
        for p in panes.iter().rev() {
            let v = p.bounds();
            let span = |b: Bounds<Pixels>| (f32::from(b.top()), f32::from(b.bottom()));
            let by = reveal_by(span(v), span(b), S_5);
            let at = p.offset();
            let y = (at.y + px(by)).clamp(-p.max_offset().y, px(0.));
            if y != at.y {
                p.set_offset(point(at.x, y));
                window.defer(cx, |window, _| window.refresh());
            }
        }
    };
    Some(canvas(show, |_, _, _, _| {}).absolute().inset_0())
}

/// [`probe`] for a field drawn by hand, as the panes are only known once its components render.
#[derive(IntoElement)]
pub struct Probe(pub FocusHandle);

impl RenderOnce for Probe {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().absolute().inset_0().children(probe(&self.0))
    }
}

/// useRovingFocus.ts rovingIndex across a row that wraps: where `key` moves from item `from`, None when the key is
/// not the row's or every item is disabled.
pub fn across(key: &str, from: usize, disabled: &[bool]) -> Option<usize> {
    let n = disabled.len();
    let first = disabled.iter().position(|d| !d)?;
    match key {
        "home" => Some(first),
        "end" => disabled.iter().rposition(|d| !d),
        "left" => (1..=n).map(|k| (from + n - k % n) % n).find(|&i| !disabled[i]),
        "right" => (1..=n).map(|k| (from + k) % n).find(|&i| !disabled[i]),
        _ => None,
    }
}

/// The one Tab stop of a row of choices: its focus sits on the chosen item, or in a `manual` row on the one the
/// arrows moved to.
pub struct Row {
    pub focus: FocusHandle,
    pub stop: usize,
    moved: Entity<Option<usize>>,
    manual: bool,
    in_section: bool,
}

impl Row {
    pub fn new(
        id: &ElementId,
        chosen: Option<usize>,
        disabled: &[bool],
        manual: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Row> {
        if !active() {
            return None;
        }
        let focus = handle(id, window, cx);
        let key = ElementId::NamedChild(std::sync::Arc::new(id.clone()), "moved".into());
        let moved = window.use_keyed_state(key, cx, |_, _| None);
        if !focus.is_focused(window) {
            moved.update(cx, |m, _| *m = None);
        }
        let stop = roving_stop(moved.read(cx).or(chosen), disabled)?;
        Some(Row { focus, stop, moved, manual, in_section: in_section() })
    }

    /// How item `i` of `row` takes part in Tab.
    pub fn part(row: Option<&Row>, i: usize) -> Stop {
        match row {
            Some(r) if r.stop == i => Stop::Row(r.focus.clone()),
            _ => Stop::Skip,
        }
    }

    /// The arrows, Home and End on the row's element `el`, calling `pick` with the item they reach.
    pub fn keys<E: InteractiveElement>(
        self,
        el: E,
        disabled: Vec<bool>,
        pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> E {
        let Row { focus, stop, moved, manual, in_section } = self;
        let at_press = moved.clone();
        el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if in_section {
                window.blur(cx);
            } else {
                window.focus(&focus, cx);
            }
            window.prevent_default();
            at_press.update(cx, |m, _| *m = None);
        })
        .on_key_down({
            move |e, window, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let Some(to) = across(&e.keystroke.key, stop, &disabled) else { return };
                cx.stop_propagation();
                if manual {
                    moved.update(cx, |m, cx| {
                        *m = Some(to);
                        cx.notify();
                    });
                } else if to != stop {
                    pick(to, window, cx);
                }
            }
        })
    }
}

/// How a kit control takes part in Tab inside a dialog or a section.
#[derive(Clone, Default)]
pub enum Stop {
    /// Its own stop.
    #[default]
    Own,
    /// It holds the one stop of its row.
    Row(FocusHandle),
    /// Another item of its row holds the stop.
    Skip,
}

/// Makes an element that is not a kit control a Tab stop inside a dialog or a section, with the focus outline.
#[derive(IntoElement)]
pub struct Reached<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> {
    id: ElementId,
    el: E,
    claim: bool,
    inset: bool,
    last: bool,
    stop: Stop,
}

pub fn reached<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static>(
    id: impl Into<ElementId>,
    el: E,
) -> Reached<E> {
    Reached { id: id.into(), el, claim: false, inset: false, last: false, stop: Stop::Own }
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> Reached<E> {
    /// Takes the keys at this draw.
    pub fn claim(mut self, claim: bool) -> Self {
        self.claim = claim;
        self
    }

    /// Its place in a [`Row`].
    pub fn part(mut self, stop: Stop) -> Self {
        self.stop = stop;
        self
    }

    /// Tab reaches it after everything else in the window.
    pub fn last(mut self) -> Self {
        self.last = true;
        self
    }

    /// Draws the ring inside the edge, for a control its row would clip.
    pub fn inset(mut self) -> Self {
        self.inset = true;
        self
    }
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> InteractiveElement for Reached<E> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.el.interactivity()
    }
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> StatefulInteractiveElement for Reached<E> {}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> RenderOnce for Reached<E> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Reached { id, el, claim, inset, last, stop } = self;
        if !active() {
            return el;
        }
        let focus = match stop {
            Stop::Own => handle(&id, window, cx),
            Stop::Row(focus) => focus,
            Stop::Skip => return el,
        };
        let focus = if last { focus.tab_index(1) } else { focus };
        if claim {
            window.focus(&focus, cx);
        }
        let el = tracked(el, &focus);
        if ringed(&focus, window) {
            let t = cx.theme();
            el.shadow(if inset { vec![focus_inset(t)] } else { focus_outline(t) })
        } else {
            el
        }
    }
}

/// Sets a slider to a fraction of its range.
pub type SetFrac = std::rc::Rc<dyn Fn(f32, &mut App)>;

/// The arrows, Home and End on a slider `el` at `frac` of its range, `step` of it a press.
pub fn slider(id: &'static str, el: Stateful<Div>, frac: f32, step: f32, set: SetFrac) -> Reached<Stateful<Div>> {
    reached(id, el.rounded(px(R_SM)).squircle()).on_key_down(move |e, _, cx| {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let to = match e.keystroke.key.as_str() {
            "left" | "down" => frac - step,
            "right" | "up" => frac + step,
            "home" => 0.,
            "end" => 1.,
            _ => return,
        };
        cx.stop_propagation();
        set(to.clamp(0., 1.), cx);
    })
}

/// Whether the focused control is the one drawn as `selector`.
#[cfg(test)]
pub fn focused_is(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    DRAWN.with(|d| d.borrow_mut().take());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (Some(at), Some(of)) = (DRAWN.with(|d| *d.borrow()), cx.debug_bounds(selector)) else { return false };
    // The probe fills the control up to its border.
    let near = |a: Pixels, b: Pixels| (a - b).abs() <= px(3.);
    near(at.left(), of.left())
        && near(at.top(), of.top())
        && near(at.right(), of.right())
        && near(at.bottom(), of.bottom())
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
