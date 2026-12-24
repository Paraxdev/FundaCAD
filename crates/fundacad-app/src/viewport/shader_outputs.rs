//! How a link names the output it comes from: a node's id alone means its first output, so graphs from before nodes
//! had several read as they did, and `id:output` a further one, which an older build keeps and leaves undrawn.

#[cfg(test)]
#[path = "shader_outputs_tests.rs"]
mod tests;

use serde_json::Value;

use super::shader_graph::{Graph, Node, Socket};

impl Node {
    /// What the node gives as it is set now, a further output some settings bring among them.
    pub fn outputs(&self) -> Vec<(&'static str, Socket)> {
        let mut out = self.spec().map(|s| s.outputs.to_vec()).unwrap_or_default();
        if self.kind == "picture" && self.choice("use") != "asNormal" {
            out.retain(|o| o.0 != "normal");
        }
        out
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

    pub fn gives(&self, from: &str) -> Option<Socket> {
        self.feed(from).map(|f| f.2)
    }
}
