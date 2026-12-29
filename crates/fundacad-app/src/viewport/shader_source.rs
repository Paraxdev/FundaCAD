//! What can feed an input of a node, and swapping, taking out and wiring in such a source.

#[cfg(test)]
#[path = "shader_source_tests.rs"]
mod tests;

use serde_json::{json, Value};

use super::shader_graph::{layout, Graph, Input, Node, Param, Socket, REROUTE};
use super::shader_guide::{best_input, goes_unasked};

/// The nodes of the graph that could feed `to`'s `input`, the one that does left out, and the reroutes that have no
/// name to tell them by.
pub fn reusable(g: &Graph, to: &str, input: &str) -> Vec<String> {
    let now = [source(g, to, input).map(|n| &n.id), direct(g, to, input).map(|n| &n.id)];
    let nameless = |n: &Node| n.is_reroute() && n.label().is_none();
    let fits = |n: &&Node| !now.contains(&Some(&n.id)) && !nameless(n) && output_for(g, &n.id, to, input).is_some();
    g.nodes.iter().filter(fits).map(|n| n.id.clone()).collect()
}

/// The node plugged into `to`'s `input`, that behind any reroutes on the way.
pub fn source<'a>(g: &'a Graph, to: &str, input: &str) -> Option<&'a Node> {
    g.source_node(g.through(g.node(to)?.links.get(input)?)?)
}

/// The node at the other end of the wire into `to`'s `input`.
fn direct<'a>(g: &'a Graph, to: &str, input: &str) -> Option<&'a Node> {
    g.source_node(g.node(to)?.links.get(input)?)
}

/// The output of node `id` that suits `to`'s `input` best, as a link names it: one of the input's own kind first.
pub fn output_for(g: &Graph, id: &str, to: &str, input: &str) -> Option<String> {
    let want = g.node(to)?.input(input)?.socket;
    let n = g.node(id)?;
    let mut outputs = n.outputs();
    outputs.sort_by_key(|o| o.1 != want);
    outputs.iter().map(|o| n.reference(o.0)).find(|from| g.can_link(from, to, input).is_ok())
}

/// The source of `to`'s `input` with every node that feeds nothing but it, none for a source that cannot be deleted.
pub fn chain(g: &Graph, to: &str, input: &str) -> Vec<String> {
    let Some(src) = direct(g, to, input) else { return vec![] };
    if src.protected() {
        return vec![];
    }
    let links = wires(g);
    let mut gone = vec![src.id.clone()];
    loop {
        let more = g.nodes.iter().map(|n| &n.id).find(|id| {
            let mut feeds = links.iter().filter(|(from, ..)| from == *id).peekable();
            !gone.contains(id) && feeds.peek().is_some() && feeds.all(|(_, to, _)| gone.contains(to))
        });
        match more {
            Some(id) => gone.push(id.clone()),
            None => return gone,
        }
    }
}

/// How many inputs beside `to`'s `input` the node plugged there feeds.
pub fn other_uses(g: &Graph, to: &str, input: &str) -> usize {
    let src = direct(g, to, input).map(|n| &n.id);
    wires(g).iter().filter(|(from, t, i)| Some(from) == src && !(t == to && i == input)).count()
}

/// Whether the node plugged into `to`'s `input` bumps or moves the surface somewhere. Such an input has no plain value.
pub fn bumps(g: &Graph, to: &str, input: &str) -> bool {
    let src = direct(g, to, input).map(|n| &n.id);
    let shapes = |to: &str, input: &str| {
        let i = g.node(to).and_then(|n| n.input(input));
        i.is_some_and(|i| matches!(i.socket, Socket::Normal | Socket::Height))
    };
    wires(g).iter().any(|(from, to, input)| Some(from) == src && shapes(to, input))
}

/// Every link with the id of the node it comes from, whichever output it names.
fn wires(g: &Graph) -> Vec<(String, String, String)> {
    let id = |from: String| g.source_node(&from).map_or(from.clone(), |n| n.id.clone());
    g.links().into_iter().map(|(from, to, input)| (id(from), to, input)).collect()
}

/// Plugs a new `kind` node into `to`'s `input`. What fed it goes when it fed nothing else, and hands on the settings
/// and the wires the new node can take. A material goes into a mix plugged in its place. Reroutes that lead only here
/// stay, the node going in at their start.
pub fn plug(g: &mut Graph, kind: &str, to: &str, input: &str) -> Result<(), String> {
    let mut next = g.clone();
    let (mut to, mut input) = (to.to_string(), input.to_string());
    for _ in 0..next.nodes.len() {
        match direct(&next, &to, &input) {
            Some(r) if r.is_reroute() && !r.muted && other_uses(&next, &to, &input) == 0 => {
                (to, input) = (r.id.clone(), "in".into());
            }
            _ => break,
        }
    }
    let (to, input) = (to.as_str(), input.as_str());
    let n = next.node(to).ok_or("no such node")?.clone();
    let old = direct(&next, to, input).cloned();
    let settings = source(&next, to, input).cloned();
    let id = next.add(kind, (n.pos.0, n.pos.1)).ok_or("no such node")?;
    let into = old
        .as_ref()
        .filter(|o| o.output() == Some(Socket::Shader))
        .and_then(|_| best_input(&next, &id, Socket::Shader));
    let freed = old.as_ref().is_some_and(|o| into.is_none() && !o.protected() && other_uses(&next, to, input) == 0);
    next.link(&id, to, input).map_err(|e| format!("{e:?}"))?;
    let beside = old.as_ref().filter(|_| freed).map_or(to, |o| o.id.as_str());
    if let Some(frame) = next.frame_of(beside).map(|f| f.id.clone()) {
        next.join(std::slice::from_ref(&id), &frame);
    }
    if let (Some(old), Some(into)) = (&old, into) {
        next.link(&old.id, &id, into).map_err(|e| format!("{e:?}"))?;
    } else if let Some(old) = &old {
        if let Some(settings) = &settings {
            hand_on(&mut next, settings, &id);
        }
        if freed {
            next.delete(std::slice::from_ref(&old.id));
        }
    }
    let new = next.node(&id).expect("just added");
    let (w, h, top) = (layout::width(new), layout::full_height(new), layout::top(new));
    let cards: Vec<_> = next.nodes.iter().filter(|n| n.id != id).map(layout::full_rect).collect();
    let (x, want) = match old.filter(|_| freed) {
        Some(old) => (old.pos.0 + layout::width(&old) - w, old.pos.1 + layout::top(&old) - top),
        None => {
            let level = layout::input_socket(&n, input).map_or(n.pos.1, |p| p.1 - layout::HEADER - layout::ROW / 2.0);
            (n.pos.0 - layout::COL_GAP - w, level - top)
        }
    };
    next.node_mut(&id).expect("just added").pos = (x, layout::free_y(&cards, (x, w, h), want));
    *g = next;
    Ok(())
}

/// Gives `id` the settings and wires of `old` it has a place for.
fn hand_on(g: &mut Graph, old: &Node, id: &str) {
    let Some(new) = g.node_mut(id) else { return };
    for (key, param) in new.spec().map(|s| s.params).unwrap_or_default() {
        let was = old.spec().and_then(|s| s.params.iter().find(|p| p.0 == *key)).map(|p| p.1);
        let Some(v) = old.params.get(*key) else { continue };
        let kept = match (*param, was) {
            (Param::Float { lo, hi, .. }, Some(Param::Float { .. })) => within(v, lo, hi),
            (Param::Choice(options), Some(Param::Choice(_))) => {
                v.as_str().filter(|o| options.contains(o)).map(|o| json!(o))
            }
            (Param::Whole { lo, hi, .. }, Some(Param::Whole { .. })) => within(v, lo, hi),
            (Param::Colour(_), Some(Param::Colour(_)))
            | (Param::Stops, Some(Param::Stops))
            | (Param::Curve, Some(Param::Curve))
            | (Param::Code, Some(Param::Code)) => Some(v.clone()),
            _ => None,
        };
        new.params.extend(kept.map(|v| (key.to_string(), v)));
    }
    for i in new.inputs().iter().filter(|i| i.socket == Socket::Float && old.input(i.key).is_some()) {
        let kept = old.params.get(i.key).and_then(|v| within(v, i.lo, i.hi));
        new.params.extend(kept.map(|v| (i.key.to_string(), v)));
    }
    let mut left = vec![];
    for (key, from) in &old.links {
        if g.link(from, id, key).is_err() {
            left.push(from);
        }
    }
    for from in left {
        let Some(n) = g.node(id) else { return };
        let Some(gives) = g.gives(from) else { continue };
        let fits = |i: &Input| {
            !n.links.contains_key(i.key) && goes_unasked(gives, i.key) && g.can_link(from, id, i.key).is_ok()
        };
        let free = n.inputs().into_iter().find(fits);
        if let Some(i) = free {
            let _ = g.link(from, id, i.key);
        }
    }
}

fn within(v: &Value, lo: f32, hi: f32) -> Option<Value> {
    let v = v.as_f64()? as f32;
    Some(super::shader_graph::rounded(v.clamp(lo, hi)))
}

/// The loose end of a wire let go over nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// Pulled off this output, as a link names it.
    From(String),
    /// Pulled off this node's input.
    Into(String, String),
}

/// The kinds with a socket the wire of `end` can go into.
pub fn takes(g: &Graph, end: &End) -> Vec<&'static str> {
    let kinds = super::shader_graph::addable();
    match end {
        End::From(from) => {
            let Some(gives) = g.gives(from) else { return vec![] };
            let takes = |kind: &&str| {
                let mut g = Graph::implicit();
                g.add(kind, (0.0, 0.0)).is_some_and(|id| best_input(&g, &id, gives).is_some())
            };
            kinds.filter(takes).collect()
        }
        End::Into(to, input) => match g.node(to).and_then(|n| n.input(input)) {
            Some(i) if i.socket == Socket::Switch => vec![],
            Some(i) => super::shader_graph::pluggable(i.socket).into_iter().chain([REROUTE]).collect(),
            None => vec![],
        },
    }
}

/// Adds a `kind` node on the loose end of a wire, its socket at `at`.
pub fn add_on(g: &mut Graph, kind: &str, end: &End, at: (f32, f32)) -> Result<(), String> {
    let mut next = g.clone();
    let id = next.add(kind, (0.0, 0.0)).ok_or("no such node")?;
    let socket = match end {
        End::From(from) => {
            let gives = next.gives(from).ok_or("the wire carries nothing")?;
            let input = best_input(&next, &id, gives).ok_or("no input takes the wire")?;
            next.link(from, &id, input).map_err(|e| format!("{e:?}"))?;
            next.node(&id).and_then(|n| layout::input_socket(n, input))
        }
        End::Into(to, input) => {
            next.link(&id, to, input).map_err(|e| format!("{e:?}"))?;
            layout::wire_start(&next, &id)
        }
    };
    let (x, y) = socket.ok_or("no socket")?;
    next.node_mut(&id).expect("just added").pos = (at.0 - x, at.1 - y);
    *g = next;
    Ok(())
}

/// The inputs the output `of` feeds that `from` can feed in its place.
fn over(g: &Graph, from: &str, of: &str) -> Vec<(String, String)> {
    let fed = g.links().into_iter().filter(|(f, ..)| f == of && from != of);
    fed.map(|(_, to, input)| (to, input)).filter(|(to, input)| g.can_link(from, to, input).is_ok()).collect()
}

/// Whether a wire off `from` let go on the output `of` changes anything.
pub fn takes_over(g: &Graph, from: &str, of: &str) -> bool {
    !over(g, from, of).is_empty()
}

/// Feeds what the output `of` fed from `from`, but for what `from` is itself made of.
pub fn take_over(g: &mut Graph, from: &str, of: &str) -> Result<(), String> {
    let to = over(g, from, of);
    if to.is_empty() {
        return Err("nothing to take over".into());
    }
    to.iter().try_for_each(|(to, input)| g.link(from, to, input).map(|_| ()).map_err(|e| format!("{e:?}")))
}

/// Deletes the source of `to`'s `input` with all that fed only it.
pub fn remove(g: &mut Graph, to: &str, input: &str) -> Result<(), String> {
    let gone = chain(g, to, input);
    if gone.is_empty() {
        return Err("nothing there can be removed".into());
    }
    g.delete(&gone);
    Ok(())
}
