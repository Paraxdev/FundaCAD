//! How a link names the output it comes from: a node's id alone means its first output, so graphs from before nodes
//! had several read as they did, and `id:output` a further one, which an older build keeps and leaves undrawn.

#[cfg(test)]
#[path = "shader_outputs_tests.rs"]
mod tests;

use serde_json::Value;

use super::shader_graph::{conversion, Graph, Input, Node, Param, Socket, REROUTE, SWITCH_INPUTS};
use super::shader_program::script;

impl Node {
    /// What the node gives as it is set now, a further output some settings bring among them.
    pub fn outputs(&self) -> Vec<(&'static str, Socket)> {
        if let Some(r) = script::of(self) {
            return r.outputs.clone();
        }
        let mut out = self.spec().map(|s| s.outputs.to_vec()).unwrap_or_default();
        if self.kind == "picture" && self.choice("use") != "asNormal" {
            out.retain(|o| o.0 != "normal");
        }
        match (self.kind.as_str(), self.choice("op"), self.choice("kind")) {
            ("vectormath", "dot" | "length" | "distance", _) => out.retain(|o| o.0 == "value"),
            ("vectormath", ..) => out.retain(|o| o.0 == "vector"),
            ("switch", _, "asColor") => out.retain(|o| o.0 == "color"),
            ("switch", _, "asVector") => out.retain(|o| o.0 == "vector"),
            ("switch", ..) => out.retain(|o| o.0 == "value"),
            (REROUTE, ..) => {
                let carried = super::shader_reroute::carried(self.choice("carries"));
                out.retain(|o| o.1 == carried);
            }
            _ => {}
        }
        out
    }

    /// How many inputs a Switch shows.
    pub fn switch_count(&self) -> usize {
        (self.number("count", 2.0).round() as usize).clamp(2, SWITCH_INPUTS.len())
    }

    /// Whether param or input `key` counts in steps of 1.
    pub fn whole(&self, key: &str) -> bool {
        self.input(key).is_some_and(|i| i.socket == Socket::Whole)
            || self.spec().is_some_and(|s| s.params.iter().any(|p| p.0 == key && matches!(p.1, Param::Whole { .. })))
    }

    /// Leaves the inputs a Vector math node's operation reads, and those a Switch counts, of the kind it passes on.
    pub(super) fn fit_vector_inputs(&self, out: &mut Vec<Input>) {
        if self.kind == "math" {
            super::shader_program::tools::fit_math(self.choice("op"), out);
        }
        if self.kind == "vectormath" {
            let op = self.choice("op");
            out.retain(|i| match i.key {
                "b" => !matches!(op, "scale" | "length" | "normalize"),
                "t" => op == "scale",
                "angle" => op == "turnabout",
                _ => true,
            });
        }
        if self.is_reroute() {
            out[0].socket = super::shader_reroute::carried(self.choice("carries"));
        }
        if self.kind == "switch" {
            let count = self.switch_count();
            out.truncate(1 + count);
            out[0].hi = count as f32;
            let socket = match self.choice("kind") {
                "asColor" => Socket::Color,
                "asVector" => Socket::Vector,
                _ => Socket::Float,
            };
            out[1..].iter_mut().for_each(|i| i.socket = socket);
        }
    }

    /// The name a link stores for output `key`.
    pub fn reference(&self, key: &str) -> String {
        match self.outputs().first() {
            Some(first) if first.0 != key => format!("{}:{key}", self.id),
            _ => self.id.clone(),
        }
    }
}

impl Graph {
    /// `from` as its node's id and the output it names, None for the first. An id that holds a colon wins.
    fn split<'a>(&self, from: &'a str) -> (&'a str, Option<&'a str>) {
        if self.node(from).is_some() {
            return (from, None);
        }
        from.rsplit_once(':').map_or((from, None), |(id, key)| (id, Some(key)))
    }

    /// The node behind a link's source, also when it does not give the named output as it is set now.
    pub fn source_node(&self, from: &str) -> Option<&Node> {
        self.node(self.split(from).0)
    }

    /// The node, output and socket a link's source names, None when nothing gives it.
    pub fn feed(&self, from: &str) -> Option<(&Node, &'static str, Socket)> {
        let (id, key) = self.split(from);
        let n = self.node(id)?;
        let outputs = n.outputs();
        let (key, socket) = match key {
            None => *outputs.first()?,
            Some(key) => *outputs.iter().find(|o| o.0 == key)?,
        };
        Some((n, key, socket))
    }

    /// Sets a param and takes off the wires from an output the node no longer gives, which would be linked unseen.
    pub(super) fn set_and_unplug(&mut self, id: &str, key: &str, value: Value) {
        if key == script::CODE && self.node(id).is_some_and(|n| n.kind == script::SCRIPT) {
            return self.rewrite(id, value);
        }
        let given = |g: &Graph| g.node(id).map(Node::outputs).unwrap_or_default();
        let before = given(self);
        self.set_param(id, key, value);
        let after = given(self);
        for (gone, _) in before.iter().filter(|o| !after.contains(o)) {
            let from = format!("{id}:{gone}");
            if self.node(&from).is_none() {
                self.nodes.iter_mut().for_each(|n| n.links.retain(|_, f| *f != from));
            }
        }
    }

    /// Gives a Script node another script. Its wires stay with the names they had, a link to the first output among
    /// them, as long as the new script has a socket of that name they go into or come from.
    fn rewrite(&mut self, id: &str, code: Value) {
        let first = self.node(id).and_then(|n| n.outputs().first().map(|o| o.0));
        let mut from_it = vec![];
        for n in &self.nodes {
            for (input, from) in &n.links {
                let (source, output) = self.split(from);
                if let Some(output) = output.or(first).filter(|_| source == id) {
                    from_it.push((n.id.clone(), input.clone(), output.to_string()));
                }
            }
        }
        self.set_param(id, script::CODE, code);
        let Some(n) = self.node(id) else { return };
        // Text that does not read has no sockets to go by.
        if script::of(n).is_none_or(|r| r.script.is_err()) {
            return;
        }
        let given = n.outputs();
        for (to, input, output) in from_it {
            let now =
                given.iter().any(|o| o.0 == output).then(|| self.node(id).map(|n| n.reference(&output))).flatten();
            let Some(n) = self.node_mut(&to) else { continue };
            match now {
                Some(from) => n.links.insert(input, from),
                None => n.links.remove(&input),
            };
        }
        let fits = |to: &Node, input: &str, from: &str| match (self.gives(from), to.input(input)) {
            (_, None) => to.id != id,
            (_, Some(i)) if i.socket == Socket::Switch => false,
            (Some(from), Some(i)) => conversion(from, i.socket).is_some(),
            (None, Some(_)) => true,
        };
        let mut gone = vec![];
        for n in &self.nodes {
            for (input, from) in &n.links {
                if (n.id == id || self.split(from).0 == id) && !fits(n, input, from) {
                    gone.push((n.id.clone(), input.clone()));
                }
            }
        }
        for (to, input) in gone {
            if let Some(n) = self.node_mut(&to) {
                n.links.remove(&input);
            }
        }
    }

    pub fn gives(&self, from: &str) -> Option<Socket> {
        self.feed(from).map(|f| f.2)
    }
}
