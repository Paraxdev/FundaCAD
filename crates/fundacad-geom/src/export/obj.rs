//! Wavefront OBJ with its .mtl file and pictures next to it, one object per body. The numbers are in the chosen unit
//! with Z up, as the model stands.

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use fundacad_protocol::body::NO_UV;
use indexmap::IndexMap;

use super::worn::{self, number, Part, METALNESS, ROUGHNESS};
use super::{glb, weld_vertices, welded_triangle};
use crate::import::scene::{Material, Picture};

type Placing = ([f64; 2], [f64; 2], f64);

fn placing(p: &Picture) -> Placing {
    (p.offset, p.scale, p.turn)
}

/// How the first picture of a material lies. A material library cannot turn a picture, so its coordinates are
/// written the way that one needs them, and a picture that lies another way is left out.
fn laid(m: &Material) -> Option<Placing> {
    let first = m.pictures.iter().find(|p| p.slot == "baseColor").or(m.pictures.first());
    first.map(placing)
}

/// A name as one word, since most readers end a name at a space.
fn word(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_whitespace() || c.is_control() { '_' } else { c }).collect();
    if s.is_empty() {
        "Material".into()
    } else {
        s
    }
}

struct Names(HashSet<String>);

impl Names {
    fn free(&mut self, name: &str) -> String {
        let name = word(name);
        let mut out = name.clone();
        let mut i = 2;
        while !self.0.insert(out.to_lowercase()) {
            out = format!("{name}_{i}");
            i += 1;
        }
        out
    }
}

const HEADER: &str = "# FundaCAD\n";

/// The library the export at `home` names, and the pictures that library names. Everything else beside it is not ours.
fn own_files(home: &Path) -> HashSet<String> {
    let mut own = HashSet::new();
    let mut head = Vec::new();
    let read = std::fs::File::open(home).and_then(|f| f.take(4096).read_to_end(&mut head));
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.strip_prefix(HEADER).filter(|_| read.is_ok()).into_iter().flat_map(str::lines);
    let Some(mtl) = lines.next().and_then(|l| l.strip_prefix("mtllib ")).filter(|m| *m == bare(Path::new(m))) else {
        return own;
    };
    let Ok(text) = std::fs::read_to_string(home.with_file_name(mtl)) else { return own };
    if let Some(text) = text.strip_prefix(HEADER) {
        own.extend(text.lines().filter(|l| l.starts_with("map_") || l.starts_with("norm ")).filter_map(last_word));
        own.insert(mtl.to_owned());
    }
    own
}

fn last_word(line: &str) -> Option<String> {
    line.rsplit(' ').next().map(str::to_owned)
}

/// A free name next to the model at `home`, or one of its `own` files to replace.
fn beside(home: &Path, tail: &str, own: &HashSet<String>) -> PathBuf {
    let stem = word(&home.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let stem = stem.trim_start_matches('-');
    let mut out = home.with_file_name(format!("{stem}{tail}"));
    let mut i = 2;
    while out.exists() && !own.contains(&bare(&out)) {
        out = home.with_file_name(format!("{stem}_{i}{tail}"));
        i += 1;
    }
    out
}

fn bare(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn six(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

fn three(v: [f64; 3]) -> String {
    v.map(six).join(" ")
}

/// Writes to `path` and the folder it is in, with the names the files can have beside `home`.
pub fn write_file(
    parts: &[Part],
    library: &[Material],
    mm_per_unit: f64,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
    path: &Path,
    home: &Path,
) -> io::Result<()> {
    let own = own_files(home);
    let mtl = beside(home, ".mtl", &own);
    let mut names = Names(HashSet::new());
    let named: Vec<String> = library.iter().map(|m| names.free(&m.name)).collect();
    let mut plain: IndexMap<String, String> = IndexMap::new();
    let mut out = io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(out, "{HEADER}mtllib {}", bare(&mtl))?;
    // Every index of the file counts from its start.
    let (mut points, mut coords, mut normals) = (1usize, 1usize, 1usize);
    for p in parts {
        let with = &p.mesh.with;
        let (pos, remap) = weld_vertices(&p.mesh.positions);
        writeln!(out, "o {}", word(&p.name))?;
        for v in pos.chunks_exact(3) {
            writeln!(out, "v {}", three([v[0], v[1], v[2]].map(|c| c / mm_per_unit)))?;
        }
        let n = p.mesh.positions.len() / 3;
        let has_uv = with.uvs.len() == 2 * n;
        let mut lies: Vec<Option<Placing>> = Vec::new();
        if has_uv {
            lies.resize(n, None);
            for g in &p.groups {
                let how = g.material.and_then(|m| laid(&library[m]));
                g.indices.iter().for_each(|&i| lies[i as usize] = how);
            }
            for (uv, lie) in with.uvs.chunks_exact(2).zip(&lies) {
                let (offset, scale, turn) = lie.unwrap_or(([0.0; 2], [1.0; 2], 0.0));
                let own = if uv[0] == NO_UV { [0.0; 2] } else { [f64::from(uv[0]), f64::from(uv[1])] };
                let (x, y) = (own[0] * scale[0], own[1] * scale[1]);
                let (s, c) = turn.sin_cos();
                let (u, v) = (c * x + s * y + offset[0], c * y - s * x + offset[1]);
                writeln!(out, "vt {} {}", six(u), six(1.0 - v))?;
            }
        }
        let own = (with.normals.len() == 3 * n).then(|| with.normals.clone());
        for v in own.unwrap_or_else(|| glb::vertex_normals(&p.mesh.positions, &p.mesh.indices)).chunks_exact(3) {
            writeln!(out, "vn {}", three([v[0], v[1], v[2]].map(f64::from)))?;
        }
        let color = p.color.clone().unwrap_or_else(|| "#808080".into());
        let split: Vec<(Option<usize>, &[u32])> = match p.groups.as_slice() {
            [] => vec![(None, &p.mesh.indices[..])],
            groups => groups.iter().map(|g| (g.material, &g.indices[..])).collect(),
        };
        for (m, idx) in split {
            let name = match m {
                Some(m) => &named[m],
                None => &*plain.entry(color.clone()).or_insert_with(|| names.free(&format!("Color_{}", &color[1..]))),
            };
            writeln!(out, "usemtl {name}")?;
            for t in idx.chunks_exact(3) {
                let Some(at) = welded_triangle(&remap, t) else { continue };
                write!(out, "f")?;
                for (&i, v) in t.iter().zip(at) {
                    let (i, v) = (i as usize, v as usize + points);
                    if has_uv {
                        write!(out, " {v}/{}/{}", i + coords, i + normals)?;
                    } else {
                        write!(out, " {v}//{}", i + normals)?;
                    }
                }
                writeln!(out)?;
            }
        }
        points += pos.len() / 3;
        coords += if has_uv { n } else { 0 };
        normals += n;
    }
    out.flush()?;
    let mut files = Files { path, home, own: &own, read, held: IndexMap::new() };
    let mut text = String::from(HEADER);
    for (m, name) in library.iter().zip(&named) {
        text += &material(m, name, &mut files)?;
    }
    for (color, name) in &plain {
        let rgb = worn::rgb(&color.to_lowercase()).unwrap_or([0x80; 3]);
        text += &format!("\nnewmtl {name}\nKd {}\nillum 2\n", three(rgb.map(|c| f64::from(c) / 255.0)));
    }
    std::fs::write(path.with_file_name(bare(&mtl)), text)
}

/// The pictures written so far, by hash.
struct Files<'a> {
    path: &'a Path,
    home: &'a Path,
    own: &'a HashSet<String>,
    read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    held: IndexMap<String, Option<String>>,
}

impl Files<'_> {
    fn put(&mut self, hash: &str) -> io::Result<Option<String>> {
        if let Some(known) = self.held.get(hash) {
            return Ok(known.clone());
        }
        let bytes = (self.read)(hash).and_then(|b| Some((worn::kind(&b)?.1, b)));
        let name = match bytes {
            Some((ending, bytes)) => {
                let to = beside(self.home, &format!("_{}.{ending}", self.held.len() + 1), self.own);
                std::fs::write(self.path.with_file_name(bare(&to)), bytes)?;
                Some(bare(&to))
            }
            None => None,
        };
        self.held.insert(hash.into(), name.clone());
        Ok(name)
    }
}

fn material(m: &Material, name: &str, files: &mut Files<'_>) -> io::Result<String> {
    let (mut maps, mut written) = (String::new(), Vec::new());
    let lie = laid(m);
    for p in m.pictures.iter().filter(|p| Some(placing(p)) == lie) {
        let key = match p.slot {
            "baseColor" => "map_Kd",
            "roughness" => "map_Pr",
            "metallic" => "map_Pm",
            "normal" => "norm",
            "bump" => "map_Bump",
            "emission" => "map_Ke",
            _ => continue,
        };
        let Some(file) = files.put(&p.image)? else { continue };
        written.push(p.slot);
        let clamp = if p.repeat == "once" { "-clamp on " } else { "" };
        let strength = if p.strength != 1.0 { format!("-bm {} ", six(p.strength)) } else { String::new() };
        maps += &format!("{key} {clamp}{strength}{file}\n");
    }
    let mut out = format!("\nnewmtl {name}\n");
    let mut line = |key: &str, value: String| out.push_str(&format!("{key} {value}\n"));
    let unit = |key: &str, default: f64| number(m, key, default).clamp(0.0, 1.0);
    let lost = |slot: &str| worn::lost(m, slot, &written);
    let (rough, metal) = (unit("roughness", ROUGHNESS), unit("metalness", METALNESS));
    let rough = if lost("roughness") { rough.min(ROUGHNESS) } else { rough };
    let metal = if lost("metallic") { metal.min(METALNESS) } else { metal };
    line("Kd", three(worn::color(m).map(|c| f64::from(c) / 255.0)));
    line("Ke", three(if lost("emission") { [0.0; 3] } else { worn::light(m) }));
    line("Ns", six((2.0 / (rough * rough).max(1e-4) - 2.0).max(0.0)));
    line("Pr", six(rough));
    line("Pm", six(metal));
    line("Ni", six(number(m, "ior", 1.5).max(1.0)));
    line("d", six(unit("opacity", 1.0)));
    line("illum", "2".into());
    Ok(out + &maps)
}
