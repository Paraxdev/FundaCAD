//! How large the patterns of a material are and how they lie on the part, kept in one Mapping node of its graph. The
//! Material tab's Texture section and the node editor write the same numbers.

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;

use glam::{EulerRot, Mat3, Quat, Vec3};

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
    let (lo, hi) = row.range();
    let v = v.clamp(lo, hi) * row.unit();
    write(g, row.params().iter().map(|key| (*key, v)))
}

fn write(g: &Graph, values: impl Iterator<Item = (&'static str, f32)>) -> Result<Graph, Refused> {
    let mut next = g.clone();
    let id = ensure(&mut next).map_err(Refused::Other)?;
    for (key, v) in values {
        next.set_param(&id, key, rounded(v));
    }
    let had = report(g).too_big;
    let too_big: Vec<_> = report(&next).too_big.into_iter().filter(|k| !had.contains(k)).collect();
    if too_big.is_empty() {
        Ok(next)
    } else {
        Err(Refused::TooBig(too_big))
    }
}

/// The longest side, or with `thin` the shortest, where two are alike the one grain.wgsl's g_side_of draws by.
fn side_of(sides: Vec3, thin: bool) -> usize {
    let h = if thin { -sides } else { sides } * Vec3::new(1.0, 1.0, 1.02);
    let flat = usize::from(h.x < h.y);
    if h.z > h[flat] {
        2
    } else {
        flat
    }
}

/// Which way the grain of `n` runs before it is placed, None for a pattern that looks alike every way. `sides` are
/// those of the body's box, which some woods go by.
fn grain_of(n: &Node, sides: Vec3) -> Option<Vec3> {
    let a = n.number("angle", 0.0);
    let axis = |key: &str| match n.choice(key) {
        "alongX" => Vec3::X,
        "alongY" => Vec3::Y,
        _ => Vec3::Z,
    };
    match n.kind.as_str() {
        "brushed" | "scratches" => Some(Vec3::new(a.cos(), 0.0, a.sin())),
        "wave" if n.choice("profile") == "rings" => Some(Vec3::new(a.cos(), 0.0, a.sin())),
        "wave" => Some(Vec3::new(-a.sin(), a.cos(), 0.0)),
        "wood" => Some(axis("axis")),
        "solidwood" => Some(match n.choice("grain") {
            "longestSide" => Vec3::AXES[side_of(sides, false)],
            "nextSide" => {
                let next = 3 - side_of(sides, false) - side_of(sides, true);
                // When all weighted sides tie, g_upright uses Y for axis 3.
                Vec3::AXES.get(next).copied().unwrap_or(Vec3::Y)
            }
            _ => axis("grain"),
        }),
        "picture" => Some(Vec3::X),
        _ => None,
    }
}

fn grain(g: &Graph, sides: Vec3) -> Vec3 {
    patterns(g).find_map(|n| grain_of(n, sides)).unwrap_or(Vec3::X)
}

/// Which way the grain of `g` runs on a body with the box `sides`.
pub fn runs(g: &Graph, sides: Vec3) -> Vec3 {
    let node = match of(g) {
        Some(Placement::Node(id)) => g.node(&id),
        _ => None,
    };
    let turn = |key: &str| node.map_or(0.0, |n| n.number(key, 0.0));
    Quat::from_euler(EulerRot::ZYX, turn("turnZ"), turn("turnY"), turn("turnX")) * grain(g, sides)
}

/// `g` with its grain along the first axis of `frame` and its layers square to the last.
pub fn along(g: &Graph, frame: Mat3, sides: Vec3) -> Result<Graph, Refused> {
    let turn = Quat::from_mat3(&frame) * Quat::from_rotation_arc(grain(g, sides), Vec3::X);
    let (z, y, x) = turn.normalize().to_euler(EulerRot::ZYX);
    write(g, [("turnX", x), ("turnY", y), ("turnZ", z)].into_iter())
}
