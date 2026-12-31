//! glTF triangles, binary or text, world placed, in Z up millimetres: what mesh_import's `_read_glb` gets from
//! `RWGltf_CafReader`, which the static kernel is built without (it needs RapidJSON).

use std::borrow::Cow;
use std::path::Path;

use fundacad_protocol::body::NO_UV;
use serde_json::Value;

use super::scene::{self, Astray, Material, Mesh, Picture, Pictures, Scene, BARE};

type Mat4 = [f64; 16];

const MAX_INDICES: usize = 3 * super::scan::MAX_SCAN_TRIANGLES as usize;
const MAX_VERTICES: usize = MAX_INDICES;

const IDENTITY: Mat4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Column major, as glTF stores it.
fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

fn floats(v: Option<&Value>) -> Option<Vec<f64>> {
    v?.as_array()?.iter().map(Value::as_f64).collect()
}

fn local_matrix(node: &Value) -> Mat4 {
    if let Some(m) = floats(node.get("matrix")).filter(|m| m.len() == 16) {
        let mut out = [0.0; 16];
        out.copy_from_slice(&m);
        return out;
    }
    let t = floats(node.get("translation")).filter(|t| t.len() == 3).unwrap_or_else(|| vec![0.0; 3]);
    let q = floats(node.get("rotation")).filter(|q| q.len() == 4).unwrap_or_else(|| vec![0.0, 0.0, 0.0, 1.0]);
    let s = floats(node.get("scale")).filter(|s| s.len() == 3).unwrap_or_else(|| vec![1.0; 3]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [
        r[0] * s[0],
        r[1] * s[0],
        r[2] * s[0],
        0.0,
        r[3] * s[1],
        r[4] * s[1],
        r[5] * s[1],
        0.0,
        r[6] * s[2],
        r[7] * s[2],
        r[8] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

struct Doc<'a> {
    json: &'a Value,
    buffers: &'a [Cow<'a, [u8]>],
}

impl Doc<'_> {
    fn arr(&self, key: &str) -> &[Value] {
        self.json.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }

    /// An accessor's elements as f64 rows of `width`, refused past `limit` rows.
    fn accessor(&self, index: usize, width: usize, limit: usize) -> Result<Vec<f64>, String> {
        let bad = || "couldn't read this glTF file, it may be corrupt or not a .glb".to_string();
        let acc = self.arr("accessors").get(index).ok_or_else(bad)?;
        let count = acc.get("count").and_then(Value::as_u64).ok_or_else(bad)?;
        if count > limit as u64 {
            return Err(super::scan::too_dense_for_a_scan(count / 3));
        }
        let count = count as usize;
        let kind = acc.get("componentType").and_then(Value::as_u64).ok_or_else(bad)?;
        let mut rows = if acc.get("bufferView").is_some() {
            self.rows(acc, kind, width, count)?
        } else {
            // Zero filled, so no larger than the buffers could have held it.
            let held: usize = self.buffers.iter().map(|b| b.len()).sum();
            if count.checked_mul(component_size(kind).ok_or_else(bad)? * width).is_none_or(|n| n > held) {
                return Err(bad());
            }
            vec![0.0; count * width]
        };
        if let Some(sparse) = acc.get("sparse") {
            let part = |key: &str| sparse.get(key).ok_or_else(bad);
            let changed = sparse.get("count").and_then(Value::as_u64).filter(|n| *n <= count as u64);
            let changed = changed.ok_or_else(bad)? as usize;
            let at = part("indices")?;
            let index_kind = at.get("componentType").and_then(Value::as_u64).ok_or_else(bad)?;
            let at = self.rows(at, index_kind, 1, changed)?;
            let values = self.rows(part("values")?, kind, width, changed)?;
            for (i, v) in at.into_iter().zip(values.chunks_exact(width)) {
                let i = i as usize * width;
                rows.get_mut(i..i + width).ok_or_else(bad)?.copy_from_slice(v);
            }
        }
        if acc.get("normalized").and_then(Value::as_bool) == Some(true) {
            let whole = match kind {
                5120 => 127.0,
                5121 => 255.0,
                5122 => 32767.0,
                5123 => 65535.0,
                _ => 1.0,
            };
            rows.iter_mut().for_each(|v| *v = (*v / whole).max(-1.0));
        }
        Ok(rows)
    }

    /// `count` rows of `width` components from the buffer view `source` names.
    fn rows(&self, source: &Value, kind: u64, width: usize, count: usize) -> Result<Vec<f64>, String> {
        let bad = || "couldn't read this glTF file, it may be corrupt or not a .glb".to_string();
        let size = component_size(kind).ok_or_else(bad)?;
        let view_index = source.get("bufferView").and_then(Value::as_u64).ok_or_else(bad)?;
        let view = self.arr("bufferViews").get(view_index as usize).ok_or_else(bad)?;
        let buffer = view.get("buffer").and_then(Value::as_u64).unwrap_or(0) as usize;
        let bin = self
            .buffers
            .get(buffer)
            .ok_or_else(|| format!("this glTF refers to buffer {buffer}, which it does not carry"))?;
        let element = size * width;
        let stride = match view.get("byteStride") {
            None => element,
            Some(s) => usize::try_from(s.as_u64().ok_or_else(bad)?).map_err(|_| bad())?,
        };
        if stride < element {
            return Err(bad());
        }
        let offset = |v: &Value| usize::try_from(v.get("byteOffset").and_then(Value::as_u64).unwrap_or(0));
        let start = offset(view).ok().zip(offset(source).ok()).and_then(|(a, b)| a.checked_add(b)).ok_or_else(bad)?;
        if count > 0 {
            let end =
                (count - 1).checked_mul(stride).and_then(|e| e.checked_add(start)).and_then(|e| e.checked_add(element));
            if end.is_none_or(|e| e > bin.len()) {
                return Err(bad());
            }
        }
        let mut out = Vec::with_capacity(count * width);
        for i in 0..count {
            for c in 0..width {
                let at = start + i * stride + c * size;
                let b = &bin[at..at + size];
                out.push(match kind {
                    5126 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    5123 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                    5122 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                    5121 => f64::from(b[0]),
                    _ => f64::from(b[0] as i8),
                });
            }
        }
        Ok(out)
    }
}

fn component_size(kind: u64) -> Option<usize> {
    match kind {
        5120 | 5121 => Some(1),
        5122 | 5123 => Some(2),
        5125 | 5126 => Some(4),
        _ => None,
    }
}

/// Refuses a file whose shape is packed in a way this reader does not know, looks and lights may be missing.
fn check_extensions(json: &Value) -> Result<(), String> {
    const LOOKS: [&str; 6] =
        ["KHR_materials_", "KHR_texture_", "KHR_lights_", "KHR_animation_", "EXT_texture_", "MSFT_texture_"];
    let required = json.get("extensionsRequired").and_then(Value::as_array);
    for name in required.into_iter().flatten().filter_map(Value::as_str) {
        if name.contains("draco") || name.contains("meshopt") {
            return Err(format!(
                "this glTF file is compressed ({name}), save it again without mesh compression to import it"
            ));
        }
        if name != "KHR_mesh_quantization" && !LOOKS.iter().any(|l| name.starts_with(l)) {
            return Err(format!("this glTF file needs '{name}', which the import can't read"));
        }
    }
    Ok(())
}

/// A GLB's JSON chunk and its BIN chunk, which stands for buffer 0.
pub fn split_glb(data: &[u8]) -> Result<(Value, &[u8]), String> {
    let bad = || "couldn't read this glTF file, it may be corrupt or not a .glb".to_string();
    if data.len() < 20 || data[0..4] != *b"glTF" {
        return Err(bad());
    }
    let jlen = u32::from_le_bytes(data[12..16].try_into().map_err(|_| bad())?) as usize;
    let json: Value = serde_json::from_slice(data.get(20..20 + jlen).ok_or_else(bad)?).map_err(|_| bad())?;
    let mut at = 20 + jlen;
    let mut bin: &[u8] = &[];
    while at + 8 <= data.len() {
        let len = u32::from_le_bytes(data[at..at + 4].try_into().map_err(|_| bad())?) as usize;
        let kind = &data[at + 4..at + 8];
        let body = data.get(at + 8..at + 8 + len).ok_or_else(bad)?;
        if kind == b"BIN\0" {
            bin = body;
            break;
        }
        at += 8 + len;
    }
    Ok((json, bin))
}

pub fn read_glb(data: &[u8], mm_per_unit: f64) -> Result<(Vec<f64>, Vec<u32>), String> {
    let (json, bin) = split_glb(data)?;
    read_gltf(&json, &[Cow::Borrowed(bin)], mm_per_unit)
}

/// A buffer `uri` of a .gltf in `dir`: inline base64, or a file in that
/// folder or below it, never one elsewhere.
fn buffer_bytes(uri: &str, dir: &Path, budget: &mut u64) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    if let Some(rest) = uri.strip_prefix("data:") {
        let (_, b64) = rest.split_once(";base64,").ok_or("this glTF has an inline buffer that is not base64")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|_| "this glTF has an inline buffer that is not valid base64".to_string())?;
        *budget = budget.saturating_sub(bytes.len() as u64);
        return Ok(bytes);
    }
    let outside = || format!("this glTF reads its buffer '{uri}' from outside the file's folder, which is refused");
    let missing = |e: std::io::Error| format!("this glTF's buffer file '{uri}' could not be read next to it ({e})");
    let real = scene::beside_uri(dir, uri).map_err(|e| match e {
        Astray::Outside => outside(),
        Astray::Missing(e) => missing(e),
    })?;
    let len = std::fs::metadata(&real).map_err(missing)?.len();
    if len > *budget {
        return Err(format!(
            "this glTF's buffers are too large to import (limit {} MiB)",
            super::limits::current().file_bytes / (1024 * 1024)
        ));
    }
    *budget -= len;
    std::fs::read(&real).map_err(missing)
}

/// A text .gltf and the buffers it names.
pub fn load_gltf(path: &Path) -> Result<(Value, Vec<Cow<'static, [u8]>>), String> {
    let text = std::fs::read(path).map_err(|e| e.to_string())?;
    let json: Value =
        serde_json::from_slice(&text).map_err(|_| "couldn't read this glTF file, it is not glTF JSON".to_string())?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut budget = super::limits::current().file_bytes;
    let mut buffers = Vec::new();
    for b in json.get("buffers").and_then(Value::as_array).into_iter().flatten() {
        let uri = b
            .get("uri")
            .and_then(Value::as_str)
            .ok_or("this glTF has a buffer without a uri, only a .glb carries one inside")?;
        buffers.push(Cow::Owned(buffer_bytes(uri, dir, &mut budget)?));
    }
    Ok((json, buffers))
}

pub fn read_gltf(json: &Value, buffers: &[Cow<'_, [u8]>], mm_per_unit: f64) -> Result<(Vec<f64>, Vec<u32>), String> {
    let mesh = read_mesh(json, buffers, mm_per_unit)?;
    Ok((mesh.pos, mesh.idx))
}

/// Every triangle primitive of the default scene, node transforms applied,
/// then metres scaled by `mm_per_unit` and Y up turned Z up.
pub fn read_mesh(json: &Value, buffers: &[Cow<'_, [u8]>], mm_per_unit: f64) -> Result<Mesh, String> {
    let bad = || "couldn't read this glTF file, it may be corrupt or not a .glb".to_string();
    check_extensions(json)?;
    let doc = Doc { json, buffers };

    let nodes = doc.arr("nodes");
    let roots: Vec<usize> =
        match doc.arr("scenes").get(doc.json.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize) {
            Some(scene) => scene
                .get("nodes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_u64())
                .map(|n| n as usize)
                .collect(),
            None => {
                let children: std::collections::HashSet<u64> = nodes
                    .iter()
                    .flat_map(|n| {
                        n.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64)
                    })
                    .collect();
                (0..nodes.len()).filter(|i| !children.contains(&(*i as u64))).collect()
            }
        };

    let mut out = Mesh::default();
    let Mesh { pos, idx, uv, normals, worn, .. } = &mut out;
    // A spec glTF reaches each node once; a little slack keeps sloppy exporters importing.
    let mut visits_left = nodes.len().saturating_mul(4).max(1024);
    // Every primitive that adds geometry adds a triangle, so the index cap already bounds a real file.
    let mut primitives_left = super::scan::MAX_SCAN_TRIANGLES;
    if roots.len() > visits_left {
        return Err("this glTF places its nodes under too many parents to import".into());
    }
    let mut stack: Vec<(usize, Mat4, usize)> = roots.into_iter().rev().map(|r| (r, IDENTITY, 0)).collect();
    while let Some((n, parent, depth)) = stack.pop() {
        if depth > 64 {
            return Err(bad());
        }
        visits_left =
            visits_left.checked_sub(1).ok_or("this glTF places its nodes under too many parents to import")?;
        let node = nodes.get(n).ok_or_else(bad)?;
        let world = mul(&parent, &local_matrix(node));
        if let Some(mesh) = node.get("mesh").and_then(Value::as_u64).and_then(|m| doc.arr("meshes").get(m as usize)) {
            for prim in mesh.get("primitives").and_then(Value::as_array).into_iter().flatten() {
                primitives_left =
                    primitives_left.checked_sub(1).ok_or("this glTF places too many mesh primitives to import")?;
                if prim.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 {
                    continue;
                }
                let held = |key: &str| prim.get("attributes").and_then(|a| a.get(key)).and_then(Value::as_u64);
                let Some(p) = held("POSITION") else {
                    continue;
                };
                let material = prim.get("material").and_then(Value::as_u64);
                let points = doc.accessor(p as usize, 3, MAX_VERTICES - pos.len() / 3)?;
                let nvert = points.len() / 3;
                let base = u32::try_from(pos.len() / 3).map_err(|_| bad())?;
                for v in points.chunks_exact(3) {
                    let x = world[0] * v[0] + world[4] * v[1] + world[8] * v[2] + world[12];
                    let y = world[1] * v[0] + world[5] * v[1] + world[9] * v[2] + world[13];
                    let z = world[2] * v[0] + world[6] * v[1] + world[10] * v[2] + world[14];
                    pos.extend([x * mm_per_unit, -z * mm_per_unit, y * mm_per_unit]);
                }
                let tris: Vec<u32> = match prim.get("indices").and_then(Value::as_u64) {
                    Some(i) => {
                        doc.accessor(i as usize, 1, MAX_INDICES - idx.len())?.into_iter().map(|v| v as u32).collect()
                    }
                    None if nvert > MAX_INDICES - idx.len() => {
                        return Err(super::scan::too_dense_for_a_scan(nvert as u64 / 3))
                    }
                    None => (0..nvert as u32).collect(),
                };
                if tris.iter().any(|&t| t as usize >= nvert) {
                    return Err(bad());
                }
                let mirrored = determinant(&world) < 0.0;
                for t in tris.chunks_exact(3) {
                    let t = if mirrored { [t[0], t[2], t[1]] } else { [t[0], t[1], t[2]] };
                    idx.extend(t.map(|t| t + base));
                }
                worn.resize(idx.len() / 3, material.and_then(|m| u32::try_from(m).ok()).unwrap_or(BARE));
                let set = texture_set(&doc, material);
                if let Some(t) = held(&format!("TEXCOORD_{set}")) {
                    let coords = doc.accessor(t as usize, 2, MAX_VERTICES)?;
                    if coords.len() != nvert * 2 {
                        return Err(bad());
                    }
                    let whole = match doc.arr("accessors")[t as usize].get("componentType").and_then(Value::as_u64) {
                        Some(5121) => 255.0,
                        Some(5123) => 65535.0,
                        _ => 1.0,
                    };
                    uv.resize(base as usize * 2, NO_UV);
                    uv.extend(coords.iter().map(|v| (v / whole) as f32));
                }
                if let Some(n) = held("NORMAL") {
                    let given = doc.accessor(n as usize, 3, MAX_VERTICES)?;
                    if given.len() != nvert * 3 {
                        return Err(bad());
                    }
                    normals.resize(base as usize * 3, 0.0);
                    for n in given.chunks_exact(3) {
                        let [x, y, z] = turned(&world, [n[0], n[1], n[2]]);
                        normals.extend([x as f32, -z as f32, y as f32]);
                    }
                }
            }
        }
        let children = node.get("children").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        // Every queued child costs a visit when it is popped, so the queue never outgrows the budget.
        if stack.len().saturating_add(children.len()) > visits_left {
            return Err("this glTF places its nodes under too many parents to import".into());
        }
        for c in children.iter().rev() {
            if let Some(c) = c.as_u64() {
                stack.push((c as usize, world, depth + 1));
            }
        }
    }
    if idx.is_empty() {
        return Err("no geometry found in the glTF file".into());
    }
    let nvert = pos.len() / 3;
    if !uv.is_empty() {
        uv.resize(nvert * 2, NO_UV);
    }
    if !normals.is_empty() {
        normals.resize(nvert * 3, 0.0);
    }
    Ok(out)
}

fn cofactors(m: &Mat4) -> [[f64; 3]; 3] {
    let c =
        |r1: usize, c1: usize, r2: usize, c2: usize| m[c1 * 4 + r1] * m[c2 * 4 + r2] - m[c2 * 4 + r1] * m[c1 * 4 + r2];
    [
        [c(1, 1, 2, 2), c(1, 2, 2, 0), c(1, 0, 2, 1)],
        [c(2, 1, 0, 2), c(2, 2, 0, 0), c(2, 0, 0, 1)],
        [c(0, 1, 1, 2), c(0, 2, 1, 0), c(0, 0, 1, 1)],
    ]
}

fn determinant(m: &Mat4) -> f64 {
    let c = cofactors(m)[0];
    m[0] * c[0] + m[4] * c[1] + m[8] * c[2]
}

/// A normal through `m`, a unit vector or zero when it has no direction left.
fn turned(m: &Mat4, n: [f64; 3]) -> [f64; 3] {
    let sign = if determinant(m) < 0.0 { -1.0 } else { 1.0 };
    let v = cofactors(m).map(|r| sign * (r[0] * n[0] + r[1] * n[1] + r[2] * n[2]));
    let len = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if len > 0.0 && len.is_finite() {
        v.map(|x| x / len)
    } else {
        [0.0; 3]
    }
}

const SLOTS: [(&str, &[&str]); 4] = [
    ("baseColor", &["pbrMetallicRoughness", "baseColorTexture"]),
    ("metalRough", &["pbrMetallicRoughness", "metallicRoughnessTexture"]),
    ("normal", &["normalTexture"]),
    ("emission", &["emissiveTexture"]),
];

fn at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, k| v.get(k))
}

/// The set of texture coordinates the first picture of `material` uses, a mesh carries one here.
fn texture_set(doc: &Doc, material: Option<u64>) -> u64 {
    let material = material.and_then(|m| doc.arr("materials").get(m as usize));
    let info = material.and_then(|m| SLOTS.iter().find_map(|(_, path)| at(m, path)));
    info.map_or(0, set_of)
}

fn set_of(info: &Value) -> u64 {
    let moved = at(info, &["extensions", "KHR_texture_transform", "texCoord"]);
    moved.or(info.get("texCoord")).and_then(Value::as_u64).unwrap_or(0)
}

/// The triangles with their materials, the pictures put in the store.
pub fn read_scene(json: &Value, buffers: &[Cow<'_, [u8]>], mesh: Mesh, pictures: &mut Pictures<'_>) -> Scene {
    let doc = Doc { json, buffers };
    let mut out = Scene { mesh, ..Scene::default() };
    let worn: std::collections::HashSet<u32> = out.mesh.worn.iter().copied().collect();
    let (mut other_set, mut cut_out) = (false, false);
    for (i, m) in doc.arr("materials").iter().enumerate() {
        let mut row = Material::default();
        if worn.contains(&(i as u32)) {
            material(&doc, m, i, pictures, &mut row, &mut other_set);
            cut_out |=
                m.get("alphaMode").is_some_and(|a| a != "OPAQUE") && row.pictures.iter().any(|p| p.slot == "baseColor");
        }
        out.materials.push(row);
    }
    if other_set {
        out.notes.push("Pictures that use a second set of texture coordinates were left out".into());
    }
    if cut_out {
        out.notes.push("A picture that cuts holes into a surface is drawn without the holes".into());
    }
    out.notes.extend(pictures.note());
    out
}

fn material(doc: &Doc, m: &Value, i: usize, pictures: &mut Pictures<'_>, row: &mut Material, other_set: &mut bool) {
    let name = m.get("name").and_then(Value::as_str).map(super::clean).filter(|n| !n.is_empty());
    row.name = name.unwrap_or_else(|| format!("Material {}", i + 1));
    let number = |path: &[&str], default: f64| at(m, path).and_then(Value::as_f64).unwrap_or(default);
    let three = |path: &[&str], default: f64| {
        let v = floats(at(m, path)).filter(|v| v.len() >= 3).unwrap_or_else(|| vec![default; 4]);
        ([v[0], v[1], v[2]], v.get(3).copied().unwrap_or(1.0))
    };
    let (base, alpha) = three(&["pbrMetallicRoughness", "baseColorFactor"], 1.0);
    row.color(base.map(scene::srgb));
    row.set("metalness", number(&["pbrMetallicRoughness", "metallicFactor"], 1.0));
    row.set("roughness", number(&["pbrMetallicRoughness", "roughnessFactor"], 1.0));
    if m.get("alphaMode").is_some_and(|a| a == "BLEND") && alpha < 1.0 {
        row.set("opacity", alpha);
    }
    for (key, ext, field) in [
        ("transmissionWeight", "KHR_materials_transmission", "transmissionFactor"),
        ("ior", "KHR_materials_ior", "ior"),
        ("clearcoat", "KHR_materials_clearcoat", "clearcoatFactor"),
        ("clearcoatRoughness", "KHR_materials_clearcoat", "clearcoatRoughnessFactor"),
    ] {
        if let Some(v) = at(m, &["extensions", ext, field]).and_then(Value::as_f64) {
            row.set(key, v);
        }
    }
    let glow = three(&["emissiveFactor"], 0.0).0;
    row.glow(glow, number(&["extensions", "KHR_materials_emissive_strength", "emissiveStrength"], 1.0));
    let glows = row.fields.contains_key("emissive");
    let set = texture_set(doc, Some(i as u64));
    for (slot, path) in SLOTS {
        let Some(info) = at(m, path) else { continue };
        if slot == "emission" && !glows {
            continue;
        }
        if set_of(info) != set {
            *other_set = true;
            continue;
        }
        let index = |v: Option<&Value>| v.and_then(Value::as_u64).map(|v| v as usize);
        let Some(texture) = index(info.get("index")).and_then(|t| doc.arr("textures").get(t)) else { continue };
        let webp = at(texture, &["extensions", "EXT_texture_webp", "source"]);
        let Some(image) = index(texture.get("source").or(webp)) else { continue };
        let Some((hash, name)) = picture(doc, image, pictures) else { continue };
        let mut p = Picture::new(slot, hash, name);
        let two = |key: &str, default: f64| {
            let v = floats(at(info, &["extensions", "KHR_texture_transform", key])).filter(|v| v.len() == 2);
            v.map_or([default; 2], |v| [v[0], v[1]])
        };
        (p.offset, p.scale) = (two("offset", 0.0), two("scale", 1.0));
        p.turn = at(info, &["extensions", "KHR_texture_transform", "rotation"]).and_then(Value::as_f64).unwrap_or(0.0);
        p.strength = info.get("scale").and_then(Value::as_f64).unwrap_or(1.0);
        let wrap = index(texture.get("sampler")).and_then(|s| doc.arr("samplers").get(s)?.get("wrapS")?.as_u64());
        p.repeat = match wrap {
            Some(33071) => "once",
            Some(33648) => "mirror",
            _ => "tile",
        };
        row.pictures.push(p);
    }
}

fn picture(doc: &Doc, index: usize, pictures: &mut Pictures<'_>) -> Option<(String, String)> {
    use base64::Engine as _;
    let image = doc.arr("images").get(index)?;
    let uri = image.get("uri").and_then(Value::as_str);
    let name = image.get("name").and_then(Value::as_str).map(super::clean).filter(|n| !n.is_empty());
    let file = uri.filter(|u| !u.starts_with("data:"));
    let name = name.or_else(|| file.map(super::clean)).unwrap_or_else(|| format!("Picture {}", index + 1));
    let key = format!("#{index}");
    let hash = match (uri, file) {
        (_, Some(file)) => pictures.named(file),
        (Some(data), None) => pictures.inside(&key, &name, || {
            let b64 = data.split_once(";base64,")?.1;
            base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()
        }),
        (None, None) => pictures.inside(&key, &name, || {
            let view = doc.arr("bufferViews").get(image.get("bufferView")?.as_u64()? as usize)?;
            let number = |k: &str, or: u64| view.get(k).map_or(Some(or), Value::as_u64);
            let from = usize::try_from(number("byteOffset", 0)?).ok()?;
            let len = usize::try_from(number("byteLength", u64::MAX)?).ok()?;
            let bin = doc.buffers.get(number("buffer", 0)? as usize)?;
            Some(bin.get(from..from.checked_add(len)?)?.to_vec())
        }),
    };
    Some((hash?, name))
}

/// The largest side of the points' bounding box.
pub fn max_extent(pos: &[f64]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in pos.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max)
}
