//! Wavefront OBJ with its material library, both read here: triangles with their texture coordinates, normals and
//! `usemtl` groups, and the materials and pictures of the .mtl files in the same folder.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use opencascade::primitives::Shape;

use super::blobstore::BlobStore;
use super::mesh::{self, MAX_IMPORT_TRIANGLES};
use super::scene::{self, Material, Mesh, Picture, Pictures, Scene, BARE};
use super::Imported;

const MAX_LIBRARY_BYTES: u64 = 16 * 1024 * 1024;

pub struct Obj {
    pub mesh: Mesh,
    /// Material names by the index triangles wear.
    pub materials: Vec<String>,
    pub libraries: Vec<String>,
}

pub fn obj_triangles(text: &str) -> Result<(Vec<f64>, Vec<u32>), String> {
    let mesh = parse(text)?.mesh;
    Ok((mesh.pos, mesh.idx))
}

/// Where in a table of `held` entries a written index points, from the end when negative.
fn place(s: &str, held: usize) -> Result<i64, String> {
    let i: i64 = s.parse().map_err(|_| format!("invalid literal for int() with base 10: '{s}'"))?;
    Ok(if i > 0 { i - 1 } else { held as i64 + i })
}

pub fn parse(text: &str) -> Result<Obj, String> {
    let mut out = Obj { mesh: Mesh::default(), materials: Vec::new(), libraries: Vec::new() };
    let Mesh { pos, uv, normals, worn, .. } = &mut out.mesh;
    let mut tris: Vec<[i64; 3]> = Vec::new();
    let mut wearing = BARE;
    let mut names: HashMap<String, u32> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let (kind, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let mut fields = rest.split_whitespace();
        match kind {
            "v" => {
                if let (Some(x), Some(y), Some(z)) = (fields.next(), fields.next(), fields.next()) {
                    let f = |s: &str| s.parse::<f64>().map_err(|_| format!("could not convert string to float: '{s}'"));
                    pos.extend([f(x)?, f(y)?, f(z)?]);
                }
            }
            "vt" => {
                let mut f = || fields.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let (u, v) = (f(), f());
                uv.extend([u, 1.0 - v]);
            }
            "vn" => {
                let mut f = || fields.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                normals.extend([f(), f(), f()]);
            }
            "usemtl" => {
                let name = rest.trim().to_string();
                let next = names.len() as u32;
                wearing = *names.entry(name.clone()).or_insert_with(|| {
                    out.materials.push(name);
                    next
                });
            }
            "mtllib" => out.libraries.push(rest.trim().to_string()),
            "f" => {
                let mut corners: Vec<[i64; 3]> = Vec::new();
                for tok in fields {
                    let mut parts = tok.split('/');
                    let first = parts.next().unwrap_or("");
                    if first.is_empty() {
                        continue;
                    }
                    let v = place(first, pos.len() / 3)?;
                    // Coordinates or a normal that do not exist cost the corner those, not the file its geometry.
                    let mut other = |held: usize| {
                        let i = parts.next().filter(|s| !s.is_empty()).and_then(|s| place(s, held).ok());
                        i.filter(|&i| i >= 0 && i < held as i64).unwrap_or(-1)
                    };
                    corners.push([v, other(uv.len() / 2), other(normals.len() / 3)]);
                }
                let fan = corners.len().saturating_sub(2) as u64;
                if (tris.len() / 3) as u64 + fan > super::scan::MAX_SCAN_TRIANGLES {
                    return Err(super::scan::too_dense_for_a_scan((tris.len() / 3) as u64 + fan));
                }
                for k in 1..corners.len().saturating_sub(1) {
                    tris.extend([corners[0], corners[k], corners[k + 1]]);
                    worn.push(wearing);
                }
            }
            _ => {}
        }
    }
    if pos.is_empty() || tris.is_empty() {
        return Err("no triangles found in the OBJ file".into());
    }
    let n = (pos.len() / 3) as i64;
    if tris.iter().any(|t| t[0] < 0 || t[0] >= n) {
        return Err("the OBJ file references vertices that do not exist".into());
    }
    let table = |k: usize, blank: u32| {
        tris.iter()
            .any(|t| t[k] >= 0)
            .then(|| tris.iter().map(|t| if t[k] < 0 { blank } else { t[k] as u32 }).collect::<Vec<u32>>())
    };
    let uv_idx = table(1, (uv.len() / 2) as u32);
    let normal_idx = table(2, (normals.len() / 3) as u32);
    match uv_idx {
        Some(_) => uv.extend([fundacad_protocol::body::NO_UV; 2]),
        None => uv.clear(),
    }
    match normal_idx {
        Some(_) => normals.extend([0.0; 3]),
        None => normals.clear(),
    }
    out.mesh.idx = tris.iter().map(|t| t[0] as u32).collect();
    (out.mesh.uv_idx, out.mesh.normal_idx) = (uv_idx, normal_idx);
    Ok(out)
}

/// One `map_...` line: its options and the file they are followed by, which may hold spaces.
struct Map<'a> {
    file: &'a str,
    offset: [f64; 2],
    scale: [f64; 2],
    strength: f64,
    clamp: bool,
}

fn map(mut rest: &str) -> Map<'_> {
    let mut m = Map { file: "", offset: [0.0; 2], scale: [1.0; 2], strength: 1.0, clamp: false };
    let next = |s: &mut &str| {
        let t = s.trim_start();
        let (word, left) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
        let word = word.to_string();
        *s = left;
        word
    };
    loop {
        rest = rest.trim();
        if !rest.starts_with('-') {
            break;
        }
        let option = next(&mut rest);
        match option.as_str() {
            "-o" | "-s" | "-t" => {
                let mut v = Vec::new();
                while v.len() < 3 {
                    let mut ahead = rest;
                    let Ok(n) = next(&mut ahead).parse::<f64>() else { break };
                    v.push(n);
                    rest = ahead;
                }
                let pair = |or: f64| [v.first().copied().unwrap_or(or), v.get(1).copied().unwrap_or(or)];
                match option.as_str() {
                    "-o" => m.offset = pair(0.0),
                    "-s" => m.scale = pair(1.0),
                    _ => {}
                }
            }
            "-mm" => {
                next(&mut rest);
                next(&mut rest);
            }
            "-bm" => m.strength = next(&mut rest).parse().unwrap_or(1.0),
            "-clamp" => m.clamp = next(&mut rest) == "on",
            _ => {
                next(&mut rest);
            }
        }
    }
    m.file = rest;
    m
}

/// The materials `wanted` names, in that order, from the libraries of the file. One that is in none keeps its name
/// and a neutral color, so its group can still be told apart.
fn library(texts: &[String], wanted: &[String], pictures: &mut Pictures<'_>, notes: &mut Vec<String>) -> Vec<Material> {
    let at: HashMap<&str, usize> = wanted.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    let mut out: Vec<Material> = wanted
        .iter()
        .map(|n| {
            let name = super::clean(n);
            let mut m =
                Material { name: if name.is_empty() { "Material".into() } else { name }, ..Material::default() };
            m.color([0xc8; 3]);
            m
        })
        .collect();
    let mut cut_out = false;
    for text in texts {
        let mut current: Option<usize> = None;
        let mut seen: HashSet<usize> = HashSet::new();
        for line in text.lines() {
            let line = line.trim();
            let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if key == "newmtl" {
                current = at.get(rest.trim()).copied().filter(|&i| seen.insert(i));
                continue;
            }
            let Some(m) = current.map(|i| &mut out[i]) else { continue };
            let numbers: Vec<f64> = rest.split_whitespace().map_while(|s| s.parse().ok()).collect();
            let one = numbers.first().copied();
            let color = || (numbers.len() >= 3).then(|| [numbers[0], numbers[1], numbers[2]]);
            let slot = match key.to_ascii_lowercase().as_str() {
                "kd" => {
                    if let Some(c) = color() {
                        m.color(mesh::unit_color(c));
                    }
                    continue;
                }
                "ke" => {
                    if let Some(c) = color() {
                        m.glow(c, 1.0);
                    }
                    continue;
                }
                "ns" => {
                    if let Some(n) = one.filter(|_| !m.fields.contains_key("roughness")) {
                        m.set("roughness", (2.0 / (n.max(0.0) + 2.0)).sqrt());
                    }
                    continue;
                }
                "pr" => {
                    one.into_iter().for_each(|n| m.set("roughness", n));
                    continue;
                }
                "pm" => {
                    one.into_iter().for_each(|n| m.set("metalness", n));
                    continue;
                }
                "ni" => {
                    one.filter(|n| *n > 1.0).into_iter().for_each(|n| m.set("ior", n));
                    continue;
                }
                "d" => {
                    one.filter(|n| *n < 1.0).into_iter().for_each(|n| m.set("opacity", n));
                    continue;
                }
                "map_kd" => "baseColor",
                "map_pr" => "roughness",
                "map_pm" => "metallic",
                "map_ke" => "emission",
                "norm" | "map_kn" => "normal",
                "map_bump" | "bump" => "bump",
                "map_d" => {
                    cut_out = true;
                    continue;
                }
                _ => continue,
            };
            let read = map(rest);
            // Many writers put a normal map where the format has a height map, only its name tells.
            let lower = read.file.to_lowercase();
            let slot = if slot == "bump" && ["norm", "nrm", "_n."].iter().any(|w| lower.contains(w)) {
                "normal"
            } else {
                slot
            };
            if read.file.is_empty() || m.pictures.iter().any(|p| p.slot == slot) {
                continue;
            }
            let Some(hash) = pictures.named(read.file) else { continue };
            let bare = read.file.rsplit(['/', '\\']).next().unwrap_or(read.file);
            let mut p = Picture::new(slot, hash, super::clean(bare));
            // The file counts v up from the bottom of the picture.
            p.scale = read.scale;
            p.offset = [read.offset[0], 1.0 - read.scale[1] - read.offset[1]];
            p.strength = read.strength;
            p.repeat = if read.clamp { "once" } else { "tile" };
            if slot == "emission" && !m.fields.contains_key("emissive") {
                m.glow([1.0; 3], 1.0);
            }
            m.pictures.push(p);
        }
    }
    if cut_out {
        notes.push("A picture that cuts holes into a surface is drawn without the holes".into());
    }
    out
}

/// An editable solid when possible, otherwise a reference scan for dense, curved and textured meshes.
pub fn read_obj(path: &Path, store: &BlobStore) -> Result<Imported, String> {
    let read = parse(&String::from_utf8_lossy(&std::fs::read(path).map_err(|e| e.to_string())?))?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let (mut texts, mut lost) = (Vec::new(), Vec::new());
    for name in read.libraries.iter().take(16) {
        let found = scene::beside(dir, name).ok();
        let small =
            |p: &std::path::PathBuf| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_LIBRARY_BYTES);
        match found.filter(small).and_then(|p| std::fs::read(p).ok()) {
            Some(data) => texts.push(String::from_utf8_lossy(&data).into_owned()),
            None => lost.push(super::clean(name)),
        }
    }
    let mut out = Scene { mesh: read.mesh, ..Scene::default() };
    if !lost.is_empty() && !read.materials.is_empty() {
        out.notes.push(format!(
            "Its material file was not found next to it, so its materials came in gray: {}",
            lost.join(", ")
        ));
    }
    let mut pictures = Pictures::new(store, path);
    out.materials = library(&texts, &read.materials, &mut pictures, &mut out.notes);
    out.notes.extend(pictures.note());
    let solid = |pos: &[f64], idx: &[u32]| {
        if (idx.len() / 3) as u64 <= MAX_IMPORT_TRIANGLES {
            return mesh::editable(pos, idx);
        }
        super::scan::admit((idx.len() / 3) as u64)?;
        let flat: Option<Shape> = super::planar_solid::solid(pos, idx);
        Ok(flat.map(|shape| Imported { shape, fields: serde_json::Map::new() }))
    };
    scene::imported(out, solid)
}
