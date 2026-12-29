//! Nodes on the clipboard, as text so they also go from one window or material to another.

#[cfg(test)]
#[path = "shader_clip_tests.rs"]
mod tests;

use serde_json::{json, Value};

use super::shader_frames::{self, Frame};
use super::shader_graph::{layout, Graph, Node};

const KEY: &str = "fundacadNodes";
/// How far a copy made in place stands off what it was made of.
pub const STEP: f32 = 24.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub nodes: Vec<Node>,
    pub frames: Vec<Frame>,
}

impl Clip {
    /// The nodes with the wires among them, None when none of them can be copied. A frame comes along when all of
    /// its nodes do.
    pub fn of(g: &Graph, ids: &[String]) -> Option<Clip> {
        let mut nodes: Vec<Node> = g.nodes.iter().filter(|n| ids.contains(&n.id) && !n.protected()).cloned().collect();
        let kept: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
        for n in &mut nodes {
            n.links.retain(|_, from| g.source_node(from).is_some_and(|s| kept.contains(&s.id)));
        }
        let frames = g.frames.iter().filter(|f| f.nodes.iter().all(|n| kept.contains(n))).cloned().collect();
        (!nodes.is_empty()).then_some(Clip { nodes, frames })
    }

    pub fn text(&self) -> String {
        let nodes: Vec<Value> = self.nodes.iter().map(Node::to_json).collect();
        let frames: Vec<Value> = self.frames.iter().map(Frame::to_json).collect();
        json!({ KEY: 1, "nodes": nodes, "frames": frames }).to_string()
    }

    /// The nodes a text holds, None for any other text.
    pub fn read(text: &str) -> Option<Clip> {
        let v: Value = serde_json::from_str(text.trim()).ok()?;
        v.get(KEY)?;
        let list = |k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten();
        let mut nodes: Vec<Node> = vec![];
        for mut n in list("nodes").filter_map(Node::of_json) {
            if n.protected() || nodes.iter().any(|o| o.id == n.id) {
                continue;
            }
            let set = |v: f32| if v.is_finite() { v } else { 0.0 };
            n.pos = (set(n.pos.0), set(n.pos.1));
            nodes.push(n);
        }
        let frames = list("frames").filter_map(Frame::of_json).collect();
        (!nodes.is_empty()).then_some(Clip { nodes, frames })
    }

    pub fn middle(&self) -> (f32, f32) {
        let (x, y, w, h) = layout::around(self.nodes.iter().map(layout::rect)).unwrap_or_default();
        (x + w / 2.0, y + h / 2.0)
    }
}

impl Graph {
    /// Puts the clip's nodes in with their middle at `at`, under ids of their own, and returns those.
    pub fn paste(&mut self, clip: &Clip, at: (f32, f32)) -> Vec<String> {
        let mid = clip.middle();
        let was = Graph { nodes: clip.nodes.clone(), output: String::new(), frames: vec![], extra: Default::default() };
        let first = self.nodes.len();
        let mut ids: Vec<(String, String)> = vec![];
        for n in &clip.nodes {
            let id = self.next_id(&n.kind);
            let pos = (n.pos.0 + at.0 - mid.0, n.pos.1 + at.1 - mid.1);
            self.nodes.push(Node { id: id.clone(), pos, ..n.clone() });
            ids.push((n.id.clone(), id));
        }
        let new = |old: &str| ids.iter().find(|i| i.0 == old).map(|i| i.1.clone());
        let mut links = vec![];
        for n in &mut self.nodes[first..] {
            links.extend(std::mem::take(&mut n.links).into_iter().map(|(k, from)| (n.id.clone(), k, from)));
        }
        for (to, key, from) in links {
            let Some(old) = was.source_node(&from).map(|n| &n.id) else { continue };
            let Some(id) = new(old) else { continue };
            let from = format!("{id}{}", &from[old.len()..]);
            // Text from elsewhere may hold a ring.
            if !self.upstream(&from, &to, true) {
                self.node_mut(&to).expect("just put in").links.insert(key, from);
            }
        }
        for f in &clip.frames {
            let nodes = f.nodes.iter().filter_map(|n| new(n)).collect();
            self.frames.push(Frame { id: shader_frames::fresh(&self.frames), nodes, ..f.clone() });
        }
        self.tidy_frames();
        self.carry();
        ids.into_iter().map(|i| i.1).collect()
    }
}
