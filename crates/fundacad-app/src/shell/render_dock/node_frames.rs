//! Groups in the node editor: the frame around an open one, the card of a folded one, and the names that stand where
//! a reroute hides its wires.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::shader_editor::{
    label_on, node_look, node_name, outline_look, output_label, socket_colour, title_look, zoomed, Drag, Editor,
    ROW_PAD, VECTOR_ROUND,
};
use crate::i18n::t as t_;
use crate::theme::{Rgb, Theme, R_SM, S_1};
use crate::ui::look::Look;
use crate::ui::tokens::{css_shadow, Fc1Colors, BORDER, FIELD_RING, FS_10, FS_11, R_MD, S_1_5};
use crate::ui::{rows, tooltip};
use crate::viewport::shader_frames::{Frame, FOLD, FRAME_PAD};
use crate::viewport::shader_graph::{layout, Graph, Socket};
use crate::viewport::shader_guide;

/// Each group's name: its own, or the app's word for one, numbered from the second of those on.
pub fn frame_names(g: &Graph) -> Vec<(String, String)> {
    let word = super::node_names::unnamed();
    let mut nameless = 0;
    let name = |f: &Frame| {
        if !f.name.is_empty() {
            return f.name.clone();
        }
        nameless += 1;
        match nameless {
            1 => word.clone(),
            n => format!("{word} {n}"),
        }
    };
    let names: Vec<String> = g.frames.iter().map(name).collect();
    g.frames.iter().map(|f| f.id.clone()).zip(names).collect()
}

fn picked(e: &Editor, f: &Frame) -> bool {
    f.nodes.iter().all(|n| e.selected.contains(n))
}

fn at(e: &Editor, (x, y, w, h): (f32, f32, f32, f32), d: Stateful<Div>) -> Stateful<Div> {
    let (sx, sy) = e.to_area((x, y));
    d.absolute().left(px(sx)).top(px(sy)).w(px(w * e.zoom)).h(px(h * e.zoom))
}

fn id(what: &str, f: &Frame) -> SharedString {
    SharedString::from(format!("sh-frame-{what}-{}", f.id))
}

/// The open groups' areas, under the grid and the wires.
pub fn areas(t: &Theme, e: &Editor, g: &Graph) -> Vec<AnyElement> {
    let radius = R_MD + FRAME_PAD;
    let area = |f: &Frame| {
        let over = e.over.as_ref() == Some(&f.id);
        let edge = if over || picked(e, f) { t.accent } else { t.float_line() };
        at(e, g.frame_rect(f), div().id(id("area", f)))
            .debug_selector(|| format!("sh-frame-{}", f.id))
            .rounded(px(radius * e.zoom))
            .squircle()
            .border(px(BORDER))
            .border_color(edge)
            .bg(if over { t.accent_tint } else { t.toggle_hover() })
            .into_any_element()
    };
    g.frames.iter().filter(|f| !f.folded).map(area).collect()
}

fn header(t: &Theme, z: f32, f: &Frame, name: String) -> Div {
    let title = title_look(t);
    let tip = t_(if f.folded { "shader.group.unfold" } else { "shader.group.fold" });
    let caret = crate::ui::icon(if f.folded { "caretRight" } else { "caretDown" }, (FS_10 * z).max(4.), t.text_dim);
    let fold = SharedString::from(format!("sh-fold-{}", f.id));
    let fold = crate::motion::hover_wash(fold.clone(), div().id(fold), crate::motion::Wash::bg(t.float_line()))
        .flex_none()
        .size(px((FOLD - 2. * S_1) * z))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(R_SM * z))
        .squircle()
        .tooltip(tooltip::text(tip))
        .child(caret);
    div()
        .h(px(layout::HEADER * z))
        .pl(px(S_1 * z))
        .pr(px(ROW_PAD * z))
        .flex()
        .items_center()
        .gap(px(S_1 * z))
        .child(fold)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px((title.text * z).max(5.)))
                .font_weight(title.weight)
                .text_color(t.text)
                .child(name),
        )
}

/// The open groups' headers, over the wires and under the cards.
pub fn headers(t: &Theme, e: &Editor, g: &Graph) -> Vec<AnyElement> {
    let names = frame_names(g);
    let head = |(f, (_, name)): (&Frame, &(String, String))| {
        let (x, y, w, _) = g.frame_rect(f);
        at(e, (x, y, w, layout::HEADER), div().id(id("head", f))).child(header(t, e.zoom, f, name.clone()))
    };
    let open = g.frames.iter().zip(&names).filter(|(f, _)| !f.folded);
    open.map(|f| head(f).into_any_element()).collect()
}

/// A folded group's socket, lit while the wire in the hand may end there as a node's is.
fn dot(t: &Theme, z: f32, s: Socket, lit: Option<bool>) -> Div {
    let r = layout::SOCKET_R * z * if lit == Some(true) { 1.3 } else { 1. };
    let edge = if lit == Some(true) { t.accent } else { node_look(t).edge };
    let bg: Rgb = socket_colour(t, s);
    let d = div().size(px(r + r)).border(px(BORDER)).border_color(edge);
    let d = if s == Socket::Vector { d.rounded(px(r * VECTOR_ROUND)).squircle() } else { d.rounded_full() };
    match lit {
        Some(true) => d.bg(bg).shadow(vec![css_shadow(0., 0., 0., FIELD_RING, t.accent_mix(0.35))]),
        Some(false) => d.bg(bg.mix(0.25, node_look(t).bg)),
        None => d.bg(bg),
    }
}

/// The folded groups as cards, each row a wire that goes in or out.
pub fn cards(t: &Theme, e: &Editor, g: &Graph) -> Vec<AnyElement> {
    let frames = frame_names(g);
    let names = shader_guide::names(g, node_name);
    let of = |id: &str| names.iter().find(|n| n.0 == id).map(|n| n.1.clone()).unwrap_or_default();
    let z = e.zoom;
    let look = node_look(t);
    let wire = match &e.drag {
        Drag::Link { from, to, .. } => Some((from.as_deref(), to.as_ref().map(|(a, b)| (a.as_str(), b.as_str())))),
        _ => None,
    };
    let card = |(f, (_, name)): (&Frame, &(String, String))| {
        let card = g.card(f);
        // Inside the card's edge, as a node's rows are.
        let slot = |k: usize| {
            let y = layout::HEADER + k as f32 * layout::ROW;
            div().absolute().top(px(y * z - look.edge_w)).h(px(layout::ROW * z)).flex().items_center()
        };
        let line = |k: usize, left: bool, node: &str, part: String| {
            let same = f.nodes.iter().any(|n| n == node);
            let text = if same { format!("{} · {part}", of(node)) } else { part };
            let text = div().min_w_0().truncate().text_color(rows::label_look(t).fg).child(text);
            slot(k).left_0().right_0().px(px(ROW_PAD * z)).when(!left, |d| d.justify_end()).child(text)
        };
        let lit = |node: &str, input: Option<&str>| {
            let (from, to) = wire?;
            let own = match input {
                Some(key) => to == Some((node, key)),
                None => from == Some(node),
            };
            (!own).then(|| shader_guide::fits(g, from, to, node, input))
        };
        let mut body: Vec<Div> = vec![];
        let r = |on: Option<bool>| layout::SOCKET_R * z * if on == Some(true) { 1.3 } else { 1. } + look.edge_w;
        for (k, from) in card.outs.iter().enumerate() {
            let Some((n, key, socket)) = g.feed(from) else { continue };
            let on = lit(from, None);
            body.push(line(k, false, &n.id, output_label(n, key, socket)));
            body.push(slot(k).right(-px(r(on))).child(dot(t, z, socket, on)));
        }
        for (k, (node, key)) in card.ins.iter().enumerate() {
            let k = k + card.outs.len();
            let Some((n, i)) = g.node(node).and_then(|n| Some((n, n.input(key)?))) else { continue };
            let on = lit(node, Some(key));
            body.push(line(k, true, node, label_on(n, key)));
            body.push(slot(k).left(-px(r(on))).child(dot(t, z, i.socket, on)));
        }
        let head = header(t, z, f, name.clone()).border_b(px(BORDER)).border_color(t.float_line());
        // A second edge behind the card tells a stack of nodes from one.
        let stack = at(e, card.rect(), div().id(id("stack", f)))
            .map(|d| zoomed(&Look { shadow: vec![], ..look.clone() }, z, d))
            .mt(px(S_1 * z))
            .ml(px(S_1 * z));
        let front = zoomed(&look, z, at(e, card.rect(), div().id(id("card", f))))
            .debug_selector(|| format!("sh-frame-{}", f.id))
            .child(head)
            .children(outline_look(t, picked(e, f)).map(|l| zoomed(&l, z, div()).absolute().inset_0()))
            .children(body);
        [stack.into_any_element(), front.into_any_element()]
    };
    g.frames.iter().zip(&frames).filter(|(f, _)| f.folded).flat_map(card).collect()
}

/// The names that stand at the inputs a reroute feeds by name.
pub fn tags(t: &Theme, e: &Editor, g: &Graph) -> Vec<AnyElement> {
    if !g.nodes.iter().any(|n| n.by_name()) {
        return vec![];
    }
    let names = shader_guide::names(g, node_name);
    let z = e.zoom;
    let tag = |(from, to, input): (String, String, String)| {
        let n = g.source_node(&from).filter(|n| n.by_name())?;
        let (x, y) = e.to_area(layout::wire_end(g, &to, &input)?);
        let name = names.iter().find(|a| a.0 == n.id).map(|a| a.1.clone())?;
        let colour = socket_colour(t, g.gives(&from)?);
        let look = node_look(t);
        let tag = div()
            .debug_selector(|| format!("sh-tag-{to}-{input}"))
            .flex_none()
            .max_w(px(layout::REROUTE_W * z))
            .h(px((layout::ROW - 4.) * z))
            .px(px(S_1_5 * z))
            .flex()
            .items_center()
            .gap(px(S_1 * z))
            .rounded(px(R_SM * z))
            .squircle()
            .border(px(BORDER))
            .border_color(look.edge)
            .bg(look.bg)
            .text_size(px((FS_11 * z).max(5.)))
            .text_color(if n.muted { t.text_mute } else { t.text })
            .child(div().flex_none().size(px(S_1_5 * z)).rounded_full().bg(colour))
            .child(div().min_w_0().truncate().child(name));
        // Its right end stands before the socket, whatever its width.
        let room = layout::NODE_W * z;
        let gap = (layout::SOCKET_R + S_1) * z;
        let line = div().absolute().left(px(x - gap - room)).top(px(y - layout::ROW / 2. * z)).w(px(room));
        Some(line.h(px(layout::ROW * z)).flex().items_center().justify_end().child(tag).into_any_element())
    };
    g.links().into_iter().filter_map(tag).collect()
}
