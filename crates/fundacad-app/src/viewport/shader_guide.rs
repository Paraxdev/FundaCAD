//! What guides the hand in the node editor: the wire a dragged node goes into, the sockets a dragged wire fits, and
//! the names nodes are shown by.

#[cfg(test)]
#[path = "shader_guide_tests.rs"]
mod tests;

use super::shader_graph::{conversion, layout, Convert, Graph, Socket, LAYER, MIX_MATERIALS};

/// Whether a wire may take the input `key` without being dropped on it. A value would bend a whole pattern to one
/// place, so only a vector goes into its Position.
pub fn goes_unasked(from: Socket, key: &str) -> bool {
    key != "position" || from == Socket::Vector
}

/// The input a value of `from` goes into when its wire is dropped on the node: one that takes it as it is before one
/// that converts it, and a blend's first value or a color tool's color before its amounts.
pub fn best_input(g: &Graph, node: &str, from: Socket) -> Option<&'static str> {
    let n = g.node(node)?;
    if n.is_reroute() {
        return Some("in");
    }
    let first = match n.kind.as_str() {
        "mix" | "blend" | MIX_MATERIALS => "a",
        LAYER => "base",
        "invert" | "huesat" | "brightness" | "gamma" => "color",
        _ => "",
    };
    let rank = |key: &str, socket: Socket| match conversion(from, socket)? {
        _ if !goes_unasked(from, key) => None,
        how => Some((key != first, how != Convert::Same)),
    };
    n.inputs().iter().filter_map(|i| Some((rank(i.key, i.socket)?, i.key))).min_by_key(|(r, _)| *r).map(|(_, k)| k)
}

/// Puts `node` into the wire that feeds `to`'s `input`. A node that already has a wire is left alone, taking it over
/// could change what else the material draws.
pub fn splice(g: &mut Graph, node: &str, to: &str, input: &str) -> Result<(), String> {
    let from = g.node(to).and_then(|n| n.links.get(input)).cloned().ok_or("no such wire")?;
    if g.source_node(&from).is_some_and(|n| n.id == node) || to == node {
        return Err("the node is an end of the wire".into());
    }
    if g.links().iter().any(|(a, b, _)| b == node || g.source_node(a).is_some_and(|n| n.id == node)) {
        return Err("the node is wired already".into());
    }
    let gives = g.gives(&from).ok_or("the wire carries nothing")?;
    let into = best_input(g, node, gives).ok_or("no input takes the wire")?;
    let mut next = g.clone();
    next.link(&from, node, into).map_err(|e| format!("{e:?}"))?;
    next.link(node, to, input).map_err(|e| format!("{e:?}"))?;
    *g = next;
    Ok(())
}

/// The (to, input) wire a dropped `node` goes into: of those running under its card and accepting it, the one nearest
/// the card's middle.
pub fn wire_under(g: &Graph, node: &str) -> Option<(String, String)> {
    let (x, y, w, h) = match g.folded_in(node) {
        Some(f) => g.frame_rect(f),
        None => layout::rect(g.node(node)?),
    };
    let mid = (x + w / 2.0, y + h / 2.0);
    let mut best: Option<(f32, (String, String))> = None;
    for (from, to, input) in g.links() {
        let Some((a, b)) = layout::wire(g, &from, &to, &input) else { continue };
        let near = layout::curve(a, b, 48)
            .into_iter()
            .filter(|p| p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h)
            .map(|p| (p.0 - mid.0).hypot(p.1 - mid.1))
            .min_by(f32::total_cmp);
        let Some(d) = near.filter(|d| best.as_ref().is_none_or(|b| *d < b.0)) else { continue };
        if splice(&mut g.clone(), node, &to, &input).is_ok() {
            best = Some((d, (to, input)));
        }
    }
    best.map(|b| b.1)
}

/// Whether the wire dragged off the output `from` names, or off the `to` input, may end at `node`'s socket, `node`
/// naming one of its outputs when `input` is None. An output's wire on another output takes over what that feeds.
pub fn fits(g: &Graph, from: Option<&str>, to: Option<(&str, &str)>, node: &str, input: Option<&str>) -> bool {
    match (from, to, input) {
        (Some(from), _, Some(input)) => g.can_link(from, node, input).is_ok(),
        (None, Some((to, key)), None) => g.can_link(node, to, key).is_ok(),
        (Some(from), None, None) => super::shader_source::takes_over(g, from, node),
        _ => false,
    }
}

/// Each node's name in the graph's stored order: the one it was given, or its type's, numbered from the second of a
/// type on.
pub fn names(g: &Graph, of_kind: impl Fn(&str) -> String) -> Vec<(String, String)> {
    let nth = |k: usize| g.nodes[..k].iter().filter(|n| n.kind == g.nodes[k].kind).count() + 1;
    let own = |k: usize| match nth(k) {
        1 => of_kind(&g.nodes[k].kind),
        n => format!("{} {n}", of_kind(&g.nodes[k].kind)),
    };
    let name = |k: usize| g.nodes[k].label().unwrap_or_else(|| own(k));
    (0..g.nodes.len()).map(|k| (g.nodes[k].id.clone(), name(k))).collect()
}

pub fn name_of(g: &Graph, id: &str, of_kind: impl Fn(&str) -> String) -> String {
    names(g, of_kind).into_iter().find(|n| n.0 == id).map(|n| n.1).unwrap_or_default()
}
