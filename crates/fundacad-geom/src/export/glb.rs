//! Binary glTF 2.0, one node and mesh per body, `write_glb` and its helpers of mesh_writers.py. A body has one
//! material of its own color, or a primitive for each material of the document it wears.

use std::io::{self, Write};
use std::path::Path;

use fundacad_protocol::body::NO_UV;
use indexmap::IndexMap;

use super::pyfmt::{round6, Json};
use super::worn::{self, number, Group, METALNESS, ROUGHNESS};
use crate::import::scene::{Material, Picture};

#[derive(Default)]
pub struct GlbMesh<'a> {
    pub name: Option<String>,
    pub positions: &'a [f64],
    pub indices: &'a [u32],
    pub color: Option<String>,
    /// Two per vertex, or empty.
    pub uvs: &'a [f32],
    /// Three per vertex, or empty for normals of the triangles.
    pub normals: &'a [f32],
    /// The triangles by material, all of `indices` between them, or empty.
    pub groups: &'a [Group],
}

/// `'#RRGGBB'` upper case, from `#rrggbb`, `rrggbb` or `rrggbbaa`, else grey.
pub fn norm_color(c: &str) -> String {
    let s = c.trim().trim_start_matches('#');
    let s = if s.chars().count() == 8 { &s[..s.char_indices().nth(6).map_or(s.len(), |(i, _)| i)] } else { s };
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return "#808080".into();
    }
    format!("#{}", s.to_ascii_uppercase())
}

fn base_color_factor(hex: Option<&str>) -> [f64; 4] {
    let s = hex.unwrap_or("").trim().trim_start_matches('#');
    let s = if s.chars().count() == 6 { s } else { "808080" };
    let rgb = (|| {
        let b = |i: usize| s.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok());
        Some([b(0)?, b(2)?, b(4)?])
    })()
    .unwrap_or([128, 128, 128]);
    let [r, g, b] = rgb.map(|c| round6(worn::linear(c)));
    [r, g, b, 1.0]
}

/// Area weighted, summed corner by corner in triangle order as numpy's
/// `bincount` accumulation does, so the float32 result is the same bits.
pub(super) fn vertex_normals(pos: &[f64], idx: &[u32]) -> Vec<f32> {
    let n = pos.len() / 3;
    let p = |i: u32| {
        let i = i as usize * 3;
        [pos[i], pos[i + 1], pos[i + 2]]
    };
    let fnorm: Vec<[f64; 3]> = idx
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
        })
        .collect();
    let mut nrm = vec![[0.0f64; 3]; n];
    for corner in 0..3 {
        let mut sums = vec![[0.0f64; 3]; n];
        for (t, f) in idx.chunks_exact(3).zip(&fnorm) {
            let s = &mut sums[t[corner] as usize];
            s[0] += f[0];
            s[1] += f[1];
            s[2] += f[2];
        }
        for (acc, s) in nrm.iter_mut().zip(&sums) {
            acc[0] += s[0];
            acc[1] += s[1];
            acc[2] += s[2];
        }
    }
    let mut out = Vec::with_capacity(n * 3);
    for v in nrm {
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let len = if len < 1e-12 { 1.0 } else { len };
        out.extend([(v[0] / len) as f32, (v[1] / len) as f32, (v[2] / len) as f32]);
    }
    out
}

const MM: f64 = 0.001;
const MAGIC: u32 = 0x4654_6C67;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

fn floats(v: &[f64]) -> Json {
    Json::Arr(v.iter().map(|&x| Json::Float(x)).collect())
}

struct Image {
    kind: &'static str,
    name: String,
    bytes: Vec<u8>,
}

/// The pictures of a file, each held once.
#[derive(Default)]
struct Textures {
    images: IndexMap<String, Option<Image>>,
    samplers: IndexMap<&'static str, ()>,
    textures: IndexMap<(String, &'static str), usize>,
    moved: bool,
}

impl Textures {
    fn add(&mut self, p: &Picture, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Vec<(&'static str, Json)>> {
        let found = self.images.entry(p.image.clone()).or_insert_with(|| {
            let bytes = read(&p.image)?;
            Some(Image { kind: worn::kind(&bytes)?.0, name: p.name.clone(), bytes })
        });
        found.as_ref()?;
        self.samplers.entry(p.repeat).or_default();
        let next = self.textures.len();
        let index = *self.textures.entry((p.image.clone(), p.repeat)).or_insert(next);
        let mut info = vec![("index", Json::Int(index as i64))];
        let mut moved = Vec::new();
        if p.offset != [0.0; 2] {
            moved.push(("offset", floats(&p.offset)));
        }
        if p.scale != [1.0; 2] {
            moved.push(("scale", floats(&p.scale)));
        }
        if p.turn != 0.0 {
            moved.push(("rotation", Json::Float(p.turn)));
        }
        if !moved.is_empty() {
            self.moved = true;
            info.push(("extensions", Json::Obj(vec![("KHR_texture_transform", Json::Obj(moved))])));
        }
        Some(info)
    }

    /// Pictures whose bytes could be read, by their place among them.
    fn held(&self) -> IndexMap<&str, &Image> {
        self.images.iter().filter_map(|(h, i)| Some((h.as_str(), i.as_ref()?))).collect()
    }
}

/// One material of the document, with the extensions it needs.
fn material(
    m: &Material,
    textures: &mut Textures,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    used: &mut Vec<&'static str>,
) -> Json {
    let unit = |key: &str, default: f64| round6(number(m, key, default).clamp(0.0, 1.0));
    let mut picture = |slots: &[&str]| {
        let p = m.pictures.iter().find(|p| slots.contains(&p.slot))?;
        Some((p, textures.add(p, read)?))
    };
    let opacity = unit("opacity", 1.0);
    let mut base = worn::color(m).map(|c| round6(worn::linear(c))).to_vec();
    base.push(opacity);
    let mut pbr = vec![("baseColorFactor", floats(&base))];
    if let Some((_, info)) = picture(&["baseColor"]) {
        pbr.push(("baseColorTexture", Json::Obj(info)));
    }
    let packed = picture(&["metalRough"]);
    let written: &[&str] = if packed.is_some() { &["metalRough"] } else { &[] };
    for (factor, slot, key, plain) in [
        ("metallicFactor", "metallic", "metalness", METALNESS),
        ("roughnessFactor", "roughness", "roughness", ROUGHNESS),
    ] {
        let v = unit(key, plain);
        let v = if worn::lost(m, slot, written) { v.min(plain) } else { v };
        pbr.push((factor, Json::Float(v)));
    }
    if let Some((_, info)) = packed {
        pbr.push(("metallicRoughnessTexture", Json::Obj(info)));
    }
    let mut out = vec![("name", Json::Str(m.name.clone())), ("pbrMetallicRoughness", Json::Obj(pbr))];
    if let Some((p, mut info)) = picture(&["normal"]) {
        if p.strength != 1.0 {
            info.push(("scale", Json::Float(p.strength)));
        }
        out.push(("normalTexture", Json::Obj(info)));
    }
    let mut extensions: Vec<(&'static str, Json)> = Vec::new();
    let mut extend = |name: &'static str, fields: Vec<(&'static str, f64)>| {
        extensions.push((name, Json::Obj(fields.into_iter().map(|(k, v)| (k, Json::Float(v))).collect())));
        if !used.contains(&name) {
            used.push(name);
        }
    };
    let light = worn::light(m);
    let top = light.into_iter().fold(0.0, f64::max);
    let glow = if top > 0.0 { picture(&["emission"]) } else { None };
    if top > 0.0 && (glow.is_some() || !worn::lost(m, "emission", &[])) {
        out.push(("emissiveFactor", floats(&light.map(|c| round6(c / top.max(1.0))))));
        if let Some((_, info)) = glow {
            out.push(("emissiveTexture", Json::Obj(info)));
        }
        if top > 1.0 {
            extend("KHR_materials_emissive_strength", vec![("emissiveStrength", round6(top))]);
        }
    }
    if opacity < 1.0 {
        out.push(("alphaMode", Json::Str("BLEND".into())));
    }
    let through = unit("transmissionWeight", 0.0);
    if through > 0.0 {
        extend("KHR_materials_transmission", vec![("transmissionFactor", through)]);
    }
    if m.fields.contains_key("ior") {
        extend("KHR_materials_ior", vec![("ior", round6(number(m, "ior", 1.5).max(1.0)))]);
    }
    let coat = unit("clearcoat", 0.0);
    if coat > 0.0 {
        let rough = unit("clearcoatRoughness", 0.0);
        extend("KHR_materials_clearcoat", vec![("clearcoatFactor", coat), ("clearcoatRoughnessFactor", rough)]);
    }
    if !extensions.is_empty() {
        out.push(("extensions", Json::Obj(extensions)));
    }
    out.push(("doubleSided", Json::Bool(false)));
    Json::Obj(out)
}

pub fn write(meshes: &[GlbMesh<'_>], out: impl Write) -> io::Result<()> {
    write_worn(meshes, &[], &|_| None, out)
}

/// [`write`] with the materials the groups of `meshes` name, `read` finding a picture by its hash.
pub fn write_worn(
    meshes: &[GlbMesh<'_>],
    library: &[Material],
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    mut out: impl Write,
) -> io::Result<()> {
    let mut textures = Textures::default();
    let mut used: Vec<&'static str> = Vec::new();
    let mut put: Vec<Option<i64>> = vec![None; library.len()];
    let mut nodes = Vec::new();
    let mut gl_meshes = Vec::new();
    let mut materials = Vec::new();
    let mut accessors = Vec::new();
    let mut views = Vec::new();
    let mut bin: Vec<u8> = Vec::new();

    let mut view = |raw: Vec<u8>, target: Option<i64>, views: &mut Vec<Json>| {
        let pad = (4 - raw.len() % 4) % 4;
        let mut row = vec![
            ("buffer", Json::Int(0)),
            ("byteOffset", Json::Int(bin.len() as i64)),
            ("byteLength", Json::Int(raw.len() as i64)),
        ];
        row.extend(target.map(|t| ("target", Json::Int(t))));
        views.push(Json::Obj(row));
        bin.extend_from_slice(&raw);
        bin.extend(std::iter::repeat(0u8).take(pad));
        (views.len() - 1) as i64
    };

    for m in meshes {
        let nvert = m.positions.len() / 3;
        let ntri = m.indices.len() / 3;
        if nvert == 0 || ntri == 0 {
            continue;
        }
        let pos = &m.positions[..nvert * 3];
        let idx = &m.indices[..ntri * 3];
        let own = (m.normals.len() == nvert * 3).then(|| m.normals.to_vec());
        let nrm = own.unwrap_or_else(|| vertex_normals(pos, idx));

        let p_view = view(pos.iter().flat_map(|&v| (v as f32).to_le_bytes()).collect(), Some(34962), &mut views);
        let n_view = view(nrm.iter().flat_map(|v| v.to_le_bytes()).collect(), Some(34962), &mut views);
        let whole = [Group { material: None, indices: Vec::new() }];
        let groups = if m.groups.is_empty() { &whole[..] } else { m.groups };
        let split: Vec<(&[u32], i64)> = groups
            .iter()
            .map(|g| {
                let idx = if m.groups.is_empty() { idx } else { &g.indices[..] };
                (idx, view(idx.iter().flat_map(|v| v.to_le_bytes()).collect(), Some(34963), &mut views))
            })
            .collect();

        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in pos.chunks_exact(3) {
            for k in 0..3 {
                // numpy's min and max propagate NaN, fmin would drop it
                lo[k] = if p[k].is_nan() || p[k] < lo[k] { p[k] } else { lo[k] };
                hi[k] = if p[k].is_nan() || p[k] > hi[k] { p[k] } else { hi[k] };
            }
        }
        accessors.push(Json::Obj(vec![
            ("bufferView", Json::Int(p_view)),
            ("componentType", Json::Int(5126)),
            ("count", Json::Int(nvert as i64)),
            ("type", Json::Str("VEC3".into())),
            ("min", floats(&lo)),
            ("max", floats(&hi)),
        ]));
        accessors.push(Json::Obj(vec![
            ("bufferView", Json::Int(n_view)),
            ("componentType", Json::Int(5126)),
            ("count", Json::Int(nvert as i64)),
            ("type", Json::Str("VEC3".into())),
        ]));
        let a = accessors.len() as i64 - 2;
        for &(idx, i_view) in &split {
            accessors.push(Json::Obj(vec![
                ("bufferView", Json::Int(i_view)),
                ("componentType", Json::Int(5125)),
                ("count", Json::Int(idx.len() as i64)),
                ("type", Json::Str("SCALAR".into())),
            ]));
        }
        let mut attributes = vec![("POSITION", Json::Int(a)), ("NORMAL", Json::Int(a + 1))];
        if m.uvs.len() == nvert * 2 {
            let raw = m.uvs.iter().flat_map(|&v| if v == NO_UV { 0.0 } else { v }.to_le_bytes()).collect();
            let uv_view = view(raw, Some(34962), &mut views);
            attributes.push(("TEXCOORD_0", Json::Int(accessors.len() as i64)));
            accessors.push(Json::Obj(vec![
                ("bufferView", Json::Int(uv_view)),
                ("componentType", Json::Int(5126)),
                ("count", Json::Int(nvert as i64)),
                ("type", Json::Str("VEC2".into())),
            ]));
        }

        let name = match m.name.as_deref() {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => format!("Body{}", gl_meshes.len() + 1),
        };
        let mut primitives = Vec::new();
        for (i, g) in groups.iter().enumerate() {
            let known = g.material.filter(|&w| w < library.len());
            let at = known.and_then(|w| put[w]).unwrap_or_else(|| {
                materials.push(match known {
                    Some(w) => material(&library[w], &mut textures, read, &mut used),
                    None => Json::Obj(vec![
                        ("name", Json::Str(format!("{name} colour"))),
                        (
                            "pbrMetallicRoughness",
                            Json::Obj(vec![
                                ("baseColorFactor", floats(&base_color_factor(m.color.as_deref()))),
                                ("metallicFactor", Json::Float(0.0)),
                                ("roughnessFactor", Json::Float(0.7)),
                            ]),
                        ),
                        ("doubleSided", Json::Bool(false)),
                    ]),
                });
                materials.len() as i64 - 1
            });
            if let Some(w) = known {
                put[w] = Some(at);
            }
            primitives.push(Json::Obj(vec![
                ("attributes", Json::Obj(attributes.clone())),
                ("indices", Json::Int(a + 2 + i as i64)),
                ("material", Json::Int(at)),
            ]));
        }
        gl_meshes.push(Json::Obj(vec![("name", Json::Str(name.clone())), ("primitives", Json::Arr(primitives))]));
        nodes.push(Json::Obj(vec![("name", Json::Str(name)), ("mesh", Json::Int(gl_meshes.len() as i64 - 1))]));
    }

    let children = Json::Arr((1..=nodes.len() as i64).map(Json::Int).collect());
    let matrix = [MM, 0.0, 0.0, 0.0, 0.0, 0.0, -MM, 0.0, 0.0, MM, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    nodes.insert(
        0,
        Json::Obj(vec![("name", Json::Str("FundaCAD".into())), ("matrix", floats(&matrix)), ("children", children)]),
    );
    let any = !gl_meshes.is_empty();
    let held = textures.held();
    let images: Vec<Json> = held
        .values()
        .map(|i| {
            let at = view(i.bytes.clone(), None, &mut views);
            Json::Obj(vec![
                ("name", Json::Str(i.name.clone())),
                ("bufferView", Json::Int(at)),
                ("mimeType", Json::Str(i.kind.into())),
            ])
        })
        .collect();
    let mut required: Vec<&'static str> = Vec::new();
    let rows: Vec<Json> = textures
        .textures
        .keys()
        .map(|(image, repeat)| {
            let sampler = textures.samplers.get_index_of(repeat).map_or(0, |i| i as i64);
            let (source, _, image) = held.get_full(image.as_str()).expect("only read pictures become textures");
            let source = ("source", Json::Int(source as i64));
            if image.kind != "image/webp" {
                return Json::Obj(vec![("sampler", Json::Int(sampler)), source]);
            }
            required = vec!["EXT_texture_webp"];
            let own = Json::Obj(vec![("EXT_texture_webp", Json::Obj(vec![source]))]);
            Json::Obj(vec![("sampler", Json::Int(sampler)), ("extensions", own)])
        })
        .collect();
    if textures.moved {
        used.push("KHR_texture_transform");
    }
    used.extend(&required);
    let mut doc = vec![
        ("asset", Json::Obj(vec![("version", Json::Str("2.0".into())), ("generator", Json::Str("FundaCAD".into()))])),
        ("scene", Json::Int(0)),
        ("scenes", Json::Arr(vec![Json::Obj(vec![("nodes", Json::Arr(vec![Json::Int(0)]))])])),
        ("nodes", Json::Arr(nodes)),
    ];
    if any {
        let total = bin.len() as i64;
        doc.push(("meshes", Json::Arr(gl_meshes)));
        doc.push(("materials", Json::Arr(materials)));
        if !rows.is_empty() {
            let sampler = |repeat: &&str| {
                let wrap = match *repeat {
                    "once" => 33071,
                    "mirror" => 33648,
                    _ => 10497,
                };
                let filters = [("magFilter", 9729), ("minFilter", 9987), ("wrapS", wrap), ("wrapT", wrap)];
                Json::Obj(filters.into_iter().map(|(k, v)| (k, Json::Int(v))).collect())
            };
            doc.push(("samplers", Json::Arr(textures.samplers.keys().map(sampler).collect())));
            doc.push(("images", Json::Arr(images)));
            doc.push(("textures", Json::Arr(rows)));
        }
        doc.push(("accessors", Json::Arr(accessors)));
        doc.push(("bufferViews", Json::Arr(views)));
        doc.push(("buffers", Json::Arr(vec![Json::Obj(vec![("byteLength", Json::Int(total))])])));
    }
    for (key, names) in [("extensionsUsed", used), ("extensionsRequired", required)] {
        if !names.is_empty() {
            doc.push((key, Json::Arr(names.into_iter().map(|n| Json::Str(n.into())).collect())));
        }
    }
    let mut text = String::new();
    Json::Obj(doc).write(&mut text);
    let mut raw_json = text.into_bytes();
    raw_json.extend(std::iter::repeat(b' ').take((4 - raw_json.len() % 4) % 4));

    let total = 12 + 8 + raw_json.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    out.write_all(&MAGIC.to_le_bytes())?;
    out.write_all(&2u32.to_le_bytes())?;
    out.write_all(&(total as u32).to_le_bytes())?;
    out.write_all(&(raw_json.len() as u32).to_le_bytes())?;
    out.write_all(&CHUNK_JSON.to_le_bytes())?;
    out.write_all(&raw_json)?;
    if !bin.is_empty() {
        out.write_all(&(bin.len() as u32).to_le_bytes())?;
        out.write_all(&CHUNK_BIN.to_le_bytes())?;
        out.write_all(&bin)?;
    }
    out.flush()
}

pub fn write_file(meshes: &[GlbMesh<'_>], path: &Path) -> io::Result<()> {
    write(meshes, io::BufWriter::new(std::fs::File::create(path)?))
}
