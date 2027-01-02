//! The feature reference an agent reads before it authors JSON, served as an MCP resource and by `schema`.
//! The entries in `schema.json` are the Python server's tables verbatim; this module's tests hold them to the core.

use std::sync::OnceLock;

use serde_json::Value;

#[cfg(test)]
mod tests;

const SOURCE: &str = include_str!("schema.json");

fn tables() -> &'static Value {
    static TABLES: OnceLock<Value> = OnceLock::new();
    TABLES.get_or_init(|| serde_json::from_str(SOURCE).expect("schema.json is this crate's own"))
}

fn table(key: &str) -> &'static serde_json::Map<String, Value> {
    static EMPTY: OnceLock<serde_json::Map<String, Value>> = OnceLock::new();
    tables().get(key).and_then(Value::as_object).unwrap_or_else(|| EMPTY.get_or_init(serde_json::Map::new))
}

/// type -> {summary, fields, example, notes}. `fields` is ordered and the
/// required ones come first, because that is the order somebody writes them in.
pub fn features() -> &'static serde_json::Map<String, Value> {
    table("features")
}

/// Shared vocabulary, quoted once and referenced from the entries.
pub fn common() -> &'static serde_json::Map<String, Value> {
    table("common")
}

pub fn sketch_entities() -> &'static serde_json::Map<String, Value> {
    table("sketchEntities")
}

pub fn sketch_notes() -> &'static str {
    tables().get("sketchNotes").and_then(Value::as_str).unwrap_or_default()
}

/// The working order the host puts in front of the model.
pub fn how_to() -> &'static str {
    tables().get("howTo").and_then(Value::as_str).unwrap_or_default()
}

pub fn describe_feature(kind: &str) -> Option<&'static Value> {
    features().get(kind)
}

fn text_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

/// A field worded exactly as a shared entry keeps its first line and any line naming this type, and points to the
/// overview for the rest, so each type's reply does not repeat the shared notes in full.
pub fn field_text(kind: &str, field: &str, text: &str) -> String {
    if common().get(field).and_then(Value::as_str) != Some(text) || !text.contains('\n') {
        return text.to_string();
    }
    let names_kind = |line: &str| line.split(|c: char| !c.is_alphanumeric()).any(|w| w == kind);
    let mut lines = text.lines();
    let mut kept: Vec<&str> = lines.next().into_iter().collect();
    kept.extend(lines.filter(|l| names_kind(l)));
    format!("{} The rest of `{field}` is under Shared types in `schema` with no type.", kept.join("\n"))
}

/// What `material_set`'s tool entry leaves out, so every session does not pay for it on each tools/list.
const MATERIAL: &str = r##"## material
The finer fields of `material_set` and its surface patterns. Each takes null to go back to its default.

Fields:
  group: the heading it stands under in Render's library, a shipped group's id or any text
  castsLight: false when a glowing part should not light its neighbors
  thickness: mm light travels through see-through material, left out is measured from the body
  attenuationColor: "#rrggbb" that light turns into inside see-through material, for tinted glass
  attenuationDistance: mm until light has fully taken that color, 0 is never
  dispersion: 0 to 10, the rainbow fire of a cut gem, needs some thickness
  transmissionWeight: 0 to 1, how much light a clear material lets through and bends, 1 for glass
  thinWalled: true for a sheet, such as a window pane or a bubble, light passes it unbent
  scatterDistance: mm until light inside has scattered, for frosted or milky material, 0 is clear
  clearcoatRoughness: 0 to 1, how matte the clearcoat is, 0 is a gloss
  clearcoatIor: 1 to 2.5, how strongly the clearcoat mirrors, 1.5 when left out
  clearcoatColor: "#rrggbb" the clearcoat tints what lies under it, white when left out
  clearcoatThickness: 0 to 10 mm, how deep the surface lies under the clearcoat, 0 when left out. Its patterns then shift against the coat as the view turns, about 0.3 for the resin over carbon fiber
  iridescenceThickness: 0 to 1000, nm of a thin film whose colors shift with the angle, 0 is none. About 300 to 500 for a soap film or an oil slick, 20 to 60 with iridescenceIor 2.4 for heat tinted steel
  iridescenceIor: 1 to 2.5, how much that film bends light, 1.33 when left out
  iridescence: 0 to 1, the film's strength in FundaCAD 1, not drawn by this version
  subsurfaceWeight: 0 to 1, light goes in, scatters and comes out elsewhere, as in skin, wax or milk
  subsurfaceScale: 0 to 1000, mm that light travels under the surface, 0.05 when left out. About 5 for skin, 1.5 for wax
  subsurfaceRadius: [red, green, blue], each 0.01 to 1, the share of that distance each color reaches, [1, 0.2, 0.1] when left out
  subsurfaceDirection: -1 to 1, which way light goes on inside, 1 forward, 0 every way
  specularIntensity: 0 to 1, strength of a non-metal's highlight, 1 when left out
  specularColor: "#rrggbb" tint of a non-metal's highlight, white when left out
  sheen: 0 to 1, soft rim at grazing angles, velvet or cloth
  sheenRoughness: 0 to 1, how wide that rim is, 0.8 when left out
  sheenColor: "#rrggbb" of that rim, a pale tone of the base color when left out
  anisotropy: 0 to 1, highlights stretched one way, brushed metal or print layer lines
  anisotropyRotation: 0 to 180 degrees, turns that way about the surface, 0 is upright
  diffuseRoughness: 0 to 1, evens out the shading as on clay, chalk or plaster
  flakes: 0 to 1, coverage of gold glitter over the finish, including its graph
  flakeSize: 0.01 to 5 mm per flake, 0.1 when left out
  wearAmount: 0 to 1, how far the finish is worn off along outer edges and small fillets, 0 is none. Works with and without a graph
  wearWidth: 0.1 to 10 mm, how far wear and dirt reach from an edge
  wearBreakup: 0 to 1, how ragged they are, 0 is an even line
  wearColor: "#rrggbb" that shows underneath, bare metal when left out
  wearMetalness: 0 to 1, how metallic the worn part is, 0 for plastic, 0.6 when left out
  wearRoughness: 0 to 1, the worn part's own roughness, 0.35 when left out
  dirtAmount: 0 to 1, dirt in inner corners
  dirtColor: "#rrggbb" of the dirt, dark brown when left out
  surface: a simple pattern, {kind: noise, scratches, brushed, voronoi or wave; scale: feature size in mm, above 0; amount: 0 to 1, how much it pushes roughness; angle: radians, the direction of scratches, brushed and wave; bump: 0 to 1, relief; color: "#rrggbb" tint; colorAmount: 0 to 1}
  surfaceGraph: a node graph as the node editor saves it, wins over `surface`, {nodes: [{id, type, params, in}], output: the output node's id, frames}. `in` maps an input to the id of the node feeding it.

Node types:
  noise (params dims: 3d, 2d or 4d; kind: fractal, multifractal, ridged, hybrid or hetero; scale, detail, roughness, lacunarity, distortion; offset for ridged, hybrid and hetero; gain for ridged and hybrid; input w, the fourth coordinate, in 4d), voronoi (params metric: straight, block or axis; feature: nearest, second, edge, smooth or rounded, an edge distance with round corners; scale; "id:random" is a number of its own for each cell), scratches, brushed, wave (params scale, angle), fresnel (param power, rises at grazing angles) give a number.
  edge (params side: outer or inner; width in mm; softness 0 to 1; input breakup, a number that eats into it) rises to 1 at an edge, occlusion (param reach in mm) rises to 1 in a hidden inner corner and is 0 in the open; both are numbers.
  brick (params width, height, joint, rounded: the edge, all in mm; shift: 0 to 1, how far each row is set off; turn: radians; blend: 0 to 1, how softly the sides of the box projection meet; colorA, colorB, each brick between the two, jointColor) and tiles (the same without shift; shape: square, hexagon or herringbone; height for herringbone) give a color. "id:value" is the height for bump, "id:random" a number of its own for each tile and "id:joint" 1 in the joints.
  checker (params width in mm, turn, blend, colorA, colorB) gives a color, "id:value" 0 or 1. dots (params spacing, diameter, rounded in mm, shift, turn, blend) gives 1 on a dot, "id:random" a number for each dot.
  fade (params way: linear along axis, ball out from the middle of the body or tube out from the line of axis; axis: alongZ, alongX or alongY; start and length in mm) gives a number from 0 to 1 over that length. A position wired in replaces the place counted from the middle of the body.
  wood (params axis, the way the trunk runs; ring: mm; wander: 0 to 4; fiber: 0 to 1; colorA, colorB) and marble (params scale: mm; wander: 0 to 4; vein: 0.02 to 1; colorA the stone, colorB the veins) run through the body in 3D and give a color, "id:value" the number behind it.
  solidwood (params grain, the way the fibers run: longestSide or nextSide of the body, alongX, alongY or alongZ; ring: mm a year; late: 0.05 to 0.9, the share of dark wood in a ring; wander: 0 to 4; pores: 0 to 1; poreSize: mm; poreSpread: 0 with pores in the pale wood only, as in oak, to 1 all over, as in birch; rays: 0 to 1; raySize: mm; fiber, knots, figure: 0 to 1; figureKind: ribbon or curly; colorA early wood, colorB late wood, poreColor, rayColor) is a piece of a trunk with end grain on one side and long grain on the others. It gives a color, and the numbers "id:value" the late wood, "id:pores", "id:rays", "id:fiber", "id:knot", "id:height" for bump, "id:along", 1 where the fibers lie in the surface, and "id:turn" for anisotropyRotation.
  strands (params stack: shortestSide, alongX, alongY or alongZ, the way they lie on each other; length, width, thickness: mm; turn: radians; scatter: 0 to 3.14, how far they turn from it; uneven, fiber: 0 to 1) is wood pressed into a board. shortestSide lays them through a flat part and around any other shape, a small part gets smaller strands. It gives numbers, "id" one for each strand, "id:height" for bump, "id:fiber" and "id:joint", 1 where a hole shows.
  whitenoise (param scale: mm) gives a number for each small cube, "id:color" a color. flakes (params scale: mm; cover: 0 to 1, the share they take; tilt, uneven: 0 to 1) gives a number for each flake and 0 between them, "id:normal" the way it faces, for the Material node's normal, "id:unseen" 0 up close to 1 where the flakes are too small to see, to turn up the roughness that takes their place. bodyrandom, the Body node, gives one number for each body, its copies too, "id:center" the middle of its box from the model's origin and "id:size" its box, both vectors in mm.
  Patterns smaller than a pixel fade into their average.
  ramp (params colorA, colorB, input t), colorramp (param stops "0:#000000;1:#ffffff", input t) turn a number into a color.
  mix (inputs a, b, t), math (inputs a, b) combine numbers. math's param op: add, subtract, multiply, divide, pow, log (of a to base b), sqrt, absolute, sign, min, max, smoothmin and smoothmax (input soft), greater, less, compare (1 when a and b are within input tolerance), round, floor, ceil, fraction, modulo, wrap (from input low up to b), pingpong, snap (to steps of b), sine, cosine, tangent (radians). sqrt, absolute, sign, the roundings, fraction and the three angle ones read a alone. A result with no value, such as a division by 0, is 0. param clamp: clamped holds it to 0 to 1.
  remap (inputs value, fromMin, fromMax, toMin, toMax; params kind: linear, smooth or stepped; steps, 1 to 32, for stepped; clamp: unclamped or clamped, for linear) gives a number, value carried from one range to another.
  blend (inputs a, b colors, t; param mode: mix, multiply, screen, overlay, add, subtract, darken, lighten, difference, softlight, hue, saturation, color, value) puts color b over a by t.
  invert (input color; t), huesat (input color; hue, a turn from -0.5 to 0.5; saturation and value, factors from 0 to 2), brightness (input color; brightness -1 to 1, contrast -1 to 2), gamma (input color; gamma 0.1 to 5) and curve (input color; param points "0:0;1:1", 2 to 8 x:y pairs from 0 to 1, read by each channel) give a color. A number input of these is set in params where nothing is wired.
  rgb (param color) gives a color, value (param value) gives a number, bump (input height; params strength, distance) gives a normal.
  displacement (inputs height, strength in mm from -20 to 20, 1 when left out, and middle, the height that stays where it is, 0.5 when left out; plain numbers go in params) gives a displacement for principled. It moves the drawn surface in the Render workspace only: the model, its measures and its exports stay as they are.
  picture (params path: a PNG, JPEG or WebP this machine can open, kept inside the document; width: mm, the height follows the picture's shape; use: asColor, asData for roughness maps and other plain numbers, or asNormal for a normal map; projection: box, flat, cylinder or sphere, about the body's own center; axis: alongZ, alongX or alongY, for all but box; turn: radians; offsetX, offsetY: mm; repeat: tile, mirror or once, clear outside it; pixels: smooth or sharp; blend: 0 to 1, how softly box sides meet; strength of a normal map) gives a color. Its further outputs are named after its id: "id:value", its lightness, and "id:alpha" are numbers, "id:normal" a normal while use is asNormal. For relief from a height map, wire "id:value" into bump. material_list shows the kept file as `image` and `name`; send those back to keep it.
  position (the point on the surface in mm; "id" counts from the model's origin, "id:body" from the middle of the body, "id:box" 0 to 1 through the body's box, "id:camera" right, up and ahead of the camera, "id:window" 0 to 1 across the picture and up it), direction ("id" points out of the surface, "id:view" to the eye, "id:reflection" the way a mirror would send the view), mapping (input position, the surface point without a wire; params moveX, moveY, moveZ in mm, turnX, turnY, turnZ in radians, scaleX, scaleY, scaleZ) give a vector. mapping moves, turns and enlarges the pattern it is wired into.
  camera gives numbers in mm, "id" how far the surface is from the camera and "id:depth" how far ahead of it, and "id:direction", the unit vector from the camera to the surface as right, up and ahead.
  near (param reach: how far it looks, in mm) sees the other shown bodies: "id" gives 1 where the closest one touches this surface, falling to 0 at reach, "id:distance" how many mm away it is, reach at the most, and "id:toward" the unit vector to it, for grime where parts meet or a glow around a part.
  script (params code: the text of a shader in Open Shading Language, OSL; unit: how many mm one unit of the script is, 10 when left out) draws a pattern you write. Its parameters become the node's inputs and its outputs the node's outputs, "id" the first and "id:name" the others: float and int are numbers, color a color, point, vector and normal vectors. Unwired they hold the script's default or a param of their name, a color under the name with Color behind it. P is the place counted from the middle of the body, N the way the surface faces, I the way of the look. filterwidth tells how much a value changes over one sample, to fade out what is finer. Functions, structs, arrays, loops with an end known before drawing, noise, cellnoise, spline and the maths of the language work; closures, textures and trace do not. A script that does not read is refused with its line.
  projection (params projection: box, flat, cylinder, sphere or fromView, which lays the pattern on from where the camera stands; axis: alongZ, alongX or alongY, for flat, cylinder and sphere; centerX, centerY, centerZ in mm from the middle of the body) gives a vector for a pattern's position, the pattern then lies on the body that way; a normal map wired after it turns with it.
  Every pattern and picture takes a vector as input position, the place they are drawn at; without it they are drawn at the surface point.
  vectormath (param op: add, subtract, multiply, scale by t, dot, cross, length, distance, normalize, reflect about b, turnabout by angle around b; inputs a, b vectors, t and angle numbers; params aX, aY, aZ, bX, bY, bZ, t, angle where nothing is wired) gives a vector, and a number for dot, length and distance.
  split (input vector) gives numbers, "id" X or red, "id:y" Y or green, "id:z" Z or blue. combine (inputs or params x, y, z) gives a vector, "id:color" the same as a color.
  weave (params weave: twill, plain, satin or oneWay; width: mm, the width of a thread; strands: 0 to 200 in each thread; gap, bulge: 0 to 1; turn: radians; colorA, colorB: hex, the threads up and across) gives cloth as a color, "id:value" its height, "id:normal" the way it faces, "id:turn" the degrees for anisotropyRotation, which makes the threads take turns in catching the light, "id:random" a number for each thread, "id:warp" 1 on the threads up and "id:unseen" as flakes has it. chips (params length, width: mm; strands; layers: mm between the lowest chip and the top one; tilt: 0 to 1; uneven: 0 to 1, from equal straight chips to bent bundles with frayed ends and clear fibers; colorA the resin, colorB the thread) gives chopped thread pressed flat, with the same outputs but "id:cover", 1 on a chip, in place of warp. For carbon fiber set metalness 1, anisotropy 0.9 and a clearcoat with a clearcoatThickness, and wire color, turn and normal.
  switch (param kind: asValue, asColor or asVector; count: 2 to 6; inputs i1 to i6; input or param pick, a whole number from 1; params i1 to i6 numbers, i1Color colors, i1X, i1Y, i1Z vectors where nothing is wired) passes on the input pick names.
  A number wired into a vector fills all three axes, a vector wired into a number gives its length, and a vector and a color read as each other. To bend a pattern, add a noise scaled by a few mm to position and wire the sum into the pattern's position.
  principled is the Material node: its unlinked inputs are the material's own fields, a link replaces one (baseColor, tint, subsurfaceRadius and coatColor take a color; metallic, roughness, ior, transmission, dispersion, tintDepth in mm, subsurface, coat, coatRoughness, coatThickness in mm, film, filmIor, sheen, anisotropy, anisotropyRotation in degrees and diffuseRoughness take numbers; emission takes a number, the strength of the base color's glow, or a color, the light itself; normal takes bump or a picture's normal, or a vector as the direction itself, and coatNormal the same for the clearcoat alone, which without it stays smooth over the bumps of layers; displacement takes a displacement node, or a number or color as a height 1 mm deep about 0.5).
  mixmaterials (inputs a, b, each a principled, a surface, a librarymaterial, a layer or another mixmaterials; input t, or param t without one, 0 gives a and 1 gives b) blends two whole materials.
  librarymaterial (param material: the id of another material of this document) gives that material and follows its edits. One made with this material itself is refused.
  surface (inputs or params metallic, roughness, anisotropy, anisotropyRotation in degrees, transmission, ior and emission, input baseColor or param baseColorColor, input normal) is a surface of its own beside the Material node, for a layer or a mix.
  layer (inputs top and base, each a principled, a surface, a librarymaterial, a mixmaterials or another layer; input or param cover, 0 to 1, how much of the base the top hides, 1 when left out; input or param depth, 0 to 10 mm between the two, 0.3 when left out) lays top over base in clear resin. What lies deeper shifts against the surface as the view turns. A metallic or solid top hides the base where its cover is, so give cover a pattern, such as flakes; a top with transmission 1 is a clear sheet over the base, its color the tint. The top's clearcoat goes over all of it, and a base with transmission stays clear where nothing covers it. Nest layers in base for more than two.
  output (input surface from principled, mixmaterials, layer, surface or librarymaterial; older graphs also roughness, bump, color with params roughAmount, bumpAmount, colorAmount, 0 to 1) is the one sink, shown as Surface out.
  reroute (input in, any wire, which it passes on as it is; param wires: asWire or asName, which shows its name at the inputs it feeds in place of the wires) keeps a large graph readable.
  A node may carry x, y (its place in the node editor), muted: true and label, a name of its own. The graph may carry frames, [{id, name, nodes: ids, folded}], which group nodes in the editor and change nothing drawn; the Material node and the output stay outside them.

Example:
{"id": "m-worn", "name": "Worn", "color": "#808890", "surfaceGraph": {"nodes": [{"id": "n", "type": "noise", "params": {"scale": 2}}, {"id": "o", "type": "output", "params": {"roughAmount": 0.5}, "in": {"roughness": "n"}}], "output": "o"}}"##;

/// Text rather than JSON: a language model reads it, and the notes are what save it a failed build.
pub fn schema_text(kind: Option<&str>) -> String {
    if let Some(kind) = kind.filter(|k| !k.is_empty()) {
        if kind == "material" {
            return MATERIAL.to_string();
        }
        if let Some(e) = features().get(kind) {
            let mut out = vec![format!("## {kind}\n{}\n", text_of(e.get("summary"))), "Fields:".to_string()];
            for (k, v) in e.get("fields").and_then(Value::as_object).into_iter().flatten() {
                out.push(format!("  {k}: {}", field_text(kind, k, &text_of(Some(v)))));
            }
            if let Some(example) = e.get("example").filter(|v| !v.is_null()) {
                out.push(format!("\nExample:\n{}", serde_json::to_string_pretty(example).unwrap_or_default()));
            }
            let notes = text_of(e.get("notes"));
            if !notes.is_empty() {
                out.push(format!("\nNotes: {notes}"));
            }
            return out.join("\n");
        }
        let mut known: Vec<&String> = features().keys().collect();
        known.sort();
        return format!(
            "No feature type '{kind}'. Known types: {}",
            known.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ")
        );
    }

    let mut out =
        vec!["# FundaCAD document schema\n".to_string(), how_to().to_string(), "\n## Shared types\n".to_string()];
    for (k, v) in common() {
        out.push(format!("{k}: {}\n", text_of(Some(v))));
    }
    out.push("\n## Feature types\n".into());
    let mut kinds: Vec<&String> = features().keys().collect();
    kinds.sort();
    for k in kinds {
        out.push(format!("- {k}: {}", text_of(features()[k].get("summary"))));
    }
    out.push("\nCall schema(type) for the fields, an example and the notes of one type.\n".into());
    out.push("\n## Sketch entities\n".into());
    for (k, v) in sketch_entities() {
        let fields: Vec<String> =
            v.as_object().into_iter().flatten().map(|(a, b)| format!("{a} ({})", text_of(Some(b)))).collect();
        out.push(format!("- {k}: {}", fields.join(", ")));
    }
    out.push(format!("\n{}", sketch_notes()));
    out.join("\n")
}
