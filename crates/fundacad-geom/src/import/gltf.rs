//! glTF triangles, binary or text, world placed, in Z up millimetres: what mesh_import's `_read_glb` gets from
//! `RWGltf_CafReader`, which the static kernel is built without (it needs RapidJSON).

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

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

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex =
            b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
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
    let rel = percent_decode(uri).replace('\\', "/");
    if rel.contains(':') || rel.starts_with('/') {
        return Err(outside());
    }
    let mut clean = PathBuf::new();
    for c in Path::new(&rel).components() {
        match c {
            Component::Normal(p) => clean.push(p),
            Component::CurDir => {}
            Component::ParentDir if clean.pop() => {}
            _ => return Err(outside()),
        }
    }
    let missing = |e: std::io::Error| format!("this glTF's buffer file '{uri}' could not be read next to it ({e})");
    let real = dir.join(&clean).canonicalize().map_err(missing)?;
    if !real.starts_with(dir.canonicalize().map_err(missing)?) {
        return Err(outside());
    }
    let len = std::fs::metadata(&real).map_err(missing)?.len();
    if len > *budget {
        return Err(format!(
            "this glTF's buffers are too large to import (limit {} MiB)",
            super::MAX_IMPORT_FILE_BYTES / (1024 * 1024)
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
    let mut budget = super::MAX_IMPORT_FILE_BYTES;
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

/// Every triangle primitive of the default scene, node transforms applied,
/// then metres scaled by `mm_per_unit` and Y up turned Z up.
pub fn read_gltf(json: &Value, buffers: &[Cow<'_, [u8]>], mm_per_unit: f64) -> Result<(Vec<f64>, Vec<u32>), String> {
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

    let mut pos = Vec::new();
    let mut idx = Vec::new();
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
                let Some(p) = prim.get("attributes").and_then(|a| a.get("POSITION")).and_then(Value::as_u64) else {
                    continue;
                };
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
                idx.extend(tris[..tris.len() / 3 * 3].iter().map(|t| t + base));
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
    Ok((pos, idx))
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
