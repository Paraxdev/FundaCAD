//! What the node editor does with the picked nodes, from the keys and from the buttons in its head.

#[cfg(test)]
#[path = "node_selection_tests.rs"]
mod tests;

use gpui::*;

use super::node_names::{self, Named};
use super::shader_editor::{close_step, edit, graph_of, Editor};
use crate::i18n::t as t_;
use crate::theme::{Theme, S_1, S_2};
use crate::ui::look::Control as _;
use crate::ui::tokens::{Fc1Colors as _, BORDER};
use crate::ui::IconButton;
use crate::viewport::shader_clip::{self, Clip};
use crate::viewport::shader_frames::Frame;
use crate::viewport::shader_graph::{Edit, Graph};
use crate::viewport::Viewport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Duplicate,
    Group,
    Ungroup,
    Rename,
    Mute,
    Delete,
}

/// Picks `nodes` as a press on one card does: `add` takes them in or out, else they are picked alone unless they
/// already were among the picked.
pub fn pick_all(selected: &mut Vec<String>, nodes: &[String], add: bool) {
    let all = nodes.iter().all(|n| selected.contains(n));
    match (all, add) {
        (true, true) => selected.retain(|s| !nodes.contains(s)),
        (true, false) => {}
        (false, true) => {
            let new: Vec<String> = nodes.iter().filter(|n| !selected.contains(n)).cloned().collect();
            selected.extend(new);
        }
        (false, false) => *selected = nodes.to_vec(),
    }
}

/// The open frame under `p` that the dragged nodes would join, those already in one stay in it.
pub fn joins(g: &Graph, dragged: &[(String, (f32, f32))], p: (f32, f32)) -> Option<String> {
    let loose = dragged.iter().any(|(id, _)| g.frame_of(id).is_none() && g.node(id).is_some_and(|n| !n.protected()));
    // One that moves along is under the pointer all the way.
    let still = |f: &Frame| !dragged.iter().any(|(id, _)| f.nodes.contains(id));
    g.frame_at(p, still).filter(|_| loose).map(|f| f.id.clone())
}

/// The frame that is picked as a whole and nothing beside it.
fn frame<'a>(g: &'a Graph, selected: &[String]) -> Option<&'a Frame> {
    let same = |f: &&Frame| f.nodes.len() == selected.len() && f.nodes.iter().all(|n| selected.contains(n));
    g.frames.iter().find(same)
}

/// What F2 names: the one node picked, or the one group. A group of one node goes by its frame.
fn named(g: &Graph, selected: &[String]) -> Option<Named> {
    match (frame(g, selected), selected) {
        (Some(f), _) => Some(Named::Frame(f.id.clone())),
        (None, [one]) => Some(Named::Node(one.clone())),
        _ => None,
    }
}

fn write(vp: &Entity<Viewport>, material: &str, e: Edit, cx: &mut App) {
    let groups = match &e {
        Edit::Group(_) => true,
        Edit::Paste { clip, .. } => !clip.frames.is_empty(),
        _ => false,
    };
    let placed = &mut cx.global_mut::<Editor>().placed;
    // Note: a graph with groups is not laid out when it opens, so where its cards are shown now has to be kept.
    let e =
        if groups && !placed.is_empty() { Edit::Placed { at: std::mem::take(placed), edit: Box::new(e) } } else { e };
    close_step(vp, cx);
    edit(vp, material, e, None, cx);
    close_step(vp, cx);
}

/// Puts the clip in and picks what came of it, at `at` or beside what it was made of.
fn paste(vp: &Entity<Viewport>, material: &str, mut clip: Clip, at: Option<(f32, f32)>, cx: &mut App) {
    let Some((mut g, _)) = graph_of(vp, material, cx) else { return };
    // The middle counts the pictures over the cards, as they will show.
    let hide = cx.global::<Editor>().hide_previews;
    clip.nodes.iter_mut().for_each(|n| n.no_preview = hide);
    let (x, y) = clip.middle();
    let at = at.unwrap_or((x + shader_clip::STEP, y + shader_clip::STEP));
    let new = g.paste(&clip, at);
    write(vp, material, Edit::Paste { clip, at }, cx);
    cx.global_mut::<Editor>().selected = new;
}

pub fn act(what: Act, vp: &Entity<Viewport>, material: &str, window: &mut Window, cx: &mut App) {
    let Some((g, _)) = graph_of(vp, material, cx) else { return };
    let ids = cx.global::<Editor>().selected.clone();
    if ids.is_empty() {
        return;
    }
    match what {
        Act::Duplicate => {
            if let Some(clip) = Clip::of(&g, &ids) {
                paste(vp, material, clip, None, cx);
            }
        }
        // Grouping a whole group again would only take its name.
        Act::Group if frame(&g, &ids).is_some() => {}
        Act::Group if ids.iter().any(|id| g.node(id).is_some_and(|n| !n.protected())) => {
            write(vp, material, Edit::Group(ids), cx);
        }
        Act::Group => {}
        Act::Ungroup if ids.iter().any(|id| g.frame_of(id).is_some()) => write(vp, material, Edit::Ungroup(ids), cx),
        Act::Ungroup => {}
        Act::Rename => {
            if let Some(what) = named(&g, &ids) {
                node_names::start(vp, material, what, window, cx);
            }
        }
        Act::Mute => write(vp, material, Edit::Mute(ids), cx),
        Act::Delete => {
            write(vp, material, Edit::Delete(ids), cx);
            cx.global_mut::<Editor>().selected.clear();
        }
    }
    cx.refresh_windows();
}

/// The keys with Ctrl held, Cmd on a Mac. True when used.
pub fn shortcut(
    key: &str,
    shift: bool,
    vp: &Entity<Viewport>,
    material: &str,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    // The graph waits for an open colour picker.
    if crate::ui::colour_picker::any_open(cx) {
        return false;
    }
    let Some((g, _)) = graph_of(vp, material, cx) else { return false };
    let e = cx.global::<Editor>();
    let (ids, at) = (e.selected.clone(), e.to_graph(e.mouse));
    match (key, shift) {
        ("a", false) => {
            cx.global_mut::<Editor>().selected = g.nodes.iter().map(|n| n.id.clone()).collect();
        }
        ("c" | "x", false) => {
            let Some(clip) = Clip::of(&g, &ids) else { return false };
            cx.write_to_clipboard(ClipboardItem::new_string(clip.text()));
            if key == "x" {
                act(Act::Delete, vp, material, window, cx);
            }
        }
        ("v", false) => {
            let text = cx.read_from_clipboard().and_then(|c| c.text());
            let Some(clip) = text.and_then(|text| Clip::read(&text)) else { return false };
            paste(vp, material, clip, Some(at), cx);
        }
        ("d", false) => act(Act::Duplicate, vp, material, window, cx),
        ("g", false) => act(Act::Group, vp, material, window, cx),
        ("g", true) => act(Act::Ungroup, vp, material, window, cx),
        _ => return false,
    }
    cx.refresh_windows();
    true
}

/// The buttons for the picked nodes, None while none can be acted on.
pub fn bar(t: &Theme, vp: &Entity<Viewport>, material: &str, e: &Editor, g: &Graph) -> Option<Div> {
    let own = e.selected.iter().filter_map(|id| g.node(id)).any(|n| !n.protected());
    let name = named(g, &e.selected);
    if !own && name.is_none() {
        return None;
    }
    let button = |id: &'static str, icon: &'static str, tip: &str, what: Act| {
        let (vp, material) = (vp.clone(), material.to_string());
        IconButton::new(id, icon)
            .card()
            .title(t_(tip))
            .on_click(move |_, window, cx| act(what, &vp, &material, window, cx))
            .into_any_element()
    };
    let mut buttons = vec![];
    if own {
        buttons.push(button("sh-duplicate", "copy", "shader.act.duplicate", Act::Duplicate));
        buttons.push(match frame(g, &e.selected) {
            Some(_) => button("sh-ungroup", "ungroup", "shader.act.ungroup", Act::Ungroup),
            None => button("sh-group", "group", "shader.act.group", Act::Group),
        });
    }
    if name.is_some() {
        buttons.push(button("sh-rename-act", "pen", "shader.act.rename", Act::Rename));
    }
    if own {
        buttons.push(button("sh-mute", "mute", "shader.act.mute", Act::Mute));
        buttons.push(button("sh-delete", "trash", "shader.act.delete", Act::Delete));
    }
    let line = div().flex_none().w(px(BORDER)).h(px(S_2 * 2.)).mx(px(S_1)).bg(t.float_line());
    Some(div().flex_none().flex().items_center().gap(px(S_1)).children(buttons).child(line))
}
