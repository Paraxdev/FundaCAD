//! What a material made of others draws: the Mix materials node blends two of them input by input, the Layer node lays
//! one over another with a depth between them, and a Library material node brings another one in, its graph put in the
//! node's place.

use std::collections::HashMap;

#[cfg(test)]
#[path = "shader_blend_tests.rs"]
mod tests;

use serde_json::Value;

use super::*;
use crate::viewport::material::{self, Finish};
use crate::viewport::material_library;
use crate::viewport::shader_graph::{principled_value, DISPLACEMENT, LAYER, LIBRARY, MIX_MATERIALS, SURFACE};

/// The most steps a mix takes to its materials and the deepest one chain goes, and the most nodes with theirs in it.
const MOST_STEPS: usize = 256;
const DEEPEST: usize = 64;
const MOST_NODES: usize = 4096;

/// A material's graph with each Library material node replaced by the nodes of the material it names.
pub struct Whole {
    graph: Graph,
    /// The fields behind each Material node's inputs, by its id.
    fields: HashMap<String, Finish>,
    /// What stands in for each Library material node, None for one that brings nothing in.
    roots: HashMap<String, Option<String>>,
    /// The output node whose older inputs go over a node's material, by that node's id.
    older: HashMap<String, String>,
}

/// One material of a mix.
#[derive(Clone, Copy)]
struct Leaf<'a> {
    node: &'a Node,
    fields: &'a Finish,
    older: Older<'a>,
}

enum Tree<'a> {
    One(Leaf<'a>),
    Mix(&'a Node, Box<Tree<'a>>, Box<Tree<'a>>),
    /// The first over the second.
    Layer(&'a Node, Box<Tree<'a>>, Box<Tree<'a>>),
}

/// The coat over a material: its weight, roughness, color, the way it faces and its bumps in mm.
#[derive(Clone, Copy)]
struct Skin {
    weight: V,
    rough: V,
    color: V,
    normal: Option<V>,
    height: Option<V>,
}

type Kept<K, T> = HashMap<K, (T, Vec<&'static str>)>;

/// What a side of a mix gave before, by its place in the tree and how deep it lay, with the inputs it left out.
#[derive(Clone, Default)]
pub(super) struct Blends {
    sides: Kept<(usize, &'static str, Option<V>), Option<V>>,
    skins: Kept<(usize, Option<V>), Option<Skin>>,
}

/// The tree outlives the compiler that reads it, so where it lies names it.
fn place(tree: &Tree) -> usize {
    std::ptr::from_ref(tree) as usize
}

/// A walk down a mix.
#[derive(Default)]
struct Walk<'a> {
    path: Vec<String>,
    older: Older<'a>,
    steps: usize,
    crowded: bool,
}

/// The entry a Library material node brings in: the library's own, the look kept when that was deleted, or the
/// built in one.
pub fn brought<'a>(n: &'a Node, lib: &'a [Value]) -> Option<&'a Value> {
    let id = n.text("material").filter(|id| !id.is_empty())?;
    let held = lib.iter().find(|m| material::id_of(m) == Some(id));
    let kept = || n.params.get("last").filter(|m| m.is_object());
    held.or_else(kept).or_else(|| material_library::built_in(id))
}

/// Has the entry's Library material nodes name what `moved` gives a new id by that id.
pub fn follow(m: &mut Value, moved: &HashMap<String, String>) {
    let nodes = m.get_mut(shader_graph::GRAPH_KEY).and_then(|g| g.get_mut("nodes")).and_then(Value::as_array_mut);
    for n in nodes.into_iter().flatten().filter(|n| n["type"] == LIBRARY) {
        let new = n["params"]["material"].as_str().and_then(|id| moved.get(id)).cloned();
        if let Some(new) = new {
            n["params"]["material"] = new.into();
        }
    }
}

/// Whether the material `from` is `target` or brings it in, itself or through another.
pub fn reaches(lib: &[Value], from: &str, target: &str) -> bool {
    let mut seen: HashSet<String> = HashSet::new();
    let mut next = vec![from.to_string()];
    while let Some(id) = next.pop() {
        if id == target {
            return true;
        }
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(m) = lib.iter().find(|m| material::id_of(m) == Some(&id)) else { continue };
        next.extend(named(m));
    }
    false
}

/// The materials the entry's Library material nodes name.
fn named(m: &Value) -> impl Iterator<Item = String> + '_ {
    let nodes = m.get(shader_graph::GRAPH_KEY).and_then(|g| g.get("nodes")).and_then(Value::as_array);
    let library = nodes.into_iter().flatten().filter(|n| n["type"] == LIBRARY);
    library.filter_map(|n| n["params"]["material"].as_str().map(str::to_string))
}

/// Whether the stored graph has a node only [`Whole`] can draw.
pub fn mixes(m: &Value) -> bool {
    let nodes = m.get(shader_graph::GRAPH_KEY).and_then(|g| g.get("nodes")).and_then(Value::as_array);
    let made = |n: &Value| [LIBRARY, MIX_MATERIALS, LAYER, SURFACE].iter().any(|kind| n["type"] == *kind);
    let coated = |n: &Value| n["type"] == PRINCIPLED && COAT_INPUTS.iter().any(|key| n["in"].get(*key).is_some());
    let thick = m.get(material::Field::CoatThickness.key()).and_then(Value::as_f64).is_some_and(|mm| mm > 0.0);
    nodes.into_iter().flatten().any(|n| thick || made(n) || coated(n))
}

/// Every entry of `lib` the material `m` draws with, to tell when one changed.
pub fn parts(m: &Value, lib: &[Value]) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut next: Vec<String> = named(m).collect();
    let mut out = vec![];
    while let Some(id) = next.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(m) = lib.iter().find(|m| material::id_of(m) == Some(&id)) {
            next.extend(named(m));
            out.push(m.clone());
        }
    }
    out
}

/// Keeps the looks of the materials `ids`, about to leave `lib`, in the nodes that bring them in.
pub fn keep_last(lib: &mut [Value], ids: &[String]) {
    // One may bring in another that goes too, so the kept looks settle from the innermost out.
    for _ in 0..ids.len().min(8) {
        let going: Vec<Value> = lib
            .iter()
            .filter(|m| material::id_of(m).is_some_and(|id| ids.iter().any(|x| x == id)))
            .filter(|m| lib.iter().any(|o| brings(o, material::id_of(m).unwrap_or_default())))
            .cloned()
            .collect();
        if going.is_empty() {
            return;
        }
        lib.iter_mut().for_each(|m| keep(m, &going));
    }
}

fn brings(m: &Value, id: &str) -> bool {
    let nodes = m.get(shader_graph::GRAPH_KEY).and_then(|g| g.get("nodes")).and_then(Value::as_array);
    nodes
        .into_iter()
        .flatten()
        .filter(|n| n["type"] == LIBRARY)
        .any(|n| n["params"]["material"] == id || n["params"].get("last").is_some_and(|last| brings(last, id)))
}

fn keep(m: &mut Value, going: &[Value]) {
    let nodes = m.get_mut(shader_graph::GRAPH_KEY).and_then(|g| g.get_mut("nodes")).and_then(Value::as_array_mut);
    for n in nodes.into_iter().flatten().filter(|n| n["type"] == LIBRARY) {
        let Some(params) = n.get_mut("params").and_then(Value::as_object_mut) else { continue };
        let gone = going.iter().find(|g| params.get("material").is_some_and(|id| *id == g["id"]));
        if let Some(gone) = gone {
            params.insert("last".into(), gone.clone());
        } else if let Some(last) = params.get_mut("last") {
            keep(last, going);
        }
    }
}

/// The node the output's older inputs go over: the graph's own Material node the surface takes, else all it takes.
fn drives(g: &Graph, surface: &str) -> Option<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut next = vec![surface];
    while let Some(from) = next.pop() {
        let Some(n) = g.source_node(from) else { continue };
        if n.kind == PRINCIPLED {
            return Some(n.id.clone());
        }
        if n.kind == MIX_MATERIALS && seen.insert(&n.id) {
            let sides: &[&str] = if n.muted { &["a"] } else { &["b", "a"] };
            next.extend(sides.iter().filter_map(|key| n.links.get(*key)).map(String::as_str));
        }
        if n.kind == LAYER && seen.insert(&n.id) {
            let sides: &[&str] = if n.muted { &["base"] } else { &["base", "top"] };
            next.extend(sides.iter().filter_map(|key| n.links.get(*key)).map(String::as_str));
        }
    }
    g.source_node(surface).map(|n| n.id.clone())
}

impl Whole {
    /// The material `id` with the graph `g` over the fields `own`.
    pub fn new(id: &str, g: &Graph, own: &Finish, lib: &[Value]) -> Whole {
        let g = &*g.straight();
        let mut w = Whole { graph: g.clone(), fields: HashMap::new(), roots: HashMap::new(), older: HashMap::new() };
        let surface = g.node(&g.output).and_then(|o| o.links.get("surface"));
        if let Some(over) = surface.and_then(|s| drives(g, s)) {
            w.older.insert(over, g.output.clone());
        }
        for n in g.nodes.iter().filter(|n| n.kind == PRINCIPLED) {
            w.fields.insert(n.id.clone(), own.clone());
        }
        w.fields.extend(g.nodes.iter().filter(|n| n.kind == SURFACE).map(|n| (n.id.clone(), look_of(n))));
        let mut chain = vec![id.to_string()];
        w.bring_in(0, lib, &mut chain);
        w
    }

    /// Puts the materials named by the Library material nodes from `first` on in their place.
    fn bring_in(&mut self, first: usize, lib: &[Value], chain: &mut Vec<String>) {
        let library = self.graph.nodes[first..].iter().filter(|n| n.kind == LIBRARY && !n.muted);
        for n in library.cloned().collect::<Vec<Node>>() {
            let root = self.bring(&n, lib, chain);
            self.roots.insert(n.id, root);
        }
    }

    fn bring(&mut self, n: &Node, lib: &[Value], chain: &mut Vec<String>) -> Option<String> {
        let m = brought(n, lib)?;
        let id = material::id_of(m)?.to_string();
        let own = material::own_finish(m)?;
        let g = Graph::of_material(m).straight().into_owned();
        if chain.contains(&id) || self.graph.nodes.len() + g.nodes.len() > MOST_NODES {
            return None;
        }
        let under = |id: &str| format!("{}/{id}", n.id);
        let first = self.graph.nodes.len();
        let surface = g.node(&g.output).and_then(|o| o.links.get("surface")).cloned();
        let surface = surface.filter(|s| {
            g.source_node(s).is_some_and(|s| !s.muted || [MIX_MATERIALS, LAYER].contains(&s.kind.as_str()))
        });
        let over = surface.as_ref().and_then(|s| drives(&g, s)).map(|id| under(&id));
        let root = surface.map_or_else(|| under("own"), |s| under(&s));
        self.older.insert(over.unwrap_or_else(|| root.clone()), under(&g.output));
        for mut node in g.nodes.into_iter().filter(|n| n.kind != OUTPUT || n.id == g.output) {
            node.id = under(&node.id);
            node.links.values_mut().for_each(|from| *from = under(from));
            if node.kind == PRINCIPLED {
                self.fields.insert(node.id.clone(), own.clone());
            } else if node.kind == SURFACE {
                self.fields.insert(node.id.clone(), look_of(&node));
            }
            self.graph.nodes.push(node);
        }
        if self.graph.node(&root).is_none() {
            let mut plain = self.graph.nodes.iter().find(|n| n.kind == PRINCIPLED)?.clone();
            plain.id = root.clone();
            plain.links.clear();
            self.fields.insert(root.clone(), own);
            self.graph.nodes.push(plain);
        }
        chain.push(id);
        self.bring_in(first, lib, chain);
        chain.pop();
        Some(root)
    }

    fn at<'a>(&'a self, from: &str, walk: &mut Walk<'a>) -> Option<Tree<'a>> {
        // Two sides of one mix may lead to the same next one, so the steps are counted, not only the depth.
        walk.crowded |= walk.steps == MOST_STEPS || walk.path.len() == DEEPEST;
        if walk.crowded {
            return None;
        }
        walk.steps += 1;
        let n = self.graph.source_node(from)?;
        if walk.path.contains(&n.id) {
            return None;
        }
        walk.path.push(n.id.clone());
        let outer = walk.older;
        if let Some(o) = self.older.get(&n.id).and_then(|o| self.graph.node(o)) {
            for (over, (key, ..)) in walk.older.iter_mut().zip(OLDER) {
                let fed = o.links.get(key).and_then(|from| self.graph.source_node(from)).is_some_and(|s| !s.muted);
                *over = over.or(fed.then_some(o));
            }
        }
        let tree = self.stands(n, walk);
        walk.older = outer;
        walk.path.pop();
        tree
    }

    fn stands<'a>(&'a self, n: &'a Node, walk: &mut Walk<'a>) -> Option<Tree<'a>> {
        match n.kind.as_str() {
            PRINCIPLED | SURFACE => {
                Some(Tree::One(Leaf { node: n, fields: self.fields.get(&n.id)?, older: walk.older }))
            }
            LIBRARY if !n.muted => self.at(self.roots.get(&n.id)?.as_ref()?, walk),
            MIX_MATERIALS => {
                let mut side = |key: &str| n.links.get(key).and_then(|from| self.at(from, walk));
                if n.muted {
                    return side("a");
                }
                let fixed = self.graph.feed(n.links.get("t").map_or("", String::as_str)).is_none();
                match (side("a"), side("b")) {
                    (Some(a), Some(b)) => Some(match n.number("t", 0.5) {
                        t if fixed && t <= 0.0 => a,
                        t if fixed && t >= 1.0 => b,
                        _ => Tree::Mix(n, Box::new(a), Box::new(b)),
                    }),
                    (a, b) => a.or(b),
                }
            }
            LAYER => {
                let mut side = |key: &str| n.links.get(key).and_then(|from| self.at(from, walk));
                if n.muted {
                    return side("base");
                }
                let bare = self.graph.feed(n.links.get("cover").map_or("", String::as_str)).is_none()
                    && n.number("cover", 1.0) <= 0.0;
                match (side("top"), side("base")) {
                    (Some(_), Some(base)) if bare => Some(base),
                    (Some(top), Some(base)) => Some(Tree::Layer(n, Box::new(top), Box::new(base))),
                    (top, base) => top.or(base),
                }
            }
            _ => None,
        }
    }

    fn tree(&self, from: &str) -> (Option<Tree<'_>>, bool) {
        let mut walk = Walk::default();
        let t = self.at(from, &mut walk);
        (t, walk.crowded)
    }

    /// What the renderers draw, None for a graph whose surface is fed by none of the materials.
    pub fn draw(&self) -> Option<(Finish, Report)> {
        let from = self.graph.node(&self.graph.output)?.links.get("surface")?;
        let (tree, crowded) = self.tree(from);
        let (mut f, mut r) = self.finish(&tree?);
        if crowded {
            r.too_big.push("surface");
        }
        f.graph = r.program.clone();
        Some((f, r))
    }

    /// The Layer node of `g`, the graph this was made from, whose top lets nothing below it be seen.
    pub fn hiding(&self, g: &Graph) -> Option<&Node> {
        fn opaque(tree: &Tree) -> bool {
            match tree {
                Tree::One(m) => !m.node.links.contains_key("transmission") && m.fields.transmission_weight <= 0.0,
                Tree::Mix(_, a, b) | Tree::Layer(_, a, b) => opaque(a) && opaque(b),
            }
        }
        fn find<'a>(tree: &Tree<'a>, g: &Graph) -> Option<&'a Node> {
            match tree {
                Tree::One(_) => None,
                Tree::Mix(_, a, b) => find(a, g).or_else(|| find(b, g)),
                Tree::Layer(n, top, base) => {
                    let whole = !n.links.contains_key("cover") && n.number("cover", 1.0) >= 1.0;
                    let here = whole && opaque(top) && g.node(&n.id).is_some();
                    here.then_some(*n).or_else(|| find(top, g)).or_else(|| find(base, g))
                }
            }
        }
        find(&self.tree(self.graph.node(&self.graph.output)?.links.get("surface")?).0?, g)
    }

    /// The look of the material that `from`, a link's source, stands for.
    pub fn look(&self, from: &str) -> Option<Finish> {
        let (mut f, r) = self.finish(&self.tree(from).0?);
        f.graph = r.program;
        Some(f)
    }

    /// The program that shows the base color of a node that gives a material, else [`super::preview`]'s.
    pub fn preview(&self, node: &str) -> Option<Program> {
        if !matches!(self.graph.node(node)?.output(), Some(Socket::Shader)) {
            return super::preview(&self.graph, node);
        }
        let tree = self.tree(node).0?;
        let mut c = Compiler::new(&self.graph);
        c.lens = c.lens(&tree);
        let r = c.blend(&tree, "baseColor", &mut vec![])??;
        c.emit(Op {
            code: OUT_BASE,
            dst: None,
            a: Some(r),
            b: None,
            t: None,
            at: None,
            w: 0.0,
            k: [1.0, 0.0, 0.0, 0.0],
        })?;
        c.allocate()
    }

    /// What decides [`Whole::preview`]'s programs.
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn fields(&self) -> impl Iterator<Item = (&String, &Finish)> {
        self.graph.nodes.iter().filter_map(|n| self.fields.get_key_value(&n.id))
    }

    fn finish(&self, tree: &Tree) -> (Finish, Report) {
        let c = Compiler::new(&self.graph);
        if let (Tree::One(m), false) = (tree, c.layered(tree)) {
            let mut skipped = vec![];
            let mut sinks = c.material_sinks(m.node, &mut skipped);
            sinks.extend(c.older_sinks(m.older));
            let mut r = c.report(sinks, skipped);
            if !r.too_big.contains(&"displacement") {
                r.program.2 = Compiler::new(&self.graph).relief(|c| c.moved(m.node));
            }
            return (m.fields.clone(), r);
        }
        let (f, mut r) = c.mixed(tree);
        if !r.too_big.contains(&"displacement") {
            r.program.2 = Compiler::new(&self.graph).relief(|c| c.blend(tree, "displacement", &mut vec![])?);
        }
        (f, r)
    }
}

/// The blend's inputs with a field in the material, then the ones without.
const KEYS: [&str; 19] = [
    "baseColor",
    "roughness",
    "metallic",
    "transmission",
    "ior",
    "dispersion",
    "tintDepth",
    "tint",
    "subsurface",
    "subsurfaceRadius",
    "emission",
    "coat",
    "sheen",
    "anisotropy",
    "anisotropyRotation",
    "diffuseRoughness",
    "height",
    "displacement",
    "normal",
];

/// The inputs of the coat only a layered material drives, the coat's weight being any material's.
const COAT_INPUTS: [&str; 4] = ["coatRoughness", "coatColor", "coatNormal", "coatThickness"];

/// What a Surface node holds in its own inputs.
fn look_of(n: &Node) -> Finish {
    let value = |key: &str| n.input(key).map_or(0.0, |i| n.number(key, i.default).clamp(i.lo, i.hi));
    let color = shader_graph::colour_param(n, &shader_graph::colour_key("baseColor"), shader_graph::UNPLUGGED);
    Finish {
        metallic: value("metallic"),
        roughness: value("roughness"),
        anisotropy: value("anisotropy"),
        anisotropy_rotation: value("anisotropyRotation"),
        transmission_weight: value("transmission"),
        ior: value("ior"),
        emission_strength: value("emission") * material::MAX_EMISSIVE_INTENSITY,
        ..Finish::plain(color)
    }
}

fn linear(rgb: u32) -> [f32; 4] {
    look::linear(rgb, 1.0)
}

fn srgb([r, g, b, _]: [f32; 4]) -> u32 {
    look::srgb([r, g, b])
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `a` and `b` blended at `t` as far as one number each goes, for what no program drives and for the estimates.
fn blended(a: &Finish, b: &Finish, t: f32) -> Finish {
    let color = |a: u32, b: u32, t: f32| {
        let (a, b) = (linear(a), linear(b));
        srgb(std::array::from_fn(|i| lerp(a[i], b[i], t)))
    };
    // How far to go from a to b for what only shows as much as a weight of each side has it.
    let share = |of: fn(&Finish) -> f32| {
        let (a, b) = (of(a) * (1.0 - t), of(b) * t);
        if a + b > 0.0 {
            b / (a + b)
        } else {
            t
        }
    };
    let coat = share(|f| f.coat_weight);
    let sheen = share(|f| f.sheen_weight);
    let stretch = share(|f| f.anisotropy);
    let (absorption_color, absorption_distance) = match (a.absorption_distance > 0.0, b.absorption_distance > 0.0) {
        (true, true) => {
            (color(a.absorption_color, b.absorption_color, t), lerp(a.absorption_distance, b.absorption_distance, t))
        }
        (true, false) => (color(a.absorption_color, 0xffffff, t), a.absorption_distance),
        _ => (color(0xffffff, b.absorption_color, t), b.absorption_distance),
    };
    let scatters = if a.subsurface_weight > 0.0 { a } else { b };
    Finish {
        base_color: color(a.base_color, b.base_color, t),
        metallic: lerp(a.metallic, b.metallic, t),
        roughness: lerp(a.roughness, b.roughness, t),
        ior: lerp(a.ior, b.ior, t),
        transmission_weight: lerp(a.transmission_weight, b.transmission_weight, t),
        absorption_color,
        absorption_distance,
        dispersion: lerp(a.dispersion, b.dispersion, t),
        thin_walled: if b.transmission_weight > a.transmission_weight { b.thin_walled } else { a.thin_walled },
        subsurface_weight: lerp(a.subsurface_weight, b.subsurface_weight, t),
        subsurface_radius: scatters.subsurface_radius,
        subsurface_scale: scatters.subsurface_scale,
        subsurface_direction: scatters.subsurface_direction,
        coat_weight: lerp(a.coat_weight, b.coat_weight, t),
        coat_roughness: lerp(a.coat_roughness, b.coat_roughness, coat),
        coat_ior: lerp(a.coat_ior, b.coat_ior, coat),
        coat_color: color(a.coat_color, b.coat_color, coat),
        coat_thickness: lerp(a.coat_thickness, b.coat_thickness, coat),
        specular_weight: lerp(a.specular_weight, b.specular_weight, t),
        specular_color: color(a.specular_color, b.specular_color, t),
        anisotropy: lerp(a.anisotropy, b.anisotropy, t),
        anisotropy_rotation: lerp(a.anisotropy_rotation, b.anisotropy_rotation, stretch),
        sheen_weight: lerp(a.sheen_weight, b.sheen_weight, t),
        sheen_roughness: lerp(a.sheen_roughness, b.sheen_roughness, sheen),
        sheen_color: (a.sheen_color.is_some() || b.sheen_color.is_some()).then(|| {
            let [r, g, b] = {
                let (a, b) = (material::sheen_color(a), material::sheen_color(b));
                std::array::from_fn(|i| lerp(a[i], b[i], sheen))
            };
            srgb([r, g, b, 1.0])
        }),
        diffuse_roughness: lerp(a.diffuse_roughness, b.diffuse_roughness, t),
        film_thickness: lerp(a.film_thickness, b.film_thickness, t),
        film_ior: match (a.film_thickness > 0.0, b.film_thickness > 0.0) {
            (true, false) => a.film_ior,
            (false, true) => b.film_ior,
            _ => lerp(a.film_ior, b.film_ior, t),
        },
        emission_strength: lerp(a.emission_strength, b.emission_strength, t),
        alpha: lerp(a.alpha, b.alpha, t),
        casts_light: a.casts_light && b.casts_light,
        graph: Default::default(),
    }
}

impl<'a> Compiler<'a> {
    fn mixed(mut self, tree: &Tree<'a>) -> (Finish, Report) {
        let mut f = self.estimate(tree);
        let layered = self.layered(tree);
        if layered {
            self.lens = self.lens(tree);
            f.coat_ior = self.lens;
        }
        let reach = self.reach(tree);
        if reach > 0.0 {
            f.subsurface_scale = reach;
        }
        let (mut skipped, mut too_big, mut sinks) = (vec![], vec![], vec![]);
        let coat_keys: &[&'static str] =
            if layered { &["coatRoughness", "coatColor", "coatNormal", "coatHeight"] } else { &[] };
        for key in KEYS.into_iter().chain(coat_keys.iter().copied()) {
            let mark = self.mark();
            self.full = false;
            let name = match key {
                "height" => "normal",
                "coatHeight" => "coatNormal",
                _ => key,
            };
            let v = if layered && key.starts_with("coat") {
                self.skin(tree, &mut skipped).map(|s| self.of_skin(tree, s?, key))
            } else {
                self.blend(tree, key, &mut skipped)
            };
            match v {
                Some(None) => {}
                Some(Some(v)) => {
                    let v = if key == "displacement" { self.over_bump(tree, v) } else { Some(v) };
                    let Some(v) = v else {
                        self.back_to(mark);
                        too_big.push(name);
                        continue;
                    };
                    if self.value(v).is_some_and(|v| set_field(&mut f, key, v)) {
                        continue;
                    }
                    let (code, k) = sink_of(key);
                    let done = self.sink_value(code, v, k);
                    if done.is_some() {
                        sinks.push((name, mark));
                    } else {
                        self.back_to(mark);
                        too_big.push(name);
                    }
                }
                None => {
                    self.back_to(mark);
                    too_big.push(name);
                }
            }
        }
        skipped.dedup();
        (f, self.settle(sinks, skipped, too_big))
    }

    fn estimate(&mut self, tree: &Tree<'a>) -> Finish {
        match tree {
            Tree::One(m) => m.fields.clone(),
            Tree::Mix(n, a, b) => {
                let t = if self.source(n, "t").is_some() { 0.5 } else { n.number("t", 0.5).clamp(0.0, 1.0) };
                blended(&self.estimate(a), &self.estimate(b), t)
            }
            Tree::Layer(n, top, base) => {
                let cover =
                    if self.source(n, "cover").is_some() { 0.5 } else { n.number("cover", 1.0).clamp(0.0, 1.0) };
                let (top, base) = (self.estimate(top), self.estimate(base));
                let clear = top.transmission_weight * (1.0 - top.metallic);
                let f = blended(&base, &top, cover * (1.0 - clear));
                let coat = if top.coat_weight > 0.0 { &top } else { &base };
                Finish {
                    transmission_weight: base.transmission_weight * (1.0 - cover * (1.0 - clear)),
                    coat_weight: lerp(coat.coat_weight, 1.0, cover * clear),
                    coat_roughness: coat.coat_roughness,
                    coat_color: coat.coat_color,
                    ..f
                }
            }
        }
    }

    /// Whether anything of the tree lies under something else of it.
    fn layered(&self, tree: &Tree<'a>) -> bool {
        match tree {
            Tree::One(m) => {
                self.coated(m)
                    && (m.fields.coat_thickness > 0.0 || COAT_INPUTS.iter().any(|k| self.source(m.node, k).is_some()))
            }
            Tree::Mix(_, a, b) => self.layered(a) || self.layered(b),
            Tree::Layer(..) => true,
        }
    }

    fn coated(&self, m: &Leaf<'a>) -> bool {
        m.fields.coat_weight > 0.0 || self.source(m.node, "coat").is_some()
    }

    /// Whether the tree has a coat of its own, by its material's or by a clear layer.
    fn covered(&self, tree: &Tree<'a>) -> bool {
        match tree {
            Tree::One(m) => self.coated(m),
            Tree::Mix(_, a, b) => self.covered(a) || self.covered(b),
            Tree::Layer(_, top, base) => self.covered(top) || self.clear(top) || self.covered(base),
        }
    }

    /// Whether light may go through the tree as through glass.
    fn clear(&self, tree: &Tree<'a>) -> bool {
        match tree {
            Tree::One(m) => m.fields.transmission_weight > 0.0 || self.source(m.node, "transmission").is_some(),
            Tree::Mix(_, a, b) => self.clear(a) || self.clear(b),
            Tree::Layer(_, top, base) => self.clear(top) && self.clear(base),
        }
    }

    /// The index of the outermost clear layer.
    fn lens(&self, tree: &Tree<'a>) -> f32 {
        match tree {
            Tree::One(m) if self.coated(m) => m.fields.coat_ior,
            Tree::One(m) if self.clear(tree) => m.fields.ior,
            Tree::One(..) => material::COAT_IOR,
            Tree::Mix(_, a, b) | Tree::Layer(_, a, b) => {
                self.lens(if self.covered(a) || self.clear(a) { a } else { b })
            }
        }
    }

    /// What `f` takes `by` mm further down.
    fn under<T>(&mut self, by: Option<V>, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let outer = self.deep;
        let by = by.filter(|v| self.value(*v).is_none_or(|v| v[0] != 0.0));
        self.deep = match (outer, by) {
            (Some(a), Some(b)) => Some(self.plus(a, b)?),
            (a, b) => b.or(a),
        };
        let r = f(self);
        self.deep = outer;
        r
    }

    /// How far under its own face a tree's outermost solid lies, None where it is that face.
    fn sunk_in(&mut self, tree: &Tree<'a>) -> Option<Option<V>> {
        Some(match tree {
            Tree::One(m) if !self.coated(m) => None,
            Tree::One(m) => match self.source(m.node, "coatThickness") {
                Some(_) => Some(self.input(m.node, "coatThickness")?),
                None if m.fields.coat_thickness > 0.0 => Some(self.konst([m.fields.coat_thickness; 4])?),
                None => None,
            },
            Tree::Mix(..) => None,
            Tree::Layer(_, top, _) => self.sunk_in(top)?,
        })
    }

    /// How much of the base of a layer its top hides: as far as it reaches and no light goes through it.
    fn hides(&mut self, n: &Node, top: &Tree<'a>) -> Option<V> {
        let by = self.sunk_in(top)?;
        let cover = self.under(by, |c| c.input(n, "cover"))?;
        let through = self.through(top)?;
        let one = self.konst([1.0; 4])?;
        let solid = self.out(MATH, Some(one), Some(through), [1.0, 0.0, 0.0, 0.0])?;
        self.times(cover, solid)
    }

    /// The light a tree lets through as glass.
    fn through(&mut self, tree: &Tree<'a>) -> Option<V> {
        let clear = self.blend(tree, "transmission", &mut vec![])??;
        if self.value(clear).is_some_and(|v| v[0] == 0.0) {
            return Some(clear);
        }
        let (metal, one) = (self.blend(tree, "metallic", &mut vec![])??, self.konst([1.0; 4])?);
        let glass = self.out(MATH, Some(one), Some(metal), [1.0, 0.0, 0.0, 0.0])?;
        self.times(clear, glass)
    }

    /// How deep the base of a layer lies under the tree's face.
    fn depth(&mut self, n: &Node, top: &Tree<'a>) -> Option<V> {
        let (by, depth) = (self.sunk_in(top)?, self.input(n, "depth")?);
        match by {
            Some(by) => self.plus(by, depth),
            None => Some(depth),
        }
    }

    /// The coat of the whole tree: None when it does not fit, Some(None) when it has none. Kept as [`Compiler::sides`].
    fn skin(&mut self, tree: &Tree<'a>, skipped: &mut Vec<&'static str>) -> Option<Option<Skin>> {
        let at = (place(tree), self.deep);
        if let Some((s, left_out)) = self.blends.skins.get(&at) {
            skipped.extend(left_out);
            return Some(*s);
        }
        let mut left_out = vec![];
        let s = self.worked_skin(tree, &mut left_out);
        skipped.extend(&left_out);
        self.blends.skins.insert(at, (s?, left_out));
        s
    }

    fn worked_skin(&mut self, tree: &Tree<'a>, skipped: &mut Vec<&'static str>) -> Option<Option<Skin>> {
        match tree {
            Tree::One(m) if !self.coated(m) => Some(None),
            Tree::One(m) => {
                let mut of = |c: &mut Self, key| c.one(m, key, 1.0, skipped)?;
                let (weight, rough) = (of(self, "coat")?, of(self, "coatRoughness")?);
                let color = of(self, "coatColor")?;
                let fed = self.fed(m.node, "coatNormal").map(|f| f.1);
                let (normal, height) = match self.source(m.node, "coatNormal") {
                    Some(b) if b.kind != "bump" && fed == Some(Socket::Vector) => {
                        (Some(self.normal(m.node, "coatNormal")?), None)
                    }
                    Some(b) => (None, Some(self.height(m.node, "coatNormal", b)?)),
                    None => (None, None),
                };
                Some(Some(Skin { weight, rough, color, normal, height }))
            }
            Tree::Mix(n, a, b) => {
                let (a, b) = (self.skin(a, skipped)?, self.skin(b, skipped)?);
                let t = self.input(n, "t")?;
                self.skins(t, a, b)
            }
            Tree::Layer(n, top, base) => {
                if let Some(own) = self.skin(top, skipped)? {
                    return Some(Some(own));
                }
                let base = self.skin(base, skipped)?;
                let cover = self.input(n, "cover")?;
                let through = self.through(top)?;
                if self.value(through).is_some_and(|v| v[0] == 0.0) {
                    return self.skins(cover, base, None);
                }
                let depth = self.input(n, "depth")?;
                let clear = Skin {
                    weight: self.konst([1.0; 4])?,
                    rough: self.blend(top, "roughness", skipped)??,
                    color: self.dye(top, depth)?,
                    normal: if self.any(top, "normal") { self.blend(top, "normal", skipped)? } else { None },
                    height: if self.any(top, "height") { self.blend(top, "height", skipped)? } else { None },
                };
                let t = self.times(cover, through)?;
                self.skins(t, base, Some(clear))
            }
        }
    }

    /// The coat `b` over the coat `a` by `t`.
    fn skins(&mut self, t: V, a: Option<Skin>, b: Option<Skin>) -> Option<Option<Skin>> {
        let Some(any) = a.or(b) else { return Some(None) };
        let none = Skin { weight: self.konst([0.0; 4])?, ..any };
        let (a, b) = (a.unwrap_or(none), b.unwrap_or(none));
        let facing = self.out(FACING, None, None, [0.0; 4])?;
        let level = self.konst([0.0; 4])?;
        let mut either = |a: Option<V>, b: Option<V>, or: V| match (a, b) {
            (None, None) => Some(None),
            _ => self.mix(t, a.unwrap_or(or), b.unwrap_or(or)).map(Some),
        };
        let (normal, height) = (either(a.normal, b.normal, facing)?, either(a.height, b.height, level)?);
        Some(Some(Skin {
            weight: self.mix(t, a.weight, b.weight)?,
            rough: self.mix(t, a.rough, b.rough)?,
            color: self.mix(t, a.color, b.color)?,
            normal,
            height,
        }))
    }

    /// What a clear layer `depth` mm thick leaves of light that goes straight in and out of it.
    fn dye(&mut self, top: &Tree<'a>, depth: V) -> Option<V> {
        let paint = self.blend(top, "baseColor", &mut vec![])??;
        if !self.any(top, "tintDepth") {
            return Some(paint);
        }
        let (tint, reach) = (self.blend(top, "tint", &mut vec![])??, self.blend(top, "tintDepth", &mut vec![])??);
        let (less, twice) = (self.konst([-1.0; 4])?, self.konst([2.0; 4])?);
        let per_mm = self.out(MATH, Some(reach), Some(less), [5.0, 0.0, 0.0, 0.0])?;
        let long = self.times(depth, twice)?;
        let long = self.times(long, per_mm)?;
        let left = self.out(MATH, Some(tint), Some(long), [5.0, 0.0, 0.0, 0.0])?;
        self.times(paint, left)
    }

    /// `key` of the coat `s`. A coat over bumps stays smooth, which takes no step where there are none.
    fn of_skin(&mut self, tree: &Tree<'a>, s: Skin, key: &str) -> Option<V> {
        match key {
            "coat" => Some(s.weight),
            "coatRoughness" => Some(s.rough),
            "coatColor" => Some(s.color),
            "coatHeight" => s.height,
            _ if s.normal.is_some() => s.normal,
            _ if s.height.is_none() && !self.any(tree, "normal") && !self.any(tree, "height") => None,
            _ => self.out(FACING, None, None, [0.0; 4]),
        }
    }

    /// The scale every side's scatter radius is told in, 0 when none scatters: radii go through the program as a
    /// share of the material's one scale, up to 1.
    fn reach(&self, tree: &Tree<'a>) -> f32 {
        match tree {
            Tree::One(m) if self.has(m, "subsurfaceRadius") => {
                let f = m.fields;
                f.subsurface_scale * f.subsurface_radius.into_iter().fold(1.0, f32::max)
            }
            Tree::One(..) => 0.0,
            Tree::Mix(_, a, b) | Tree::Layer(_, a, b) => self.reach(a).max(self.reach(b)),
        }
    }

    /// Whether `key` means anything on this side, else the blend takes the other's: a solid has no glass tint.
    fn has(&self, m: &Leaf<'a>, key: &str) -> bool {
        let (p, f) = (m.node, m.fields);
        let fed = |key: &str| self.source(p, key).is_some();
        let glass = fed("transmission") || f.transmission_weight > 0.0;
        match key {
            "dispersion" => glass,
            "tintDepth" => glass && (fed("tint") || fed("tintDepth") || f.absorption_distance > 0.0),
            "subsurfaceRadius" => fed("subsurface") || f.subsurface_weight > 0.0,
            "anisotropyRotation" => fed("anisotropy") || f.anisotropy > 0.0,
            "height" => self.older(m, key).is_some() || fed("normal") && !self.bends(p),
            "normal" => self.bends(p),
            "displacement" => fed("displacement"),
            _ => true,
        }
    }

    /// Whether a normal map feeds the Material node, not a height.
    pub(super) fn bends(&self, p: &Node) -> bool {
        self.source(p, "normal").is_some_and(|s| s.kind != "bump")
            && self.fed(p, "normal").is_some_and(|f| f.1 == Socket::Vector)
    }

    /// `key` of the whole tree: None when it does not fit, Some(None) when no side has it.
    fn blend(&mut self, tree: &Tree<'a>, key: &'static str, skipped: &mut Vec<&'static str>) -> Option<Option<V>> {
        match key {
            "tint" if !self.any(tree, "tintDepth") => return Some(None),
            "normal" | "height" | "displacement" if !self.any(tree, key) => return Some(None),
            "subsurfaceRadius" => {
                let reach = self.reach(tree);
                return self.sides(tree, key, reach.max(1e-6), skipped);
            }
            _ => {}
        }
        self.sides(tree, key, 1.0, skipped)
    }

    fn any(&self, tree: &Tree<'a>, key: &str) -> bool {
        match tree {
            Tree::One(m) => self.has(m, key),
            Tree::Mix(_, a, b) | Tree::Layer(_, a, b) => self.any(a, key) || self.any(b, key),
        }
    }

    /// [`Compiler::worked_sides`], worked out once at each depth: a layer asks several times for what lies in it, so
    /// each one on the way down would multiply the work.
    fn sides(
        &mut self,
        tree: &Tree<'a>,
        key: &'static str,
        reach: f32,
        skipped: &mut Vec<&'static str>,
    ) -> Option<Option<V>> {
        let at = (place(tree), key, self.deep);
        if let Some((v, left_out)) = self.blends.sides.get(&at) {
            skipped.extend(left_out);
            return Some(*v);
        }
        let mut left_out = vec![];
        let v = self.worked_sides(tree, key, reach, &mut left_out);
        skipped.extend(&left_out);
        self.blends.sides.insert(at, (v?, left_out));
        v
    }

    fn worked_sides(
        &mut self,
        tree: &Tree<'a>,
        key: &'static str,
        reach: f32,
        skipped: &mut Vec<&'static str>,
    ) -> Option<Option<V>> {
        match tree {
            Tree::One(m) => {
                let by = if key == "displacement" { None } else { self.sunk_in(tree)? };
                self.under(by, |c| c.one(m, key, reach, skipped))
            }
            Tree::Mix(n, a, b) => {
                let (a, b) = (self.sides(a, key, reach, skipped)?, self.sides(b, key, reach, skipped)?);
                let (Some(a), Some(b)) = (a, b) else { return Some(a.or(b)) };
                let t = match self.input(n, "t") {
                    Some(t) => t,
                    None if self.full => return None,
                    None => {
                        skipped.push("t");
                        self.konst([0.5; 4])?
                    }
                };
                self.mix(t, a, b).map(Some)
            }
            Tree::Layer(_, top, base) if key == "displacement" && !self.any(top, key) => {
                self.sides(base, key, reach, skipped)
            }
            Tree::Layer(n, top, base) if key == "displacement" => {
                let (top, base) = (self.sides(top, key, reach, skipped)??, self.sides(base, key, reach, skipped)??);
                let cover = self.input(n, "cover")?;
                self.mix(cover, base, top).map(Some)
            }
            Tree::Layer(n, top, base) => {
                let hide = self.hides(n, top)?;
                let solid = self.value(hide).map(|v| v[0]);
                let depth = self.depth(n, top)?;
                let mut under = match solid {
                    Some(h) if h >= 1.0 && key != "transmission" => None,
                    _ => self.under(Some(depth), |c| c.sides(base, key, reach, skipped))?,
                };
                if key == "transmission" {
                    let (Some(clear), none) = (under, self.konst([0.0; 4])?) else { return Some(None) };
                    return self.mix(hide, clear, none).map(Some);
                }
                if let (Some(v), "baseColor") = (under, key) {
                    under = Some(self.dyed_under(top, base, v)?);
                }
                if solid.is_some_and(|h| h <= 0.0) {
                    return Some(under);
                }
                let over = self.sides(top, key, reach, skipped)?;
                let (Some(over), Some(under)) = (over, under) else { return Some(over.or(under)) };
                self.mix(hide, under, over).map(Some)
            }
        }
    }

    /// The color `v` of a layer's base with what its own colored coat takes, since the coat over it all is the top's.
    fn dyed_under(&mut self, top: &Tree<'a>, base: &Tree<'a>, v: V) -> Option<V> {
        if !self.covered(top) && !self.clear(top) {
            return Some(v);
        }
        let Some(s) = self.skin(base, &mut vec![])? else { return Some(v) };
        let one = self.konst([1.0; 4])?;
        let left = self.mix(s.weight, one, s.color)?;
        self.times(v, left)
    }

    pub(super) fn plus(&mut self, a: V, b: V) -> Option<V> {
        self.out(MATH, Some(a), Some(b), [0.0; 4])
    }

    /// `moved` with the bumps of the tree, as [`Sink::Moved`] has it for one material.
    fn over_bump(&mut self, tree: &Tree<'a>, moved: V) -> Option<V> {
        match self.blend(tree, "height", &mut vec![])? {
            Some(bump) => self.plus(moved, bump),
            None => Some(moved),
        }
    }

    fn times(&mut self, v: V, by: V) -> Option<V> {
        if self.value(by).is_some_and(|by| by == [1.0; 4]) {
            return Some(v);
        }
        if self.value(by).is_some_and(|by| by == [0.0; 4]) {
            return Some(by);
        }
        self.out(MATH, Some(v), Some(by), [2.0, 0.0, 0.0, 0.0])
    }

    /// The output node, its input and the amount of the older input that goes over `key`.
    fn older(&self, m: &Leaf<'a>, key: &str) -> Option<(&'a Node, &'static str, f32)> {
        let i = OLDER.iter().position(|o| o.3 == key)?;
        let (input, amount, ..) = OLDER[i];
        let o = m.older[i].filter(|o| self.source(o, input).is_some())?;
        Some((o, input, older_amount(o, amount)))
    }

    /// What one material gives for `key`.
    fn one(
        &mut self,
        m: &Leaf<'a>,
        key: &'static str,
        reach: f32,
        skipped: &mut Vec<&'static str>,
    ) -> Option<Option<V>> {
        let (p, f) = (m.node, m.fields);
        let has = match key {
            "tint" => self.has(m, "tintDepth"),
            _ => self.has(m, key),
        };
        if !has {
            return Some(match key {
                "tint" => Some(self.konst([1.0; 4])?),
                "height" | "displacement" => Some(self.konst([0.0; 4])?),
                "normal" => Some(self.out(FACING, None, None, [0.0; 4])?),
                _ => None,
            });
        }
        let own = match key {
            "baseColor" => linear(f.base_color),
            "tint" => linear(f.absorption_color),
            "coatColor" => linear(f.coat_color),
            "subsurfaceRadius" => {
                let [r, g, b] = f.subsurface_radius;
                [r, g, b, 1.0]
            }
            "height" | "normal" | "displacement" => [0.0; 4],
            _ => [principled_value(key, f); 4],
        };
        // An older input goes over the material's own value, not over what its node drives, as the plain compile has it.
        if let Some((o, input, amount)) = self.older(m, key) {
            match self.input(o, input) {
                Some(h) if key == "height" => return self.about_middle(h, amount).map(Some),
                Some(v) => {
                    let (amount, own) = (self.konst([amount; 4])?, self.konst(own)?);
                    return self.mix(amount, own, v).map(Some);
                }
                None if self.full => return None,
                None => skipped.push(input),
            }
        }
        let v = match self.source(p, if key == "height" { "normal" } else { key }) {
            None => None,
            Some(src) => {
                let glow = key == "emission" && self.fed(p, key).is_some_and(|f| f.1 == Socket::Color);
                let v = match key {
                    "height" => self.height(p, "normal", src),
                    "normal" => self.normal(p, "normal"),
                    "displacement" => self.moved(p),
                    _ if glow => self.fed(p, key).and_then(|f| self.given(src, f.0)),
                    _ => self.input(p, key),
                };
                if v.is_none() {
                    if self.full {
                        return None;
                    }
                    skipped.push(if key == "height" { "normal" } else { key });
                } else if glow {
                    return Some(v);
                }
                v
            }
        };
        let v = match (v, key) {
            (Some(v), "baseColor") if self.shows_through(p) => {
                let alpha = self.out(CHANNEL, Some(v), None, [0.0, 0.0, 0.0, 1.0])?;
                let own = self.konst(own)?;
                self.mix(alpha, own, v)?
            }
            (Some(v), _) => v,
            (None, "normal") => self.out(FACING, None, None, [0.0; 4])?,
            (None, _) => self.konst(own)?,
        };
        Some(Some(match key {
            "emission" => {
                if self.value(v).is_some_and(|v| v[0] == 0.0) {
                    return Some(Some(v));
                }
                let base = self.one(m, "baseColor", reach, &mut vec![])??;
                self.times(base, v)?
            }
            "subsurfaceRadius" => {
                let by = self.konst([f.subsurface_scale / reach; 4])?;
                self.times(v, by)?
            }
            _ => v,
        }))
    }

    /// Whether the base color is a picture, whose transparent parts keep the material's own.
    fn shows_through(&self, p: &Node) -> bool {
        self.source(p, "baseColor").is_some_and(|s| s.kind == "picture")
            && self.fed(p, "baseColor").is_some_and(|f| f.0 == "color")
    }

    /// The height in mm about its middle, so two sides meet level where the mask runs from one to the other.
    pub(super) fn height(&mut self, p: &'a Node, key: &str, src: &'a Node) -> Option<V> {
        let (h, mm) = if src.kind == "bump" {
            (self.input(src, "height")?, param(src, "strength") * param(src, "distance"))
        } else {
            (self.input(p, key)?, param_default("bump", "strength") * param_default("bump", "distance"))
        };
        self.about_middle(h, mm)
    }

    /// How many mm the surface of the Material node `p` moves out.
    pub(super) fn moved(&mut self, p: &'a Node) -> Option<V> {
        let src = self.source(p, "displacement")?;
        if src.kind != DISPLACEMENT {
            let h = self.input(p, "displacement")?;
            return self.about_middle(h, input_default(DISPLACEMENT, "strength"));
        }
        let (h, middle) = (self.input(src, "height")?, self.input(src, "middle")?);
        let strength = self.input(src, "strength")?;
        let h = self.out(MATH, Some(h), Some(middle), [1.0, 0.0, 0.0, 0.0])?;
        self.times(h, strength)
    }

    fn about_middle(&mut self, h: V, mm: f32) -> Option<V> {
        let middle = self.konst([-0.5; 4])?;
        let h = self.out(MATH, Some(h), Some(middle), [0.0; 4])?;
        let mm = self.konst([mm; 4])?;
        self.times(h, mm)
    }
}

fn sink_of(key: &str) -> (f32, [f32; 4]) {
    if let Some((_, op)) = DRAWN.iter().find(|d| d.0 == key) {
        return (*op, [1.0, 0.0, 0.0, 0.0]);
    }
    if key == "coatNormal" {
        return (OUT_PARAM, COAT_NORMAL);
    }
    if let Some(s) = PARAMS.iter().find(|s| s.key == key) {
        let slot = if key == "emission" { shader_mean::GLOW } else { s.slot };
        return (OUT_PARAM, [slot as f32, s.range.0, s.range.1, s.times]);
    }
    match key {
        "height" | "displacement" => (OUT_HEIGHT, [1.0, 1.0, 0.0, 0.0]),
        _ => (OUT_NORMAL, [1.0, 0.0, 0.0, 0.0]),
    }
}

/// Writes a blend that came out the same everywhere to the material's field, false when it has none for it.
fn set_field(f: &mut Finish, key: &str, v: [f32; 4]) -> bool {
    let x = v[0];
    match key {
        "baseColor" => f.base_color = srgb(v),
        "roughness" => f.roughness = x.clamp(0.0, 1.0),
        "metallic" => f.metallic = x.clamp(0.0, 1.0),
        "transmission" => f.transmission_weight = x.clamp(0.0, 1.0),
        "ior" => f.ior = x.clamp(1.0, 2.5),
        "dispersion" => f.dispersion = x.clamp(0.0, 10.0),
        "tintDepth" => f.absorption_distance = x,
        "tint" => f.absorption_color = srgb(v),
        "subsurface" => f.subsurface_weight = x.clamp(0.0, 1.0),
        "subsurfaceRadius" => f.subsurface_radius = [v[0], v[1], v[2]],
        "emission" if v[..3] == [0.0; 3] => f.emission_strength = 0.0,
        "coat" => f.coat_weight = x.clamp(0.0, 1.0),
        "coatRoughness" => f.coat_roughness = x.clamp(0.0, 1.0),
        "coatColor" => f.coat_color = srgb(v),
        "sheen" => f.sheen_weight = x.clamp(0.0, 1.0),
        "anisotropy" => f.anisotropy = x.clamp(0.0, 1.0),
        "anisotropyRotation" => f.anisotropy_rotation = x.clamp(0.0, 180.0),
        "diffuseRoughness" => f.diffuse_roughness = x.clamp(0.0, 1.0),
        "height" | "displacement" | "coatHeight" => {}
        _ => return false,
    }
    true
}
