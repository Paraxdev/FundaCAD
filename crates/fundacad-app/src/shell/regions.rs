//! F6, Shift+F6 and the Go to commands: keyboard focus moves between the parts of the window on screen, in the order
//! of FundaCAD 1's ui/regions.ts, with a ring on the part it lands on.

#[cfg(test)]
#[path = "regions_tests.rs"]
pub(crate) mod tests;

use std::collections::HashMap;

use gpui::*;

use super::Shell;
use crate::commands::{register, Group};
use crate::i18n::{t, Label};
use crate::overlay::{toast, Toast};
use crate::theme::{ActiveTheme as _, FLOAT_RADIUS, R_SM};
use crate::ui::tokens::focus_inset;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Panel {
    Tool,
    SketchMirror,
    Reference,
    Light,
    Prop,
    Inspect,
    Parameters,
    Stress,
}

/// In the order F6 walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Region {
    Menubar,
    Home,
    Tools,
    Items,
    Model,
    Panel(Panel),
    Palette,
    Render,
    History,
}

impl Region {
    #[rustfmt::skip]
    const ALL: [Region; 16] = [
        Region::Menubar, Region::Home, Region::Tools, Region::Items, Region::Model,
        Region::Panel(Panel::Tool), Region::Panel(Panel::SketchMirror), Region::Panel(Panel::Reference),
        Region::Panel(Panel::Light), Region::Panel(Panel::Prop), Region::Panel(Panel::Inspect),
        Region::Panel(Panel::Parameters), Region::Panel(Panel::Stress), Region::Palette, Region::Render, Region::History,
    ];

    /// The key context of the part, which tells where the focus is.
    fn context(self) -> &'static str {
        match self {
            Region::Menubar => crate::commands::MENU_BAR,
            Region::Home => "RegionHome",
            Region::Tools => "RegionTools",
            Region::Items => "RegionItems",
            Region::Model => "RegionModel",
            Region::Panel(Panel::Tool) => "RegionTool",
            Region::Panel(Panel::SketchMirror) => "RegionSketchMirror",
            Region::Panel(Panel::Reference) => "RegionReference",
            Region::Panel(Panel::Light) => "RegionLight",
            Region::Panel(Panel::Prop) => "RegionProp",
            Region::Panel(Panel::Inspect) => "RegionInspect",
            Region::Panel(Panel::Parameters) => "RegionParameters",
            Region::Panel(Panel::Stress) => "RegionStress",
            Region::Palette => "RegionPalette",
            Region::Render => "RegionRender",
            Region::History => "RegionHistory",
        }
    }

    fn absent(self) -> &'static str {
        match self {
            Region::Menubar => "regions.absent.menubar",
            Region::Tools => "regions.absent.tools",
            Region::Items => "regions.absent.items",
            Region::Model => "regions.absent.viewport",
            Region::Panel(_) => "regions.absent.panel",
            Region::History => "regions.absent.history",
            Region::Home | Region::Palette | Region::Render => "regions.absent.other",
        }
    }
}

#[derive(Default)]
struct Regions {
    /// The parts drawn in the latest frame.
    shown: Vec<Region>,
    handles: HashMap<Region, FocusHandle>,
    /// The part a key or command moved to, which wears the ring until a press.
    ringed: Option<Region>,
    /// Whether a key or command moved the focus last, not a press.
    by_key: bool,
    /// What had the focus before the menu bar took it.
    before_bar: Option<WeakFocusHandle>,
}

impl Global for Regions {}

/// Before the parts of a frame draw.
pub(super) fn begin_frame(cx: &mut App) {
    cx.default_global::<Regions>().shown.clear();
}

/// Marks its parent as `region`, `parent.key_context(regions::context(..)).child(regions::mark(..))`, and draws the ring.
pub fn mark(region: Region, window: &Window, cx: &mut App) -> Div {
    let handle = own_handle(region, cx);
    mark_by(region, &handle, window, cx)
}

/// [`mark`] with the handle to focus.
pub(super) fn mark_by(region: Region, handle: &FocusHandle, window: &Window, cx: &mut App) -> Div {
    // Note: a tracked element takes the focus on a press, so the handle sits on a box no pointer can be over.
    held(region, handle, window, cx).child(div().absolute().size_0().track_focus(handle))
}

/// [`mark`] for a part whose own element tracks `handle`.
pub fn held(region: Region, handle: &FocusHandle, window: &Window, cx: &mut App) -> Div {
    let r = cx.default_global::<Regions>();
    r.shown.push(region);
    r.handles.insert(region, handle.clone());
    let ringed = r.ringed == Some(region) && handle.is_focused(window);
    let ring = div().absolute().inset_0();
    if !ringed {
        return ring;
    }
    let radius = match region {
        Region::Model | Region::Home => 0.,
        Region::Menubar => R_SM,
        _ => FLOAT_RADIUS,
    };
    ring.rounded(px(radius)).squircle().shadow(vec![focus_inset(cx.theme())]).debug_selector(|| "ring".into())
}

fn own_handle(region: Region, cx: &mut App) -> FocusHandle {
    if let Some(h) = cx.default_global::<Regions>().handles.get(&region) {
        return h.clone();
    }
    cx.focus_handle()
}

pub fn context(region: Region) -> KeyContext {
    let mut c = KeyContext::default();
    c.add(region.context());
    c
}

/// `el`, a card that sizes itself, as `region`.
pub(super) fn around(region: Region, el: AnyElement, window: &Window, cx: &mut App) -> Div {
    div().flex_none().key_context(context(region)).child(el).child(mark(region, window, cx))
}

/// Whether the focus is on `region` itself, not on something inside it.
pub(super) fn on(region: Region, window: &Window, cx: &App) -> bool {
    cx.try_global::<Regions>().and_then(|r| r.handles.get(&region)).is_some_and(|h| h.is_focused(window))
}

/// Tab moves the focus on, from a part a press left it on too.
pub(super) fn tabbed(cx: &mut App) {
    cx.default_global::<Regions>().by_key = true;
}

/// Hears every press in the window.
pub(super) fn presses() -> impl IntoElement {
    // Note: `capture_any_mouse_down` on the root misses a press on a float, which occludes what lies under it.
    let listen = |_, _, window: &mut Window, _: &mut App| {
        window.on_mouse_event(|_: &MouseDownEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                pressed(cx);
            }
        });
    };
    canvas(|_, _, _| (), listen).absolute().size_0()
}

/// A press takes the ring off, as :focus-visible does.
fn pressed(cx: &mut App) {
    cx.default_global::<Regions>().by_key = false;
    if cx.try_global::<Regions>().is_some_and(|r| r.ringed.is_some()) {
        cx.default_global::<Regions>().ringed = None;
        cx.refresh_windows();
    }
}

/// The part that holds the focus, None for the window itself.
fn current(window: &Window) -> Option<Region> {
    let stack = window.context_stack();
    stack.iter().rev().find_map(|c| Region::ALL.into_iter().find(|r| c.contains(r.context())))
}

/// Whether the keyboard moved to a part with keys of its own, away from the model and the panels of a running tool.
pub(super) fn off_model(window: &Window, cx: &App) -> bool {
    let by_key = cx.try_global::<Regions>().is_some_and(|r| r.by_key);
    by_key && !matches!(current(window), None | Some(Region::Model | Region::Panel(_)))
}

/// The part after `from` among `shown`, round the ends. With the focus in none, the first or the last.
fn next(shown: &[Region], from: Option<Region>, back: bool) -> Option<Region> {
    let mut order = shown.to_vec();
    order.sort();
    let Some(from) = from else { return if back { order.last() } else { order.first() }.copied() };
    match back {
        false => order.iter().find(|r| **r > from).or(order.first()).copied(),
        true => order.iter().rev().find(|r| **r < from).or(order.last()).copied(),
    }
}

fn focus(region: Region, window: &mut Window, cx: &mut App) {
    let handle = own_handle(region, cx);
    let before = window.focused(cx).filter(|f| region == Region::Menubar && *f != handle);
    let r = cx.default_global::<Regions>();
    if let Some(f) = before {
        r.before_bar = Some(f.downgrade());
    }
    r.handles.insert(region, handle.clone());
    r.ringed = Some(region);
    r.by_key = true;
    // These hold the keys without the focus, so moving it would not end them.
    super::render_dock::shader_editor::close_menus(cx);
    super::render_dock::value_field::commit(cx);
    crate::ui::select::close_open(cx);
    window.focus(&handle, cx);
    window.refresh();
}

/// Gives the focus back to what had it before the menu bar.
pub fn leave_menubar(window: &mut Window, cx: &mut App) {
    if !on(Region::Menubar, window, cx) {
        return;
    }
    let r = cx.default_global::<Regions>();
    let back = r.before_bar.take().and_then(|f| f.upgrade());
    let part = r.shown.iter().copied().find(|p| back.is_some() && r.handles.get(p) == back.as_ref());
    match (part, back) {
        (Some(part), _) => return focus(part, window, cx),
        (None, Some(f)) => window.focus(&f, cx),
        (None, None) => window.blur(cx),
    }
    window.refresh();
}

/// Home lies over the stage and its panels, which still draw under it.
fn reachable(cx: &App) -> Vec<Region> {
    let shown = cx.try_global::<Regions>().map(|r| r.shown.clone()).unwrap_or_default();
    let home = shown.contains(&Region::Home);
    shown.into_iter().filter(|r| !home || matches!(r, Region::Menubar | Region::Home)).collect()
}

fn cycle(back: bool, window: &mut Window, cx: &mut App) {
    if let Some(to) = next(&reachable(cx), current(window), back) {
        focus(to, window, cx);
    }
}

/// Moves to `region`, to the next panel when it names one and several are open.
fn go(region: Region, window: &mut Window, cx: &mut App) {
    let shown = reachable(cx);
    let to = match region {
        Region::Panel(_) => {
            let panels: Vec<Region> = shown.into_iter().filter(|r| matches!(r, Region::Panel(_))).collect();
            next(&panels, current(window).filter(|r| matches!(r, Region::Panel(_))), false)
        }
        _ => shown.contains(&region).then_some(region),
    };
    match to {
        Some(to) => focus(to, window, cx),
        None => toast(cx, Toast::info(t(region.absent()))),
    }
}

pub(super) fn install(shell: WeakEntity<Shell>, cx: &mut App) {
    register(cx, "region-next", Label::Key("shortcuts.action.regionNext"), Group::Go, |w, cx| cycle(false, w, cx));
    register(cx, "region-prev", Label::Key("shortcuts.action.regionPrev"), Group::Go, |w, cx| cycle(true, w, cx));
    let plain = [
        ("go-menubar", "command.goMenubar", Region::Menubar),
        ("go-tools", "command.goTools", Region::Tools),
        ("go-model", "command.goModel", Region::Model),
        ("go-panels", "command.goPanels", Region::Panel(Panel::Tool)),
    ];
    for (id, label, region) in plain {
        register(cx, id, Label::Command(label), Group::Go, move |w, cx| match region {
            Region::Menubar if on(region, w, cx) => leave_menubar(w, cx),
            _ => go(region, w, cx),
        });
    }
    for (id, label, region) in
        [("go-items", "command.goItems", Region::Items), ("go-history", "command.goHistory", Region::History)]
    {
        let shell = shell.clone();
        register(cx, id, Label::Command(label), Group::Go, move |window, cx| {
            let _ = shell.update(cx, |s, cx| s.show_and_focus(region, window, cx));
        });
    }
}

impl Shell {
    /// A hidden Items or History card opens first. Home and an open sketch keep History off the screen.
    pub(super) fn show_and_focus(&mut self, region: Region, window: &mut Window, cx: &mut Context<Self>) {
        let covered =
            crate::home::is_shown(cx) || (region == Region::History && self.viewport.read(cx).sketch_rail().is_some());
        if covered {
            return toast(cx, Toast::info(t(region.absent())));
        }
        let (hidden, toggle): (bool, fn(&mut super::view_controls::State)) = match region {
            Region::History => (!self.view_ctl.history_shown(), |s| s.toggle_history()),
            _ => (!self.view_ctl.items_shown(), |s| s.toggle_items()),
        };
        if hidden {
            toggle(&mut self.view_ctl);
        }
        if region == Region::Items {
            // Delete and F2 act on the tree while it has the focus, so the Geometry tab has a handle of its own.
            let handle = if self.items_tab == 1 { &self.geo_focus } else { &self.items.focus };
            cx.default_global::<Regions>().handles.insert(region, handle.clone());
        }
        focus(region, window, cx);
        cx.notify();
    }
}
