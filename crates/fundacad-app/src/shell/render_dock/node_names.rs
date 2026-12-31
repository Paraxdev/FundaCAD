//! The field that renames a node or a group in the node editor, over its header.

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::node_frames::frame_names;
use super::shader_editor::{self, Editor};
use crate::i18n::t as t_;
use crate::theme::{Theme, S_1, S_2};
use crate::ui::popover::Popover;
use crate::ui::tokens::Z_MODAL;
use crate::viewport::shader_frames::clean;
use crate::viewport::shader_graph::{layout, Edit, Graph};
use crate::viewport::{shader_guide, Viewport};

const W: f32 = 200.;

#[derive(Clone, Debug, PartialEq)]
pub enum Named {
    Node(String),
    Frame(String),
}

struct Renaming {
    material: String,
    what: Named,
    before: String,
    input: Entity<InputState>,
    back: Option<FocusHandle>,
    _events: Subscription,
}

#[derive(Default)]
struct Rename(Option<Renaming>);

impl Global for Rename {}

fn now(cx: &App) -> Option<&Renaming> {
    cx.try_global::<Rename>()?.0.as_ref()
}

#[cfg(test)]
pub fn input(cx: &App) -> Option<Entity<InputState>> {
    now(cx).map(|r| r.input.clone())
}

fn name_of(g: &Graph, what: &Named) -> Option<String> {
    match what {
        Named::Node(id) => g.node(id).map(|_| shader_guide::name_of(g, id, shader_editor::node_name)),
        Named::Frame(id) => frame_names(g).into_iter().find(|f| f.0 == *id).map(|f| f.1),
    }
}

/// Opens the field with the name it has now.
pub fn start(vp: &Entity<Viewport>, material: &str, what: Named, window: &mut Window, cx: &mut App) {
    let Some(before) = shader_editor::graph_of(vp, material, cx).and_then(|(g, _)| name_of(&g, &what)) else { return };
    let back = window.focused(cx);
    let input = cx.new(|cx| InputState::new(window, cx).default_value(before.clone()));
    let viewport = vp.clone();
    let events = window.subscribe(&input, cx, move |_, e: &InputEvent, window, cx| {
        if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            commit(&viewport, window, cx);
        }
    });
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
    let material = material.to_string();
    cx.set_global(Rename(Some(Renaming { material, what, before, input, back, _events: events })));
    cx.refresh_windows();
}

/// Takes the field away without its text.
pub fn forget(cx: &mut App) {
    if now(cx).is_some() {
        cx.global_mut::<Rename>().0 = None;
        cx.refresh_windows();
    }
}

fn leave(r: &Renaming, window: &mut Window, cx: &mut App) {
    // A blur arrives after what was pressed has the keys, which it keeps.
    if let Some(back) = r.back.as_ref().filter(|_| r.input.focus_handle(cx).is_focused(window)) {
        window.focus(back, cx);
    }
    cx.refresh_windows();
}

/// An empty name gives a node its type's name back.
fn commit(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let Some(r) = cx.default_global::<Rename>().0.take() else { return };
    let name = clean(&r.input.read(cx).value());
    leave(&r, window, cx);
    if name == r.before {
        return;
    }
    let e = match r.what {
        Named::Node(id) => Edit::Rename { id, name },
        Named::Frame(frame) => Edit::RenameFrame { frame, name },
    };
    shader_editor::close_step(vp, cx);
    shader_editor::edit(vp, &r.material, e, None, cx);
    shader_editor::close_step(vp, cx);
}

fn cancel(window: &mut Window, cx: &mut App) {
    if let Some(r) = cx.global_mut::<Rename>().0.take() {
        leave(&r, window, cx);
    }
}

/// Closes the field once what it names is gone or another material is shown.
pub fn prune(material: &str, g: &Graph, cx: &mut App) {
    if now(cx).is_some_and(|r| r.material != material || name_of(g, &r.what).is_none()) {
        forget(cx);
    }
}

pub fn view(t: &Theme, vp: &Entity<Viewport>, e: &Editor, g: &Graph, cx: &App) -> Option<AnyElement> {
    let r = now(cx)?;
    let (x, y) = match &r.what {
        Named::Node(id) => match g.folded_in(id) {
            Some(f) => (g.frame_rect(f).0, g.frame_rect(f).1),
            None => g.node(id).map(|n| (n.pos.0, n.pos.1 + layout::top(n)))?,
        },
        Named::Frame(id) => g.frame(id).map(|f| (g.frame_rect(f).0, g.frame_rect(f).1))?,
    };
    let at = e.to_area((x, y));
    let at = e.area.origin + point(px(at.0 - S_1), px(at.1 - S_1));
    let vp = vp.clone();
    let field =
        div()
            .debug_selector(|| "sh-rename".into())
            .capture_key_down(|ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    cancel(window, cx);
                }
            })
            .on_mouse_down_out(move |_, window, cx| commit(&vp, window, cx))
            .child(Popover::new("sh-rename-pop").solid().child(
                div().w(px(W)).child(crate::ui::field::boxed(t, &r.input).text_size(px(crate::theme::FS_SMALL))),
            ));
    let float = anchored().position(at).snap_to_window_with_margin(px(S_2)).child(field);
    Some(deferred(float).with_priority(Z_MODAL + 1).into_any_element())
}

/// What a group goes by until it is given a name.
pub fn unnamed() -> String {
    t_("shader.group")
}
