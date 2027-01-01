//! Render material edits on the document map, made the way the Render workspace makes them (src/document/store.ts
//! addMaterial, updateMaterial, removeMaterials, setBodiesMaterial and setFacesMaterial).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use fundacad_core::material_library as built_in;
use fundacad_osl::{Given, Kind, Script, STARTER};
use serde_json::{json, Map, Value};

use crate::materials::{self, Field, FIELDS, KNOWN_KEYS, NODE_TYPES, SURFACE_KINDS};
use crate::mesh::MeshBody;
use crate::model::{Doc, DocumentError};
use crate::render::{BodyPaint, Rgb};

pub type Material = Map<String, Value>;

/// The colour addMaterial gives a material made without one.
const NEW_COLOR: &str = "#9aa7b4";

fn err<T>(message: impl Into<String>) -> Result<T, DocumentError> {
    Err(DocumentError(message.into()))
}

fn own(doc: &Doc) -> Vec<Material> {
    let rows = doc.get("materials").and_then(Value::as_array);
    rows.into_iter().flatten().enumerate().filter_map(|(i, m)| materials::normalize_material(m, i)).collect()
}

fn shipped() -> Vec<Material> {
    built_in::shipped().iter().filter_map(|m| m.as_object().cloned()).collect()
}

/// As the app reads it: a missing or empty library is the shipped one, and the set of an earlier release gives way to it.
pub fn library(doc: &Doc) -> Vec<Material> {
    let mut seen = Doc::new();
    for key in [built_in::SET_KEY, "bodyMaterial", "faceMaterials"] {
        if let Some(v) = doc.get(key) {
            seen.insert(key.into(), v.clone());
        }
    }
    seen.insert("materials".into(), own(doc).into_iter().map(Value::Object).collect());
    built_in::of(Some(&seen)).into_iter().filter_map(|m| m.as_object().cloned()).collect()
}

fn texts<'a>(doc: &'a Doc, key: &str) -> impl Iterator<Item = (&'a String, &'a str)> {
    doc.get(key).and_then(Value::as_object).into_iter().flatten().filter_map(|(k, v)| Some((k, v.as_str()?)))
}

/// The library is saved once it differs from the shipped one or anything wears a material.
fn write_library(doc: &mut Doc, lib: Vec<Material>) {
    let rows: Vec<Value> = lib.into_iter().map(Value::Object).collect();
    let worn = texts(doc, "bodyMaterial").next().is_some() || texts(doc, "faceMaterials").next().is_some();
    if worn || rows != built_in::shipped() {
        doc.insert("materials".into(), Value::Array(rows));
        doc.insert(built_in::SET_KEY.into(), json!(built_in::SET));
    } else {
        doc.remove("materials");
        doc.remove(built_in::SET_KEY);
    }
}

/// An overlay map is only saved when it holds something.
fn edit_map(doc: &mut Doc, key: &str, edit: impl FnOnce(&mut Map<String, Value>)) {
    let mut map = doc.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    edit(&mut map);
    if map.is_empty() {
        doc.remove(key);
    } else {
        doc.insert(key.into(), Value::Object(map));
    }
}

pub fn face_key(body: &str, face: u64) -> String {
    format!("{body}#{face}")
}

/// parseFaceKey: a key it cannot read is skipped, as the app skips it.
pub fn parse_face_key(key: &str) -> Option<(&str, u64)> {
    let (body, tail) = key.rsplit_once('#')?;
    if body.is_empty() || tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    tail.parse::<u64>().ok().filter(|f| *f <= 9_007_199_254_740_991).map(|f| (body, f))
}

#[derive(Debug, Default, PartialEq)]
pub struct Uses {
    pub bodies: Vec<String>,
    pub faces: Vec<(String, u64)>,
}

/// Material id to what wears it, in saved order.
pub fn uses(doc: &Doc) -> BTreeMap<String, Uses> {
    let mut out: BTreeMap<String, Uses> = BTreeMap::new();
    for (body, id) in texts(doc, "bodyMaterial") {
        out.entry(id.into()).or_default().bodies.push(body.clone());
    }
    for (key, id) in texts(doc, "faceMaterials") {
        if let Some((body, face)) = parse_face_key(key) {
            out.entry(id.into()).or_default().faces.push((body.into(), face));
        }
    }
    out
}

fn wearers(u: &Uses) -> String {
    let mut bits = vec![];
    if !u.bodies.is_empty() {
        bits.push(format!("bodies {}", u.bodies.join(", ")));
    }
    if !u.faces.is_empty() {
        let faces: Vec<String> = u.faces.iter().map(|(b, f)| format!("{b} F{f}")).collect();
        bits.push(format!("faces {}", faces.join(", ")));
    }
    bits.join("; ")
}

fn text_of<'a>(m: &'a Material, key: &str) -> &'a str {
    m.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The ids of `rows`, one line per group.
fn by_group<'a>(rows: impl Iterator<Item = &'a Material>) -> Vec<String> {
    let mut groups: Vec<(&str, Vec<&str>)> = vec![];
    for m in rows {
        let (group, id) = (text_of(m, "group"), text_of(m, "id"));
        match groups.iter_mut().find(|g| g.0 == group) {
            Some(g) => g.1.push(id),
            None => groups.push((group, vec![id])),
        }
    }
    groups.into_iter().map(|(g, ids)| format!("{g}: {}", ids.join(", "))).collect()
}

/// What the document holds in full. A shipped material nothing wears is named only, unless `ids` asks for it.
pub fn list(doc: &Doc, ids: &[String]) -> Result<String, DocumentError> {
    let lib = library(doc);
    let worn = uses(doc);
    let set = shipped();
    let line = |m: &Material| {
        let mut line = serde_json::to_string(m).unwrap_or_default();
        if let Some(u) = worn.get(text_of(m, "id")) {
            line.push_str(&format!(" worn by {}", wearers(u)));
        }
        line
    };
    if !ids.is_empty() {
        let mut lines = vec![];
        for id in ids {
            let held = lib.iter().chain(&set).find(|m| m["id"] == id.as_str());
            let Some(m) = held else {
                return err(format!("No material `{id}`. material_list without ids shows them."));
            };
            lines.push(line(m));
        }
        lines.push("A field that is not shown is at its default.".into());
        return Ok(lines.join("\n"));
    }
    let named = |m: &&Material| !worn.contains_key(text_of(m, "id")) && set.contains(m);
    let full: Vec<&Material> = lib.iter().filter(|m| !named(m)).collect();
    let mut lines = vec![];
    if own(doc).is_empty() {
        lines.push("This document has no materials of its own yet.".to_string());
    }
    if !full.is_empty() {
        lines.push(format!("{} render materials worn or made in this document:", full.len()));
        lines.extend(full.into_iter().map(line));
        lines.push("A field that is not shown is at its default.".into());
    }
    let known: HashSet<&str> = lib.iter().map(|m| text_of(m, "id")).collect();
    for (id, u) in worn.iter().filter(|(id, _)| !known.contains(id.as_str())) {
        lines.push(format!("{id} is not in the library, so {} show the default gray.", wearers(u)));
    }
    let ready: Vec<&Material> = lib.iter().filter(named).collect();
    if !ready.is_empty() {
        lines.push(format!("{} shipped materials, ready to assign, by group (`ids` shows their fields):", ready.len()));
        lines.extend(by_group(ready.into_iter()));
    }
    let gone: Vec<&Material> = set.iter().filter(|m| !known.contains(text_of(m, "id"))).collect();
    if !gone.is_empty() {
        lines.push("Shipped materials not in this document, to copy with `from`:".into());
        lines.extend(by_group(gone.into_iter()));
    }
    Ok(lines.join("\n"))
}

fn field_of(key: &str) -> Option<Field> {
    FIELDS.into_iter().find(|f| match f {
        Field::Num { key: k, .. } | Field::Hex(k) => *k == key,
    })
}

/// Refuses what the app would silently drop, so a typo is not lost. Returns the notes for clamped numbers.
fn check(key: &str, v: &Value) -> Result<Option<String>, DocumentError> {
    if v.is_null() {
        return match key {
            "name" | "color" => err(format!("`{key}` cannot be cleared, every material has one.")),
            _ => Ok(None),
        };
    }
    match (key, field_of(key)) {
        ("group", _) => match v.as_str().map(str::trim) {
            Some(s) if !s.is_empty() => Ok(None),
            _ => err("`group` must be some text, or null for none."),
        },
        ("name", _) => match v.as_str().map(str::trim) {
            Some(s) if !s.is_empty() => Ok(None),
            _ => err("`name` must be some text."),
        },
        ("color", _) | (_, Some(Field::Hex(_))) => match materials::as_hex(v) {
            Some(_) => Ok(None),
            None => err(format!("`{key}` must be a color like \"#a51321\", got {v}.")),
        },
        (_, Some(Field::Num { lo, hi, .. })) => match v.as_f64().filter(|x| x.is_finite()) {
            Some(x) if x < lo || x > hi => Ok(Some(format!(
                "{key} {x} is outside {} to {}, so it is {}.",
                materials::num(lo),
                materials::num(hi),
                materials::num(x.clamp(lo, hi))
            ))),
            Some(_) => Ok(None),
            None => err(format!("`{key}` takes a number from {} to {}.", materials::num(lo), materials::num(hi))),
        },
        _ if materials::FLAGS.iter().any(|f| f.0 == key) => match v.is_boolean() {
            true => Ok(None),
            false => err(format!("`{key}` is true or false.")),
        },
        (materials::REACH_KEY, _) => match materials::normalize_reach(v) {
            Some(r) => {
                let far = |v: &Value| v.as_array().map(|l| l.iter().map(Value::as_f64).collect::<Vec<_>>());
                Ok((far(&r) != far(v)).then(|| format!("{key} was held to {r}.")))
            }
            None => err(format!("`{key}` takes three numbers above 0, red, green and blue.")),
        },
        ("surface", _) => match materials::normalize_surface(v) {
            Some(s) if &s == v => Ok(None),
            Some(s) => Ok(Some(format!("The surface was repaired to {s}."))),
            None => err(format!(
                "`surface` needs a `kind` ({}), a `scale` above 0 and an `amount` from 0 to 1.",
                SURFACE_KINDS.join(", ")
            )),
        },
        ("surfaceGraph", _) => match materials::normalize_graph(v) {
            Some(g) => match graph_fault(&g) {
                Some(why) => err(format!("`surfaceGraph` is refused: {why}.")),
                None => {
                    let notes: Vec<String> =
                        dropped_nodes(v, &g).into_iter().chain(unused_params(&g)).chain(undrawn_scripts(&g)).collect();
                    Ok((!notes.is_empty()).then(|| notes.join(" ")))
                }
            },
            None => err(format!(
                "`surfaceGraph` needs `nodes` and an `output` naming one of them. Node types: {}.",
                NODE_TYPES.join(", ")
            )),
        },
        _ => Ok(None),
    }
}

/// What each port takes: a number, a color, a vector, a normal (from bump), a displacement or a shader
/// (from principled or another material).
fn port_takes(kind: &str, port: &str) -> Option<&'static str> {
    Some(match (kind, port) {
        ("reroute", "in") => "all",
        ("output", "color")
        | ("principled", "baseColor" | "tint" | "subsurfaceRadius" | "coatColor")
        | ("surface", "baseColor") => "color",
        ("output", "surface") | ("mixmaterials", "a" | "b") | ("layer", "top" | "base") => "shader",
        ("principled", "normal" | "coatNormal") | ("surface", "normal") => "normal",
        ("principled", "displacement") => "displacement",
        (
            "noise" | "voronoi" | "wave" | "scratches" | "brushed" | "picture" | "mapping" | "brick" | "tiles"
            | "checker" | "dots" | "fade" | "wood" | "solidwood" | "strands" | "marble" | "whitenoise" | "flakes"
            | "weave" | "chips",
            "position",
        )
        | ("split", "vector")
        | ("vectormath", "a" | "b") => "vector",
        ("switch", "i1" | "i2" | "i3" | "i4" | "i5" | "i6")
        | ("blend", "a" | "b")
        | ("invert" | "huesat" | "brightness" | "gamma" | "curve", "color") => "any",
        ("combine", "x" | "y" | "z") | ("vectormath", "t" | "angle") | ("switch", "pick") | ("noise", "w") => "number",
        ("output", "roughness" | "bump")
        | ("ramp" | "colorramp", "t")
        | ("mix", "a" | "b" | "t")
        | ("mixmaterials", "t")
        | ("layer", "cover" | "depth")
        | (
            "surface",
            "metallic" | "roughness" | "anisotropy" | "anisotropyRotation" | "transmission" | "ior" | "emission",
        )
        | ("math", "a" | "b" | "tolerance" | "soft" | "low")
        | ("remap", "value" | "fromMin" | "fromMax" | "toMin" | "toMax")
        | ("blend" | "invert", "t")
        | ("huesat", "hue" | "saturation" | "value")
        | ("brightness", "brightness" | "contrast")
        | ("gamma", "gamma")
        | ("bump", "height")
        | ("displacement", "height" | "strength" | "middle")
        | ("edge", "breakup")
        | (
            "principled",
            "metallic" | "roughness" | "ior" | "transmission" | "dispersion" | "tintDepth" | "subsurface" | "emission"
            | "coat" | "coatRoughness" | "coatThickness" | "film" | "filmIor" | "sheen" | "anisotropy"
            | "anisotropyRotation" | "diffuseRoughness",
        ) => "number",
        _ => return None,
    })
}

fn script_of(node: &Value) -> Result<Script, fundacad_osl::Error> {
    Script::read(node["params"]["code"].as_str().unwrap_or(STARTER))
}

fn script_gives(kind: Kind) -> &'static str {
    match kind {
        Kind::Color => "color",
        Kind::Point | Kind::Vector => "vector",
        Kind::Float | Kind::Int | Kind::Bool => "number",
    }
}

/// The inputs of a script by the names the app gives them, each with what it takes.
fn script_inputs(s: &Script) -> impl Iterator<Item = (String, Kind)> + '_ {
    s.keys(&["code", "unit"], &["Color"]).into_iter().zip(s.inputs.iter().map(|i| i.kind))
}

/// Why a Script node cannot be drawn as it is written.
fn script_fault(id: &str, node: &Value) -> Option<String> {
    let params = &node["params"];
    if params.get("code").is_some_and(|c| !c.is_string()) {
        return Some(format!("{id} needs code, the text of a script"));
    }
    if params.get("unit").is_some_and(|u| !u.as_f64().is_some_and(|u| (0.1..=1000.0).contains(&u))) {
        return Some(format!("{id} takes unit as a number of mm from 0.1 to 1000"));
    }
    let s = match script_of(node) {
        Ok(s) => s,
        Err(e) => return Some(format!("the script of {id} does not read, {e}")),
    };
    let inputs: Vec<_> = script_inputs(&s).collect();
    inputs.iter().find_map(|(k, kind)| {
        let key = param_name(k, *kind)?;
        let v = params.get(&key)?;
        match kind {
            Kind::Color if materials::as_hex(v).is_none() => {
                Some(format!("{id} needs {key} as a color like \"#a51321\""))
            }
            Kind::Float | Kind::Int | Kind::Bool if !v.is_number() => {
                Some(format!("{id} takes {key} as a number, 1 or 0 for a check box"))
            }
            _ => None,
        }
    })
}

/// The params of Script nodes their scripts have no input for, which may be left from an earlier script.
fn unused_params(graph: &Value) -> Option<String> {
    let nodes = graph["nodes"].as_array().into_iter().flatten().filter(|n| n["type"] == "script");
    let said = nodes.filter_map(|n| {
        let s = script_of(n).ok()?;
        let takes: Vec<String> = script_inputs(&s).filter_map(|(k, kind)| param_name(&k, kind)).collect();
        let params = n["params"].as_object()?;
        let left = params.keys().filter(|k| !["code", "unit"].contains(&k.as_str()) && !takes.contains(k));
        let left: Vec<&str> = left.map(String::as_str).collect();
        let id = n["id"].as_str().unwrap_or_default();
        (!left.is_empty())
            .then(|| format!("The script of {id} has no {} to set, it has: {}.", left.join(", "), takes.join(", ")))
    });
    let said: Vec<String> = said.collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// The Script nodes that read but are not drawn with what goes into them, as a loop that runs for a varying number.
fn undrawn_scripts(graph: &Value) -> Option<String> {
    let nodes = graph["nodes"].as_array().into_iter().flatten().filter(|n| n["type"] == "script");
    let said = nodes.filter_map(|n| {
        let s = script_of(n).ok()?;
        let given: Vec<Given> = script_inputs(&s).map(|(k, kind)| given(n, &k, kind)).collect();
        let of = |name: &str| s.inputs.iter().position(|i| i.name == name).map_or(Given::Default, |i| given[i]);
        let e = s.flat(&of).err()?;
        Some(format!("The script of {} is not drawn as it is wired, {e}.", n["id"].as_str().unwrap_or_default()))
    });
    let said: Vec<String> = said.collect();
    (!said.is_empty()).then(|| said.join(" "))
}

fn given(node: &Value, key: &str, kind: Kind) -> Given {
    if node["in"].get(key).is_some() {
        return Given::Wired;
    }
    let held = param_name(key, kind).and_then(|p| node["params"].get(&p));
    match held.and_then(Value::as_f64) {
        Some(v) if matches!(kind, Kind::Int | Kind::Bool) => Given::Known([v.round() as f32; 3]),
        Some(v) if kind == Kind::Float => Given::Known([v as f32; 3]),
        _ => Given::Default,
    }
}

/// The param an unwired input is set by, None for one only a wire sets.
fn param_name(key: &str, kind: Kind) -> Option<String> {
    match kind {
        Kind::Color => Some(format!("{key}Color")),
        Kind::Point | Kind::Vector => None,
        Kind::Float | Kind::Int | Kind::Bool => Some(key.into()),
    }
}

/// What the input `port` of a Script node takes, None for a check box, which no wire goes into.
fn script_takes(node: &Value, port: &str) -> Option<&'static str> {
    let s = script_of(node).ok()?;
    let kind = script_inputs(&s).find(|(k, _)| k == port)?.1;
    (kind != Kind::Bool).then(|| script_gives(kind))
}

/// What the output a wire names gives, `output` None for the first. None when the node has no such output.
fn node_gives(node: &Value, output: Option<&str>) -> Option<&'static str> {
    let kind = node["type"].as_str().unwrap_or_default();
    if kind == "picture" {
        return match output {
            None | Some("color") => Some("color"),
            Some("value" | "alpha") => Some("number"),
            Some("normal") if node["params"]["use"] == "asNormal" => Some("vector"),
            Some(_) => None,
        };
    }
    if kind == "script" {
        let s = script_of(node).ok()?;
        let of = output.map_or(s.outputs.first(), |name| s.outputs.iter().find(|o| o.name == name));
        return of.map(|o| script_gives(o.kind));
    }
    let named = |first: &str, outputs: &[&str]| output.is_none_or(|o| o == first || outputs.contains(&o));
    match kind {
        "position" => return named("world", &["body", "box", "camera", "window"]).then_some("vector"),
        "direction" => return named("facing", &["view", "reflection"]).then_some("vector"),
        "camera" if output == Some("direction") => return Some("vector"),
        "camera" => return named("distance", &["depth"]).then_some("number"),
        "near" if output == Some("toward") => return Some("vector"),
        "near" => return named("close", &["distance"]).then_some("number"),
        "projection" => return named("vector", &[]).then_some("vector"),
        "bodyrandom" if matches!(output, Some("center" | "size")) => return Some("vector"),
        "bodyrandom" => return named("random", &[]).then_some("number"),
        "split" => return named("x", &["y", "z"]).then_some("number"),
        "brick" | "tiles" if matches!(output, Some("value" | "random" | "joint")) => return Some("number"),
        "solidwood" if output.is_some_and(|o| WOOD_NUMBERS.contains(&o)) => return Some("number"),
        "strands" => return named("random", &["height", "fiber", "joint"]).then_some("number"),
        "checker" | "wood" | "marble" if output == Some("value") => return Some("number"),
        "voronoi" | "dots" if output == Some("random") => return Some("number"),
        "flakes" | "weave" | "chips" if output == Some("normal") => return Some("vector"),
        "flakes" if output == Some("unseen") => return Some("number"),
        "weave" if output == Some("warp") => return Some("number"),
        "chips" if output == Some("cover") => return Some("number"),
        "weave" | "chips" if matches!(output, Some("value" | "turn" | "random" | "unseen")) => return Some("number"),
        "whitenoise" | "combine" if output == Some("color") => return Some("color"),
        _ => {}
    }
    let set = |key: &str| node["params"][key].as_str().unwrap_or_default();
    let first = match kind {
        "ramp" | "colorramp" | "rgb" | "blend" | "invert" | "huesat" | "brightness" | "gamma" | "curve" | "brick"
        | "tiles" | "checker" | "wood" | "solidwood" | "marble" | "weave" | "chips" => "color",
        "principled" | "mixmaterials" | "librarymaterial" | "layer" | "surface" => "shader",
        "bump" => "normal",
        "displacement" => "displacement",
        "vectormath" if ["dot", "length", "distance"].contains(&set("op")) => "number",
        "mapping" | "combine" | "vectormath" => "vector",
        "switch" => match set("kind") {
            "asColor" => "color",
            "asVector" => "vector",
            _ => "number",
        },
        _ => "number",
    };
    output.is_none().then_some(first)
}

/// What comes out of a line of reroutes, `carries` where nothing goes in.
fn reroute_gives(node: &Value, by_id: &BTreeMap<&str, &Value>) -> Option<&'static str> {
    let mut node = node;
    for _ in 0..=by_id.len() {
        let Some(from) = node["in"]["in"].as_str() else {
            return Some(match node["params"]["carries"].as_str() {
                Some("asColor") => "color",
                Some("asVector") => "vector",
                Some("asNormal") => "normal",
                Some("asHeight") => "displacement",
                Some("asShader") => "shader",
                _ => "number",
            });
        };
        let (source, output) = wire(by_id, from)?;
        if source["type"] != "reroute" {
            return node_gives(source, output);
        }
        node = source;
    }
    None
}

/// The node a wire comes from and the output it names, `id` or `id:output`. An id that holds a colon wins.
fn wire<'a>(by_id: &BTreeMap<&str, &'a Value>, from: &'a str) -> Option<(&'a Value, Option<&'a str>)> {
    if let Some(n) = by_id.get(from) {
        return Some((n, None));
    }
    let (id, output) = from.rsplit_once(':')?;
    by_id.get(id).map(|n| (*n, Some(output)))
}

/// The choices a picture node takes, the first being what it does when left out.
const PICTURE_CHOICES: [(&str, &[&str]); 5] = [
    ("use", &["asColor", "asData", "asNormal"]),
    ("projection", &["box", "flat", "cylinder", "sphere"]),
    ("axis", AXES),
    ("repeat", &["tile", "mirror", "once"]),
    ("pixels", &["smooth", "sharp"]),
];

const CLAMPS: &[&str] = &["unclamped", "clamped"];

const AXES: &[&str] = &["alongZ", "alongX", "alongY"];

/// What Solid wood gives beside its color.
const WOOD_NUMBERS: [&str; 8] = ["value", "pores", "rays", "fiber", "height", "turn", "along", "knot"];

/// The choices of the nodes that have them, the Picture's apart.
const NODE_CHOICES: [(&str, &str, &[&str]); 19] = [
    ("reroute", "carries", &["asValue", "asColor", "asVector", "asNormal", "asHeight", "asShader"]),
    ("reroute", "wires", &["asWire", "asName"]),
    (
        "math",
        "op",
        &[
            "add",
            "subtract",
            "multiply",
            "divide",
            "pow",
            "log",
            "sqrt",
            "absolute",
            "sign",
            "min",
            "max",
            "smoothmin",
            "smoothmax",
            "greater",
            "less",
            "compare",
            "round",
            "floor",
            "ceil",
            "fraction",
            "modulo",
            "wrap",
            "pingpong",
            "snap",
            "sine",
            "cosine",
            "tangent",
        ],
    ),
    ("math", "clamp", CLAMPS),
    ("remap", "kind", &["linear", "smooth", "stepped"]),
    ("remap", "clamp", CLAMPS),
    (
        "blend",
        "mode",
        &[
            "mix",
            "multiply",
            "screen",
            "overlay",
            "add",
            "subtract",
            "darken",
            "lighten",
            "difference",
            "softlight",
            "hue",
            "saturation",
            "color",
            "value",
        ],
    ),
    (
        "vectormath",
        "op",
        &[
            "add",
            "subtract",
            "multiply",
            "scale",
            "dot",
            "cross",
            "length",
            "distance",
            "normalize",
            "reflect",
            "turnabout",
        ],
    ),
    ("switch", "kind", &["asValue", "asColor", "asVector"]),
    ("tiles", "shape", &["square", "hexagon", "herringbone"]),
    ("weave", "weave", &["twill", "plain", "satin", "oneWay"]),
    ("fade", "way", &["linear", "ball", "tube"]),
    ("fade", "axis", AXES),
    ("wood", "axis", AXES),
    ("solidwood", "grain", &["longestSide", "nextSide", "alongX", "alongY", "alongZ"]),
    ("solidwood", "figureKind", &["ribbon", "curly"]),
    ("strands", "stack", &["shortestSide", "alongX", "alongY", "alongZ"]),
    ("projection", "projection", &["box", "flat", "cylinder", "sphere", "fromView"]),
    ("projection", "axis", AXES),
];

fn choice_fault(id: &str, kind: &str, params: &Value) -> Option<String> {
    NODE_CHOICES.iter().filter(|c| c.0 == kind).find_map(|(_, key, takes)| {
        let good = params.get(key).is_none_or(|v| v.as_str().is_some_and(|s| takes.contains(&s)));
        (!good).then(|| format!("{id} takes {key} as {}", takes.join(", ")))
    })
}

/// A curve's points as `x:y` pairs from 0 to 1.
fn points_read(raw: &str) -> bool {
    let unit = |s: &str| s.trim().parse::<f64>().is_ok_and(|v| (0.0..=1.0).contains(&v));
    let parts: Vec<&str> = raw.split(';').collect();
    (2..=8).contains(&parts.len()) && parts.iter().all(|p| p.split_once(':').is_some_and(|(x, y)| unit(x) && unit(y)))
}

/// Whether a wire that gives `gives` may go into a port that takes `wants`.
fn fits(gives: &str, wants: &str) -> bool {
    match wants {
        "all" => true,
        "any" => ["number", "color", "vector"].contains(&gives),
        _ if gives == wants => true,
        "vector" | "displacement" => gives == "number" || gives == "color",
        _ => gives == "vector" && ["number", "color", "normal"].contains(&wants),
    }
}

fn picture_fault(id: &str, params: &Value) -> Option<String> {
    for (key, takes) in PICTURE_CHOICES {
        if params.get(key).is_some_and(|v| !v.as_str().is_some_and(|s| takes.contains(&s))) {
            return Some(format!("{id} takes {key} as {}", takes.join(", ")));
        }
    }
    let named = params.get("image").is_none_or(Value::is_string);
    (!named).then(|| format!("{id} needs path, the path of a PNG, a JPEG or a WebP"))
}

fn stops_read(raw: &str) -> bool {
    let good = raw.split(';').filter(|part| {
        part.split_once(':').is_some_and(|(pos, hex)| {
            let hex = hex.trim();
            pos.trim().parse::<f64>().is_ok_and(f64::is_finite)
                && hex.len() == 7
                && hex.starts_with('#')
                && hex[1..].bytes().all(|b| b.is_ascii_hexdigit())
        })
    });
    good.count() >= 2
}

fn has_loop<'a>(
    id: &'a str,
    by_id: &BTreeMap<&'a str, &'a Value>,
    path: &mut Vec<&'a str>,
    done: &mut HashSet<&'a str>,
) -> bool {
    if path.contains(&id) {
        return true;
    }
    if !done.insert(id) {
        return false;
    }
    path.push(id);
    let wires = by_id.get(id).and_then(|n| n["in"].as_object());
    let looped =
        wires.into_iter().flatten().filter_map(|(_, s)| s.as_str()).any(|s| {
            wire(by_id, s).and_then(|(n, _)| n["id"].as_str()).is_some_and(|s| has_loop(s, by_id, path, done))
        });
    path.pop();
    looped
}

/// normalizeGraph only checks the shape, since a saved graph may be partial. compileGraph declares one variable per
/// node, so a wire to nothing, a color in a number port, a loop or two ids that read alike would not compile.
fn graph_fault(graph: &Value) -> Option<String> {
    let nodes = graph["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let id_of = |n: &'_ Value| n["id"].as_str().unwrap_or_default().to_string();
    let by_id: BTreeMap<&str, &Value> = nodes.iter().map(|n| (n["id"].as_str().unwrap_or_default(), n)).collect();
    let mut seen = HashSet::new();
    for n in nodes {
        let id = id_of(n);
        let variable: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        if !seen.insert(variable) {
            return Some(format!("node id {id} is used twice or reads like another, use letters and digits"));
        }
        let kind = n["type"].as_str().unwrap_or_default();
        let params = &n["params"];
        for key in ["colorA", "colorB"] {
            if kind == "ramp" && params.get(key).is_some_and(|c| materials::as_hex(c).is_none()) {
                return Some(format!("{id} needs {key} as a color like \"#a51321\""));
            }
        }
        if kind == "colorramp" && params.get("stops").is_some_and(|s| !s.as_str().is_some_and(stops_read)) {
            return Some(format!("{id} needs stops as \"0:#000000;1:#ffffff\", at least two"));
        }
        if kind == "picture" {
            if let Some(why) = picture_fault(&id, params) {
                return Some(why);
            }
        }
        if kind == "curve" && params.get("points").is_some_and(|p| !p.as_str().is_some_and(points_read)) {
            return Some(format!("{id} needs points as \"0:0;0.5:0.8;1:1\", 2 to 8 of them, each from 0 to 1"));
        }
        if let Some(why) = choice_fault(&id, kind, params) {
            return Some(why);
        }
        if let Some(why) = (kind == "script").then(|| script_fault(&id, n)).flatten() {
            return Some(why);
        }
        for (port, src) in n["in"].as_object().into_iter().flatten() {
            let wants = if kind == "script" { script_takes(n, port) } else { port_takes(kind, port) };
            let Some(wants) = wants else {
                return Some(format!("a {kind} node has no input {port}"));
            };
            let Some((source, output)) = src.as_str().and_then(|s| wire(&by_id, s)) else {
                return Some(format!("{id}.{port} is wired to {src}, which is not a node"));
            };
            let source_kind = source["type"].as_str().unwrap_or_default();
            if source_kind == "output" {
                return Some(format!("{id}.{port} is wired to the output node, which gives nothing"));
            }
            let gives = match source_kind {
                "reroute" if output.is_none() => match reroute_gives(source, &by_id) {
                    Some(gives) => Some(gives),
                    // A line of them that ends nowhere or in itself is told where it does.
                    None => continue,
                },
                "reroute" => None,
                _ => node_gives(source, output),
            };
            let Some(gives) = gives else {
                return Some(format!("{id}.{port} is wired to {src}, an output that node does not give"));
            };
            let light = kind == "principled" && port == "emission" && gives == "color";
            if !fits(gives, wants) && !light {
                return Some(format!("{id}.{port} takes a {wants} but {} gives a {gives}", id_of(source)));
            }
        }
    }
    let output = graph["output"].as_str().unwrap_or_default();
    if by_id.get(output).is_none_or(|n| n["type"] != "output") {
        return Some(format!("`output` must name a node of type output, got {output}"));
    }
    has_loop(output, &by_id, &mut vec![], &mut HashSet::new()).then(|| "its wires make a loop".to_string())
}

fn dropped_nodes(given: &Value, kept: &Value) -> Option<String> {
    let ids = |g: &Value| -> Vec<String> {
        let nodes = g.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
        nodes
            .iter()
            .map(|n| n.get("id").map_or("(no id)".into(), |id| id.as_str().unwrap_or("?").to_string()))
            .collect()
    };
    let keep = ids(kept);
    let gone: Vec<String> = ids(given).into_iter().filter(|id| !keep.contains(id)).collect();
    (!gone.is_empty()).then(|| {
        format!("Dropped graph nodes {} (no id or an unknown type; types: {}).", gone.join(", "), NODE_TYPES.join(", "))
    })
}

#[derive(Debug)]
pub struct SetOutcome {
    pub id: String,
    pub created: bool,
    pub material: Material,
    pub notes: Vec<String>,
}

fn arg_text<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, DocumentError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.trim())),
        Some(_) => err(format!("`{key}` must be a material id like \"steel\".")),
    }
}

/// Creates or edits one material. `id` edits it when the library has it and creates it otherwise; `from` starts
/// from a document or shipped material; a field sent as null goes back to its default.
pub fn set(doc: &mut Doc, args: &Map<String, Value>) -> Result<SetOutcome, DocumentError> {
    let mut notes = vec![];
    for (key, v) in args {
        if key == "id" || key == "from" {
            continue;
        }
        if !KNOWN_KEYS.contains(&key.as_str()) || key == "colour" || key == "hex" {
            let mut takes: Vec<&str> = KNOWN_KEYS.iter().copied().filter(|k| !["colour", "hex"].contains(k)).collect();
            takes.push("from");
            return err(format!("`{key}` is not a material field. A material takes: {}.", takes.join(", ")));
        }
        notes.extend(check(key, v)?);
    }
    let mut lib = library(doc);
    let id = arg_text(args, "id")?;
    let at = id.and_then(|id| lib.iter().position(|m| m["id"] == id));
    let from = match arg_text(args, "from")? {
        None => None,
        Some(f) => match lib.iter().find(|m| m["id"] == f).or_else(|| built_in::built_in(f)?.as_object()) {
            Some(m) => Some(m.clone()),
            None => return err(format!("No material `{f}` to copy from. material_list shows the ids.")),
        },
    };
    let mut base = match (at, &from) {
        (Some(i), Some(f)) => {
            let mut b = f.clone();
            b.insert("id".into(), lib[i]["id"].clone());
            b.insert("name".into(), lib[i]["name"].clone());
            b
        }
        (Some(i), None) => lib[i].clone(),
        (None, Some(f)) => f.clone(),
        (None, None) => Map::new(),
    };
    for (key, v) in args.iter().filter(|(k, _)| *k != "id" && *k != "from") {
        match v {
            Value::Null => base.remove(key),
            Value::String(s) if key == "name" => base.insert(key.clone(), Value::from(s.trim())),
            _ => base.insert(key.clone(), v.clone()),
        };
    }
    if at.is_none() {
        let names: Vec<&str> = lib.iter().filter_map(|m| m.get("name").and_then(Value::as_str)).collect();
        let given = args.get("name").and_then(Value::as_str).map(str::trim);
        let fresh_base = from.as_ref().and_then(|f| f.get("name")).and_then(Value::as_str).unwrap_or("Material");
        let name = given.map_or_else(|| materials::fresh_name(names, fresh_base), str::to_string);
        let taken: HashSet<String> = lib.iter().filter_map(|m| m.get("id")?.as_str().map(String::from)).collect();
        let new_id = id.map_or_else(|| materials::unique_id(&materials::slug_id(&name), &taken), str::to_string);
        base.insert("id".into(), Value::from(new_id));
        base.insert("name".into(), Value::from(name));
        base.entry("color").or_insert_with(|| Value::from(NEW_COLOR));
    }
    let index = at.unwrap_or(lib.len());
    let Some(material) = materials::normalize_material(&Value::Object(base), index) else {
        return err("A material needs a `color`.");
    };
    let id = material["id"].as_str().unwrap_or_default().to_string();
    match at {
        Some(i) => lib[i] = material.clone(),
        None => lib.push(material.clone()),
    }
    let graph_given = args.contains_key("surfaceGraph") || from.is_some();
    if let Some(why) = crate::material_mixes::fault(&material, &lib).filter(|_| graph_given) {
        return err(format!("`surfaceGraph` is refused: {why}."));
    }
    write_library(doc, lib);
    Ok(SetOutcome { id, created: at.is_none(), material, notes })
}

pub fn require_known(doc: &Doc, id: &str) -> Result<(), DocumentError> {
    if library(doc).iter().any(|m| m["id"] == id) {
        Ok(())
    } else {
        err(format!("No material `{id}` in this document. material_list shows the ids."))
    }
}

/// Bodies and faces wearing a removed material go back to their default look, as in the app.
pub fn remove(doc: &mut Doc, ids: &[String]) -> Result<Uses, DocumentError> {
    for id in ids {
        require_known(doc, id)?;
    }
    let gone: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut dropped = Uses::default();
    let mut keys = vec![];
    edit_map(doc, "bodyMaterial", |m| {
        m.retain(|body, held| {
            let wears = held.as_str().is_some_and(|h| gone.contains(h));
            if wears {
                dropped.bodies.push(body.clone());
            }
            !wears
        })
    });
    edit_map(doc, "faceMaterials", |m| {
        m.retain(|key, held| {
            let wears = held.as_str().is_some_and(|h| gone.contains(h));
            if wears {
                if let Some((body, face)) = parse_face_key(key) {
                    dropped.faces.push((body.into(), face));
                }
                keys.push(key.clone());
            }
            !wears
        })
    });
    edit_map(doc, "facePrints", |m| m.retain(|key, _| !keys.contains(key)));
    let mut lib = library(doc);
    crate::material_mixes::keep_last(&mut lib, &gone);
    let lib = lib.into_iter().filter(|m| !m["id"].as_str().is_some_and(|id| gone.contains(id))).collect();
    write_library(doc, lib);
    Ok(dropped)
}

/// The MCP builds the whole timeline, so its face numbers are not those the app shows while part of it is switched off.
pub fn faces_unreliable(doc: &Doc) -> Option<String> {
    let off = doc.get("rollback").is_some_and(|r| !r.is_null())
        || doc.get("suppressed").and_then(Value::as_array).is_some_and(|s| !s.is_empty());
    off.then(|| {
        "A material cannot go on a face while the timeline is rolled back or has suppressed features, since the face \
         numbers here would not be the ones the app shows. Assign the body, or roll forward and turn them back on first."
            .to_string()
    })
}

/// `material` None clears. A face is written without a print, so the app finds it by its index on the next build.
pub fn assign(
    doc: &mut Doc,
    material: Option<&str>,
    bodies: &[String],
    faces: &[(String, u64)],
) -> Result<(), DocumentError> {
    if let Some(id) = material {
        require_known(doc, id)?;
    }
    let lib = library(doc);
    let put = |m: &mut Map<String, Value>, key: String| match material {
        Some(id) => m.insert(key, Value::from(id)),
        None => m.remove(&key),
    };
    edit_map(doc, "bodyMaterial", |m| bodies.iter().for_each(|b| _ = put(m, b.clone())));
    let keys: Vec<String> = faces.iter().map(|(b, f)| face_key(b, *f)).collect();
    edit_map(doc, "faceMaterials", |m| keys.iter().for_each(|k| _ = put(m, k.clone())));
    edit_map(doc, "facePrints", |m| m.retain(|key, _| !keys.contains(key)));
    write_library(doc, lib);
    Ok(())
}

/// The difference between two documents as the app's `materials` live edit: the whole library when it changed, each body
/// and face whose assignment changed (null clears), and a face's print when it has one.
pub fn live_edit(before: &Doc, after: &Doc) -> Value {
    let mut edit = Map::new();
    edit.insert("kind".into(), Value::from("materials"));
    let lib = library(after);
    if library(before) != lib {
        edit.insert("library".into(), Value::Array(lib.into_iter().map(Value::Object).collect()));
    }
    let bodies = changed_keys(before, after, "bodyMaterial");
    if !bodies.is_empty() {
        let holder = after.get("bodyMaterial");
        let row = |b: String| {
            let id = holder.and_then(|m| m.get(&b)).cloned().unwrap_or(Value::Null);
            (b, id)
        };
        edit.insert("bodies".into(), Value::Object(bodies.into_iter().map(row).collect()));
    }
    let mut keys = changed_keys(before, after, "faceMaterials");
    keys.extend(changed_keys(before, after, "facePrints"));
    let faces: Vec<Value> = keys
        .iter()
        .filter_map(|key| {
            let (body, face) = parse_face_key(key)?;
            let material = after.get("faceMaterials").and_then(|m| m.get(key)).cloned().unwrap_or(Value::Null);
            let mut row = Map::new();
            row.insert("body".into(), Value::from(body));
            row.insert("face".into(), Value::from(face));
            row.insert("material".into(), material);
            if let Some(print) = after.get("facePrints").and_then(|m| m.get(key)) {
                row.insert("print".into(), print.clone());
            }
            Some(Value::Object(row))
        })
        .collect();
    if !faces.is_empty() {
        edit.insert("faces".into(), Value::Array(faces));
    }
    Value::Object(edit)
}

fn changed_keys(before: &Doc, after: &Doc, key: &str) -> BTreeSet<String> {
    let (old, new) = (before.get(key).and_then(Value::as_object), after.get(key).and_then(Value::as_object));
    let keys = old.into_iter().chain(new).flat_map(Map::keys);
    keys.filter(|k| old.and_then(|m| m.get(*k)) != new.and_then(|m| m.get(*k))).cloned().collect()
}

/// The colours `view` paints for the assignments. A face number means nothing here while the timeline is not whole.
pub fn paint(doc: &Doc, mesh: &[MeshBody]) -> BTreeMap<String, BodyPaint> {
    let colours: BTreeMap<String, Rgb> =
        library(doc).iter().filter_map(|m| Some((m.get("id")?.as_str()?.to_string(), rgb(m.get("color")?)?))).collect();
    let colour = |id: &Value| id.as_str().and_then(|id| colours.get(id)).copied();
    let mut out = BTreeMap::<String, BodyPaint>::new();
    for (body, id) in doc.get("bodyMaterial").and_then(Value::as_object).into_iter().flatten() {
        if let Some(c) = colour(id) {
            out.entry(body.clone()).or_default().body = Some(c);
        }
    }
    if faces_unreliable(doc).is_none() {
        for saved in placed_faces(doc, mesh) {
            let (Some(c), false) = (colour(saved.material), saved.on.is_empty()) else { continue };
            out.entry(saved.body.to_string()).or_default().faces.extend(saved.on.iter().map(|f| (*f as u64, c)));
        }
    }
    out
}

fn rgb(hex: &Value) -> Option<Rgb> {
    let hex = materials::as_hex(hex)?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([channel(1)?, channel(3)?, channel(5)?])
}

/// Saves each assigned face's print beside its key, the form `savedFaceRefs` writes.
pub fn write_prints(doc: &mut Doc, prints: Vec<(String, Value)>) {
    edit_map(doc, "facePrints", |m| m.extend(prints));
}

fn placed_faces<'a>(doc: &'a Doc, mesh: &[MeshBody]) -> Vec<crate::face_prints::Placed<'a>> {
    let none = Map::new();
    let map = |key: &str| doc.get(key).and_then(Value::as_object);
    let prints = map("facePrints").unwrap_or(&none);
    map("faceMaterials").map_or(vec![], |materials| crate::face_prints::placed(materials, prints, mesh))
}

/// For `material_list`, given the mesh of the document's current build. `wearers` names the saved numbers, and those
/// of a lost face can name another face by now.
pub fn lost_faces_note(doc: &Doc, mesh: &[MeshBody]) -> Option<String> {
    faces_unreliable(doc).is_none().then_some(())?;
    let lost: Vec<String> = placed_faces(doc, mesh)
        .iter()
        .filter(|saved| saved.on.is_empty())
        .map(|saved| format!("{} F{} ({})", saved.body, saved.face, saved.material.as_str().unwrap_or_default()))
        .collect();
    (!lost.is_empty()).then(|| {
        format!(
            "On no face since a rebuild, so drawn nowhere: {}. Those numbers may name other faces now. material_assign can put a material on the face again, or clear the old number.",
            lost.join(", ")
        )
    })
}

/// For `material_list` when the document changed after its last build, so the saved numbers cannot be checked yet.
pub fn unbuilt_faces_note(doc: &Doc) -> Option<String> {
    let worn = doc.get("faceMaterials").and_then(Value::as_object).is_some_and(|m| !m.is_empty());
    (worn && faces_unreliable(doc).is_none()).then(|| {
        "The document has not been built since it last changed, so these face numbers may name other faces. After `build` they are current, and this list names any that are on no face."
            .to_string()
    })
}

/// Moves each saved face to the number it has in this build, the way the app does when it saves, so the keys, the list
/// and a later assign all speak of the same face. Numbers mean nothing here while the timeline is not whole.
pub fn rekey_faces(doc: &mut Doc, mesh: &[MeshBody]) {
    let Some(materials) = doc.get("faceMaterials").and_then(Value::as_object).filter(|m| !m.is_empty()) else { return };
    if faces_unreliable(doc).is_some() {
        return;
    }
    let none = Map::new();
    let prints = doc.get("facePrints").and_then(Value::as_object).unwrap_or(&none);
    let (materials, prints) = crate::face_prints::rekeyed(materials, prints, mesh);
    edit_map(doc, "faceMaterials", |m| *m = materials);
    edit_map(doc, "facePrints", |m| *m = prints);
}
