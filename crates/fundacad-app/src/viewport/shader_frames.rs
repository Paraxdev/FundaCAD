//! Named frames around nodes of the editor, called groups in the app. A folded one is drawn as one card with a socket
//! for every wire that goes in or out. The nodes stay in the graph as they are, so a frame changes nothing drawn.

#[cfg(test)]
#[path = "shader_frames_tests.rs"]
mod tests;

use serde_json::{json, Map, Value};

use super::shader_graph::{layout, Graph, Node};

pub const FRAMES_KEY: &str = "frames";
/// Longer names are cut, so a card's title and the panel stay readable.
pub const NAME_MOST: usize = 80;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub id: String,
    /// Empty until it is given one, the app's word for a group standing in.
    pub name: String,
    pub nodes: Vec<String>,
    pub folded: bool,
    /// Keys this version does not know, written back as they came.
    pub extra: Map<String, Value>,
}

/// `name` as it is stored: one line, trimmed and cut.
pub fn clean(name: &str) -> String {
    let line: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.trim().chars().take(NAME_MOST).collect::<String>().trim_end().to_string()
}

impl Frame {
    pub(super) fn of_json(v: &Value) -> Option<Frame> {
        let o = v.as_object()?;
        let known = ["id", "name", "nodes", "folded"];
        Some(Frame {
            id: o.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
            name: clean(o.get("name").and_then(Value::as_str).unwrap_or_default()),
            nodes: o.get("nodes")?.as_array()?.iter().filter_map(|n| n.as_str().map(String::from)).collect(),
            folded: o.get("folded").and_then(Value::as_bool).unwrap_or(false),
            extra: o
                .iter()
                .filter(|(k, _)| !known.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        })
    }

    pub(super) fn to_json(&self) -> Value {
        let mut m = self.extra.clone();
        m.insert("id".into(), json!(self.id));
        if !self.name.is_empty() {
            m.insert("name".into(), json!(self.name));
        }
        m.insert("nodes".into(), json!(self.nodes));
        if self.folded {
            m.insert("folded".into(), json!(true));
        }
        Value::Object(m)
    }
}

/// The id a frame gets beside `frames`.
pub(super) fn fresh(frames: &[Frame]) -> String {
    (1..).map(|k| format!("frame{k}")).find(|id| frames.iter().all(|f| f.id != *id)).expect("unbounded")
}

impl Graph {
    pub fn frame(&self, id: &str) -> Option<&Frame> {
        self.frames.iter().find(|f| f.id == id)
    }

    pub fn frame_mut(&mut self, id: &str) -> Option<&mut Frame> {
        self.frames.iter_mut().find(|f| f.id == id)
    }

    pub fn frame_of(&self, node: &str) -> Option<&Frame> {
        self.frames.iter().find(|f| f.nodes.iter().any(|n| n == node))
    }

    /// The folded frame that shows in place of `node`.
    pub fn folded_in(&self, node: &str) -> Option<&Frame> {
        self.frame_of(node).filter(|f| f.folded)
    }

    /// The nodes drawn as cards of their own.
    pub fn shown(&self) -> impl DoubleEndedIterator<Item = &Node> {
        self.nodes.iter().filter(|n| self.folded_in(&n.id).is_none())
    }

    /// Keeps each frame to nodes there are, each in one frame only, and drops the empty ones.
    pub(super) fn tidy_frames(&mut self) {
        let mut taken: Vec<String> = vec![];
        let mut kept: Vec<Frame> = vec![];
        for mut f in std::mem::take(&mut self.frames) {
            f.nodes.retain(|id| {
                let own = self.node(id).is_some_and(|n| !n.protected()) && !taken.contains(id);
                if own {
                    taken.push(id.clone());
                }
                own
            });
            if f.nodes.is_empty() {
                continue;
            }
            if f.id.is_empty() || kept.iter().any(|k| k.id == f.id) {
                f.id = fresh(&kept);
            }
            kept.push(f);
        }
        self.frames = kept;
    }

    /// Puts a new frame around the nodes, out of the ones they were in. Its id, None when none of them can be framed.
    pub fn group(&mut self, ids: &[String]) -> Option<String> {
        let nodes: Vec<String> =
            self.nodes.iter().filter(|n| ids.contains(&n.id) && !n.protected()).map(|n| n.id.clone()).collect();
        if nodes.is_empty() {
            return None;
        }
        let id = fresh(&self.frames);
        self.ungroup(&nodes);
        self.frames.push(Frame { id: id.clone(), nodes, ..Frame::default() });
        Some(id)
    }

    pub fn ungroup(&mut self, ids: &[String]) {
        self.frames.iter_mut().for_each(|f| f.nodes.retain(|n| !ids.contains(n)));
        self.tidy_frames();
    }

    pub fn join(&mut self, ids: &[String], id: &str) {
        if self.frame(id).is_none() {
            return;
        }
        for f in &mut self.frames {
            f.nodes.retain(|n| f.id == id || !ids.contains(n));
            if f.id == id {
                let new: Vec<String> = ids.iter().filter(|n| !f.nodes.contains(n)).cloned().collect();
                f.nodes.extend(new);
            }
        }
        self.tidy_frames();
    }

    /// `ids` with every node of the folded frames they are in, which are picked and moved as one card.
    pub fn whole_cards(&self, ids: &[String]) -> Vec<String> {
        let mut out = ids.to_vec();
        for f in self.frames.iter().filter(|f| f.folded && f.nodes.iter().any(|n| ids.contains(n))) {
            for n in &f.nodes {
                if !out.contains(n) {
                    out.push(n.clone());
                }
            }
        }
        out
    }
}

/// The card of a folded frame: a row for each output its nodes give away, then one for each input fed from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub at: (f32, f32),
    /// As links name them.
    pub outs: Vec<String>,
    /// (node, input)
    pub ins: Vec<(String, String)>,
}

impl Card {
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        let rows = (self.outs.len() + self.ins.len()) as f32;
        (self.at.0, self.at.1, layout::NODE_W, layout::HEADER + rows * layout::ROW + layout::PAD)
    }

    fn row_y(&self, k: usize) -> f32 {
        self.at.1 + layout::HEADER + (k as f32 + 0.5) * layout::ROW
    }

    pub fn out_at(&self, reference: &str) -> Option<(f32, f32)> {
        let k = self.outs.iter().position(|o| o == reference)?;
        Some((self.at.0 + layout::NODE_W, self.row_y(k)))
    }

    pub fn in_at(&self, node: &str, input: &str) -> Option<(f32, f32)> {
        let k = self.ins.iter().position(|i| i.0 == node && i.1 == input)?;
        Some((self.at.0, self.row_y(self.outs.len() + k)))
    }
}

/// The room a frame's edge keeps to its cards.
pub const FRAME_PAD: f32 = 12.0;
/// The width of the header's fold button at its left end.
pub const FOLD: f32 = 24.0;

impl Graph {
    /// The card `f` folds into.
    pub fn card(&self, f: &Frame) -> Card {
        let inside = |id: &str| f.nodes.iter().any(|n| n == id);
        let members = || self.nodes.iter().filter(|n| inside(&n.id));
        let links: Vec<(String, String)> = self
            .links()
            .into_iter()
            .filter(|(_, to, input)| self.node(to).is_some_and(|n| n.input(input).is_some()))
            .filter_map(|(from, to, _)| self.feed(&from).map(|(n, key, _)| (n.reference(key), to)))
            .collect();
        let mut outs = vec![];
        for n in members() {
            let refs: Vec<String> = n.outputs().iter().map(|o| n.reference(o.0)).collect();
            // One that feeds nothing yet keeps its first socket, so it can still be wired.
            let loose = !links.iter().any(|(from, _)| refs.contains(from));
            let away = |r: &String| links.iter().any(|(from, to)| from == r && !inside(to));
            outs.extend(refs.iter().enumerate().filter(|(k, r)| away(r) || loose && *k == 0).map(|(_, r)| r.clone()));
        }
        let mut ins = vec![];
        for n in members() {
            for i in n.inputs() {
                let Some(from) = n.links.get(i.key) else { continue };
                if self.feed(from).is_some_and(|(s, ..)| !inside(&s.id)) {
                    ins.push((n.id.clone(), i.key.to_string()));
                }
            }
        }
        let low = |of: fn(&Node) -> f32| members().map(of).fold(f32::INFINITY, f32::min);
        Card { at: (low(|n| n.pos.0), low(|n| n.pos.1)), outs, ins }
    }

    /// Where `f` is drawn, header and all.
    pub fn frame_rect(&self, f: &Frame) -> (f32, f32, f32, f32) {
        if f.folded {
            return self.card(f).rect();
        }
        let rects = self.nodes.iter().filter(|n| f.nodes.contains(&n.id)).map(layout::rect);
        let (x, y, w, h) = layout::around(rects).unwrap_or_default();
        let top = layout::HEADER + FRAME_PAD;
        (x - FRAME_PAD, y - top, w + 2.0 * FRAME_PAD, h + top + FRAME_PAD)
    }

    /// The nodes of the cards the box between two corners touches.
    pub fn in_box(&self, a: (f32, f32), b: (f32, f32)) -> Vec<String> {
        let touches = |(x, y, w, h): (f32, f32, f32, f32)| {
            x <= a.0.max(b.0) && x + w >= a.0.min(b.0) && y <= a.1.max(b.1) && y + h >= a.1.min(b.1)
        };
        let nodes = self.shown().filter(|n| touches(layout::rect(n))).map(|n| n.id.clone());
        let folded = self.frames.iter().filter(|f| f.folded && touches(self.frame_rect(f)));
        nodes.chain(folded.flat_map(|f| f.nodes.clone())).collect()
    }

    /// The open frame under `p` that `counts`, the last drawn first.
    pub fn frame_at(&self, p: (f32, f32), counts: impl Fn(&Frame) -> bool) -> Option<&Frame> {
        let open = |f: &&Frame| !f.folded && counts(f);
        self.frames.iter().rev().filter(open).find(|f| layout::within(self.frame_rect(f), p))
    }
}
