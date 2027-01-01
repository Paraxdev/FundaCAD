//! The Principled node of a material and the pictures wired to it. A wire from a node with no counterpart here leaves
//! its input on the number the file keeps for it, and the node is listed.

use std::collections::{HashMap, HashSet};

use super::super::scene::{srgb, Material, Picture, Pictures};
use super::table::{File, Rec};
use super::{once, Left};

const MUTED: i64 = 512;
const ACTIVE_OUTPUT: i64 = 64;

/// The plain numbers: the names of the input over the versions, the document's field, the input that has to be more
/// than nothing for it to matter, and what the document counts it in.
const NUMBERS: [(&[&str], &str, &[&str], f64); 12] = [
    (&["Transmission Weight", "Transmission"], "transmissionWeight", &[], 1.0),
    (&["IOR"], "ior", &[], 1.0),
    (&["Coat Weight", "Clearcoat"], "clearcoat", &[], 1.0),
    (&["Coat Roughness", "Clearcoat Roughness"], "clearcoatRoughness", &["Coat Weight", "Clearcoat"], 1.0),
    (&["Coat IOR"], "clearcoatIor", &["Coat Weight"], 1.0),
    (&["Sheen Weight"], "sheen", &["Sheen Weight"], 1.0),
    (&["Sheen Roughness"], "sheenRoughness", &["Sheen Weight"], 1.0),
    (&["Subsurface Weight", "Subsurface"], "subsurfaceWeight", &["Subsurface Weight", "Subsurface"], 1.0),
    (&["Anisotropic"], "anisotropy", &["Anisotropic"], 1.0),
    (&["Anisotropic Rotation"], "anisotropyRotation", &["Anisotropic"], 360.0),
    (&["Thin Film Thickness"], "iridescenceThickness", &["Thin Film Thickness"], 1.0),
    (&["Thin Film IOR"], "iridescenceIor", &["Thin Film Thickness"], 1.0),
];

struct Nodes<'a, 'p, 's> {
    /// The node and output each linked input takes its value from.
    from: HashMap<usize, (Rec<'a>, String)>,
    pictures: &'p mut Pictures<'s>,
    left: &'p mut Left,
    /// Image nodes whose picture did not come along, which has a note of its own.
    lost: HashSet<usize>,
    row: Material,
    coordinates: Option<String>,
}

fn label(node: Rec<'_>) -> String {
    let id = node.text("idname");
    let id = id.strip_prefix("ShaderNode").unwrap_or(&id);
    let (id, end) = match id.strip_prefix("Tex") {
        Some(rest) if rest.starts_with(char::is_uppercase) && rest != "Coord" => (rest, " Texture"),
        _ => (id, ""),
    };
    let mut out = String::new();
    let mut lower = false;
    for c in id.chars() {
        if c.is_uppercase() && lower {
            out.push(' ');
        }
        lower = c.is_lowercase();
        out.push(c);
    }
    out + end
}

fn is(node: Rec<'_>, id: &str) -> bool {
    node.text("idname") == id
}

/// The material and the name of the texture coordinates its pictures lie by, when it asks for certain ones.
pub fn read(file: &File, m: Rec<'_>, pictures: &mut Pictures<'_>, left: &mut Left) -> (Material, Option<String>) {
    let tree = m.to("nodetree", "bNodeTree").filter(|_| file.version >= 500 || m.int("use_nodes") != 0);
    let nodes = tree.map_or_else(Vec::new, |t| t.list("nodes", "bNode"));
    let mut from = HashMap::new();
    for l in tree.map_or_else(Vec::new, |t| t.list("links", "bNodeLink")) {
        let ends = (l.to("tosock", "bNodeSocket"), l.to("fromnode", "bNode"), l.to("fromsock", "bNodeSocket"));
        if let (Some(to), Some(node), Some(out)) = ends {
            from.insert(to.id(), (node, out.text("identifier")));
        }
    }
    let name = super::super::clean(&m.title());
    let row = Material { name, ..Material::default() };
    let mut n = Nodes { from, pictures, left, lost: HashSet::new(), row, coordinates: None };
    let output = |active: bool| {
        nodes.iter().find(|o| is(**o, "ShaderNodeOutputMaterial") && (!active || o.int("flag") & ACTIVE_OUTPUT != 0))
    };
    let surface = output(true).or(output(false)).and_then(|o| n.source(n.input(*o, &["Surface"])?));
    let principled = match surface {
        Some((node, _)) if is(node, "ShaderNodeBsdfPrincipled") => Some(node),
        Some((node, _)) => {
            once(&mut n.left.nodes, label(node));
            nodes.iter().copied().find(|o| is(*o, "ShaderNodeBsdfPrincipled"))
        }
        None => None,
    };
    match principled {
        Some(p) => n.principled(p),
        None => {
            let c = ["r", "g", "b"].map(|k| m.num(k).filter(|v| v.is_finite()).unwrap_or(0.8));
            n.row.color(c.map(srgb));
            n.row.set("metalness", m.num("metallic").unwrap_or(0.0));
            n.row.set("roughness", m.num("roughness").unwrap_or(0.5));
        }
    }
    (n.row, n.coordinates)
}

impl<'a> Nodes<'a, '_, '_> {
    fn input(&self, node: Rec<'a>, names: &[&str]) -> Option<Rec<'a>> {
        let all = node.list("inputs", "bNodeSocket");
        names.iter().find_map(|n| all.iter().copied().find(|s| s.text("identifier") == *n))
    }

    /// Where a linked input takes its value from, through the bends of the wire.
    fn source(&self, input: Rec<'a>) -> Option<(Rec<'a>, String)> {
        let mut at = input;
        for _ in 0..64 {
            let (node, out) = self.from.get(&at.id())?;
            if !is(*node, "NodeReroute") {
                return (node.int("flag") & MUTED == 0).then(|| (*node, out.clone()));
            }
            at = node.list("inputs", "bNodeSocket").first().copied()?;
        }
        None
    }

    fn unsupported(&mut self, node: Rec<'a>) {
        once(&mut self.left.nodes, label(node));
    }

    fn held(&self, socket: Rec<'a>) -> Option<[f64; 4]> {
        let v = socket.anything(socket.pointer("default_value"))?;
        let one = || v.nums::<1>("value").map(|[v]| [v; 4]);
        v.nums::<4>("value").or_else(|| v.nums::<3>("value").map(|[a, b, c]| [a, b, c, 1.0])).or_else(one)
    }

    /// The number or color of an input: its own, or the one a Value or Color node holds.
    fn value(&mut self, node: Rec<'a>, names: &[&str]) -> Option<[f64; 4]> {
        let input = self.input(node, names)?;
        if let Some((from, _)) = self.source(input) {
            if is(from, "ShaderNodeValue") || is(from, "ShaderNodeRGB") {
                let out = from.list("outputs", "bNodeSocket").first().copied()?;
                return self.held(out);
            }
            if !self.lost.contains(&from.id()) {
                self.unsupported(from);
            }
        }
        self.held(input)
    }

    fn number(&mut self, node: Rec<'a>, names: &[&str], plain: f64) -> f64 {
        self.value(node, names).map_or(plain, |v| v[0])
    }

    /// The image node an input shows as it is, and which channel of it.
    fn image(&self, node: Rec<'a>, names: &[&str]) -> Option<(Rec<'a>, char)> {
        let (from, out) = self.source(self.input(node, names)?)?;
        if is(from, "ShaderNodeTexImage") {
            return Some((from, if out == "Alpha" { 'a' } else { 'c' }));
        }
        let channels = is(from, "ShaderNodeSeparateRGB")
            || is(from, "ShaderNodeSeparateColor")
                && from.to("storage", "NodeCombSepColor").is_none_or(|s| s.int("mode") == 0);
        if !channels {
            return None;
        }
        let (image, out_of) = self.source(self.input(from, &["Color", "Image"])?)?;
        let channel = match out.as_str() {
            "Red" | "R" => 'r',
            "Green" | "G" => 'g',
            "Blue" | "B" => 'b',
            _ => return None,
        };
        (is(image, "ShaderNodeTexImage") && out_of == "Color").then_some((image, channel))
    }

    fn principled(&mut self, p: Rec<'a>) {
        if let Some(pic) = self.shown(p, &["Base Color"], "baseColor") {
            self.row.color([255; 3]);
            self.row.pictures.push(pic);
        } else {
            let c = self.value(p, &["Base Color"]).unwrap_or([0.8, 0.8, 0.8, 1.0]);
            self.row.color([c[0], c[1], c[2]].map(srgb));
        }
        self.surface(p);
        for (names, key, needs, unit) in NUMBERS {
            let shown = needs.is_empty()
                || self
                    .input(p, needs)
                    .is_some_and(|s| self.source(s).is_some() || self.held(s).is_some_and(|v| v[0] != 0.0));
            if shown && self.input(p, names).is_some() {
                let v = self.number(p, names, 0.0) * unit;
                self.row.set(key, if key == "anisotropyRotation" { v.rem_euclid(180.0) } else { v });
            }
        }
        if self.image(p, &["Alpha"]).is_some() {
            self.left.cut_out = true;
        } else {
            let alpha = self.number(p, &["Alpha"], 1.0);
            if alpha < 1.0 {
                self.row.set("opacity", alpha.max(0.0));
            }
        }
        self.relief(p);
        // Strength 1 lit nothing before 2.9, the color was black then.
        let strength = self.number(p, &["Emission Strength"], 1.0);
        let light = &["Emission Color", "Emission"];
        if strength > 0.0 {
            if let Some(pic) = self.shown(p, light, "emission") {
                self.row.glow([1.0; 3], strength);
                self.row.pictures.push(pic);
            } else {
                let c = self.value(p, light).unwrap_or([0.0; 4]);
                self.row.glow([c[0], c[1], c[2]], strength);
            }
        }
    }

    /// The picture whose color an input shows.
    fn shown(&mut self, node: Rec<'a>, names: &[&str], slot: &'static str) -> Option<Picture> {
        let (image, _) = self.image(node, names).filter(|(_, channel)| *channel == 'c')?;
        let picture = self.picture(image, slot);
        if picture.is_none() {
            self.lost.insert(image.id());
        }
        picture
    }

    fn surface(&mut self, p: Rec<'a>) {
        let (rough, metal) = (self.image(p, &["Roughness"]), self.image(p, &["Metallic"]));
        let still =
            |n: &mut Self, name: &str| n.input(p, &[name]).filter(|s| n.source(*s).is_none()).and_then(|s| n.held(s));
        let both = match (rough, metal) {
            (Some((a, 'g')), Some((b, 'b'))) if a.id() == b.id() => Some(a),
            (Some((a, 'g')), None) if still(self, "Metallic").is_some_and(|v| v[0] == 0.0) => Some(a),
            _ => None,
        };
        if let Some(pic) = both.and_then(|image| self.picture(image, "metalRough")) {
            self.row.set("roughness", 1.0);
            self.row.set("metalness", if metal.is_some() { 1.0 } else { 0.0 });
            self.row.pictures.push(pic);
            return;
        }
        for (name, key, slot, plain) in
            [("Metallic", "metalness", "metallic", 0.0), ("Roughness", "roughness", "roughness", 0.5)]
        {
            if let Some(pic) = self.shown(p, &[name], slot) {
                self.row.set(key, 1.0);
                self.row.pictures.push(pic);
            } else {
                let v = self.number(p, &[name], plain);
                self.row.set(key, v);
            }
        }
    }

    fn relief(&mut self, p: Rec<'a>) {
        let Some((node, _)) = self.input(p, &["Normal"]).and_then(|s| self.source(s)) else { return };
        // The bump node keeps its Invert switch there.
        let (names, slot) = if is(node, "ShaderNodeBump") && node.int("custom1") == 0 {
            (["Height"], "bump")
        } else if is(node, "ShaderNodeNormalMap")
            && node.to("storage", "NodeShaderNormalMap").is_none_or(|s| s.int("space") == 0)
        {
            (["Color"], "normal")
        } else {
            return self.unsupported(node);
        };
        match self.shown(node, &names, slot) {
            Some(mut pic) => {
                pic.strength = self.number(node, &["Strength"], 1.0);
                self.row.pictures.push(pic);
            }
            None if self.image(node, &names).is_none() => self.unsupported(node),
            None => {}
        }
    }

    fn picture(&mut self, node: Rec<'a>, slot: &'static str) -> Option<Picture> {
        let image = node.to("id", "Image")?;
        let title = image.title();
        let packed =
            image.list("packedfiles", "ImagePackedFile").first().and_then(|p| p.to("packedfile", "PackedFile"));
        let packed = packed.or_else(|| image.to("packedfile", "PackedFile"));
        let path = image.text("name");
        let hash = match packed {
            Some(p) => self.pictures.inside(&format!("#{}", image.id()), &title, || {
                let size = usize::try_from(p.int("size")).ok()?;
                p.bytes(p.pointer("data"))?.get(..size).map(<[u8]>::to_vec)
            }),
            None if path.is_empty() => {
                self.pictures.lose(&title);
                None
            }
            None => self.pictures.named(path.strip_prefix("//").unwrap_or(&path)),
        }?;
        let mut out = Picture::new(slot, hash, super::super::clean(&title));
        if let Some(s) = node.to("storage", "NodeTexImage") {
            out.repeat = match s.int("extension") {
                0 => "tile",
                3 => "mirror",
                _ => "once",
            };
            if s.int("projection") != 0 {
                self.unsupported(node);
            }
        }
        self.place(node, &mut out);
        Some(out)
    }

    fn place(&mut self, node: Rec<'a>, out: &mut Picture) {
        let Some((mut from, mut socket)) = self.input(node, &["Vector"]).and_then(|s| self.source(s)) else { return };
        if is(from, "ShaderNodeMapping") {
            let wired = ["Location", "Rotation", "Scale"]
                .iter()
                .any(|k| self.input(from, &[k]).is_none_or(|s| self.source(s).is_some()));
            let turn = self.value(from, &["Rotation"]).unwrap_or([0.0; 4]);
            // 0 is a point and 2 a direction, which has no place.
            let kind = from.int("custom1");
            if wired || !matches!(kind, 0 | 2) || turn[0] != 0.0 || turn[1] != 0.0 {
                self.unsupported(from);
            } else {
                let at = self.value(from, &["Location"]).filter(|_| kind == 0).unwrap_or([0.0; 4]);
                let size = self.value(from, &["Scale"]).unwrap_or([1.0; 4]);
                // Coordinates count up from the bottom there and down from the top here.
                out.scale = [size[0], size[1]];
                out.turn = turn[2];
                out.offset = [at[0] - turn[2].sin() * size[1], 1.0 - at[1] - turn[2].cos() * size[1]];
            }
            match self.input(from, &["Vector"]).and_then(|s| self.source(s)) {
                Some(next) => (from, socket) = next,
                None => return,
            }
        }
        if is(from, "ShaderNodeUVMap") {
            let name = from.to("storage", "NodeShaderUVMap").map(|s| s.text("uv_map")).filter(|n| !n.is_empty());
            if self.coordinates.is_some() && self.coordinates != name {
                self.unsupported(from);
            } else {
                self.coordinates = name;
            }
        } else if !(is(from, "ShaderNodeTexCoord") && socket == "UV") {
            self.unsupported(from);
        }
    }
}
