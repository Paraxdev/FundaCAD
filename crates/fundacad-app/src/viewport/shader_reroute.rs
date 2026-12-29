//! The reroute, a point a wire passes through on its way. It gives what comes in, so it takes the kind of its source,
//! and everything that draws reads the graph without it, see [`Graph::straight`].

#[cfg(test)]
#[path = "shader_reroute_tests.rs"]
mod tests;

use std::borrow::Cow;

use serde_json::json;

use super::shader_graph::{conversion, Graph, Node, Socket, REROUTE};

pub const CARRIES: [&str; 6] = ["asValue", "asColor", "asVector", "asNormal", "asHeight", "asShader"];

/// What a reroute's `carries` stands for.
pub fn carried(choice: &str) -> Socket {
    match choice {
        "asColor" => Socket::Color,
        "asVector" => Socket::Vector,
        "asNormal" => Socket::Normal,
        "asHeight" => Socket::Height,
        "asShader" => Socket::Shader,
        _ => Socket::Float,
    }
}

fn carries(socket: Socket) -> &'static str {
    match socket {
        Socket::Color => "asColor",
        Socket::Vector => "asVector",
        Socket::Normal => "asNormal",
        Socket::Height => "asHeight",
        Socket::Shader => "asShader",
        Socket::Float | Socket::Whole | Socket::Switch => "asValue",
    }
}

impl Node {
    pub fn is_reroute(&self) -> bool {
        self.kind == REROUTE
    }

    /// Whether the wires out of this reroute are shown as its name at their ends.
    pub fn by_name(&self) -> bool {
        self.is_reroute() && self.choice("wires") == "asName"
    }
}

impl Graph {
    fn set_carried(&mut self, id: &str, socket: Socket) -> bool {
        let want = carries(socket);
        match self.node_mut(id) {
            Some(n) if n.choice("carries") != want => {
                n.params.insert("carries".into(), json!(want));
                true
            }
            _ => false,
        }
    }

    /// Gives every fed reroute the kind of what feeds it.
    pub(super) fn carry(&mut self) {
        let ids: Vec<String> = self.nodes.iter().filter(|n| n.is_reroute()).map(|n| n.id.clone()).collect();
        for _ in 0..ids.len() {
            let mut changed = false;
            for id in &ids {
                let gives = self.node(id).and_then(|n| n.links.get("in")).and_then(|from| self.gives(from));
                changed |= gives.is_some_and(|socket| self.set_carried(id, socket));
            }
            if !changed {
                return;
            }
        }
    }

    /// Whether everything behind the reroute `id` would still take its wire if it carried `socket`.
    pub(super) fn carries_well(&self, id: &str, socket: Socket) -> bool {
        let mut seen = vec![id.to_string()];
        let mut k = 0;
        while k < seen.len() {
            for (from, to, input) in self.links() {
                let Some(n) = self.node(&to).filter(|_| self.source_node(&from).is_some_and(|s| s.id == seen[k]))
                else {
                    continue;
                };
                if n.is_reroute() {
                    if !seen.contains(&to) {
                        seen.push(to);
                    }
                } else if n.input(&input).is_some_and(|i| conversion(socket, i.socket).is_none()) {
                    return false;
                }
            }
            k += 1;
        }
        true
    }

    /// The reroute the line behind `from` starts at, None when anything else feeds that.
    fn line_start(&self, from: &str) -> Option<String> {
        let mut n = self.source_node(from)?;
        for _ in 0..self.nodes.len() {
            match n.links.get("in").filter(|_| n.is_reroute()) {
                Some(from) => n = self.source_node(from)?,
                None => return n.is_reroute().then(|| n.id.clone()),
            }
        }
        None
    }

    /// Whether only reroutes nothing feeds are behind `from`, which take the kind of what they are wired into.
    pub(super) fn adopts(&self, from: &str, socket: Socket) -> bool {
        socket != Socket::Switch && self.line_start(from).is_some_and(|id| self.carries_well(&id, socket))
    }

    pub(super) fn adopt(&mut self, from: &str, socket: Socket) {
        if let Some(id) = self.line_start(from) {
            self.set_carried(&id, socket);
        }
        self.carry();
    }

    /// What feeds a wire from `from` behind any reroutes, None when one of them is muted or fed by nothing.
    pub fn through<'a>(&'a self, from: &'a str) -> Option<&'a str> {
        let mut from = from;
        for _ in 0..=self.nodes.len() {
            match self.source_node(from) {
                Some(n) if n.is_reroute() && n.muted => return None,
                Some(n) if n.is_reroute() => from = n.links.get("in")?,
                _ => return Some(from),
            }
        }
        None
    }

    /// The graph with every wire going straight to where it ends and no reroutes, what draws it reads.
    pub fn straight(&self) -> Cow<'_, Graph> {
        if !self.nodes.iter().any(Node::is_reroute) {
            return Cow::Borrowed(self);
        }
        let mut g = self.clone();
        for n in &mut g.nodes {
            let links = std::mem::take(&mut n.links);
            n.links = links.into_iter().filter_map(|(k, from)| Some((k, self.through(&from)?.to_string()))).collect();
        }
        g.nodes.retain(|n| !n.is_reroute());
        Cow::Owned(g)
    }
}
