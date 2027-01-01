//! How large the patterns of a material are and how they lie on the part, kept in one Mapping node of its graph. The
//! Material tab's Texture section and the node editor write the same numbers.

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;

use super::shader_graph::{rounded, Graph, Node, Param};
use super::shader_program::report;
use super::shader_source::{plug, source};

const MAPPING: &str = "mapping";
const INPUT: &str = "position";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Size,
    Turn,
    /// Up from flat.
    Tilt,
    /// About the pattern's own length.
    Roll,
    MoveX,
    MoveY,
    MoveZ,
}

impl Row {
    pub const ALL: [Row; 7] = [Row::Size, Row::Turn, Row::Tilt, Row::Roll, Row::MoveX, Row::MoveY, Row::MoveZ];

    /// The node's params this row writes.
    fn params(self) -> &'static [&'static str] {
        match self {
            Row::Size => &["scaleX", "scaleY", "scaleZ"],
            Row::Turn => &["turnZ"],
            Row::Tilt => &["turnY"],
            Row::Roll => &["turnX"],
            Row::MoveX => &["moveX"],
            Row::MoveY => &["moveY"],
            Row::MoveZ => &["moveZ"],
        }
    }

    pub fn key(self) -> &'static str {
        self.params()[0]
    }

    pub fn turns(self) -> bool {
        matches!(self, Row::Turn | Row::Tilt | Row::Roll)
    }

    /// What the row's number is multiplied by to get the node's: degrees to radians, and a tilt counts up.
    fn unit(self) -> f32 {
        match self {
            Row::Tilt => -(1f32.to_radians()),
            Row::Turn | Row::Roll => 1f32.to_radians(),
            _ => 1.0,
        }
    }

    /// What the node takes, in the row's own unit.
    pub fn range(self) -> (f32, f32) {
        if self.turns() {
            return (-180.0, 180.0);
        }
        let spec = super::shader_graph::spec(MAPPING).expect("a node type");
        match spec.params.iter().find(|p| p.0 == self.key()) {
            Some((_, Param::Float { lo, hi, .. })) => (*lo, *hi),
            _ => unreachable!("a number of the Mapping node"),
        }
    }

    /// The row's number, None when the params it stands for differ.
    pub fn of(self, node: Option<&Node>) -> Option<f32> {
        let rest = if self == Row::Size { 1.0 } else { 0.0 };
        let Some(n) = node else { return Some(rest) };
        let mut all = self.params().iter().map(|k| n.number(k, rest));
        let first = all.next()?;
        all.all(|v| (v - first).abs() < 1e-4).then(|| first / self.unit())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Nothing places the patterns yet.
    Free,
    /// The Mapping node that does.
    Node(String),
    /// Other nodes do.
    Wired,
}

fn patterns(g: &Graph) -> impl Iterator<Item = &Node> {
    g.nodes.iter().filter(|n| {
        n.spec().is_some_and(|s| s.group == "patterns")
            && !n.muted
            && n.input(INPUT).is_some()
            && g.upstream(&g.output, &n.id, false)
    })
}

/// The Mapping node that alone places `n`, on the surface point as it is.
fn placed_by<'a>(g: &'a Graph, n: &Node) -> Option<&'a Node> {
    let m = source(g, &n.id, INPUT).filter(|m| m.kind == MAPPING && !m.muted)?;
    source(g, &m.id, INPUT).is_none_or(|p| p.kind == INPUT).then_some(m)
}

/// What places the patterns of `g`, None without a pattern that is drawn.
pub fn of(g: &Graph) -> Option<Placement> {
    let all: Vec<&Node> = patterns(g).collect();
    if all.is_empty() {
        return None;
    }
    let mut nodes: Vec<&str> = all.iter().filter_map(|n| placed_by(g, n)).map(|m| m.id.as_str()).collect();
    nodes.sort_unstable();
    nodes.dedup();
    Some(match nodes[..] {
        [one] => Placement::Node(one.to_string()),
        [] if all.iter().any(|n| source(g, &n.id, INPUT).is_none()) => Placement::Free,
        _ => Placement::Wired,
    })
}

/// The id of the node that places the patterns, one put in before every pattern without a wire when there is none.
fn ensure(g: &mut Graph) -> Result<String, String> {
    match of(g) {
        Some(Placement::Node(id)) => return Ok(id),
        Some(Placement::Free) => {}
        _ => return Err("nothing to place".into()),
    }
    let free: Vec<String> = patterns(g).filter(|n| source(g, &n.id, INPUT).is_none()).map(|n| n.id.clone()).collect();
    let mapping = g.next_id(MAPPING);
    plug(g, MAPPING, &free[0], INPUT)?;
    let place = g.next_id(INPUT);
    plug(g, INPUT, &mapping, INPUT)?;
    let link = |g: &mut Graph, from: &str, to: &str| g.link(from, to, INPUT).map_err(|e| format!("{e:?}"));
    link(g, &format!("{place}:body"), &mapping)?;
    for id in &free[1..] {
        link(g, &mapping, id)?;
    }
    Ok(mapping)
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The inputs whose nodes would no longer fit the program.
    TooBig(Vec<&'static str>),
    Other(String),
}

/// `g` with `row` at `v`, in the row's own unit.
pub fn with(g: &Graph, row: Row, v: f32) -> Result<Graph, Refused> {
    let mut next = g.clone();
    let id = ensure(&mut next).map_err(Refused::Other)?;
    let (lo, hi) = row.range();
    let v = rounded(v.clamp(lo, hi) * row.unit());
    for key in row.params() {
        next.set_param(&id, key, v.clone());
    }
    let had = report(g).too_big;
    let too_big: Vec<_> = report(&next).too_big.into_iter().filter(|k| !had.contains(k)).collect();
    if too_big.is_empty() {
        Ok(next)
    } else {
        Err(Refused::TooBig(too_big))
    }
}
