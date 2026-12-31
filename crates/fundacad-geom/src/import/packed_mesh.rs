//! The stored form of a reference mesh: its triangles in small whole number steps, deflated, where BinTools keeps
//! three doubles a corner. docs/FUNDA-FORMAT.md, "Packed meshes", has the layout.

#[cfg(test)]
#[path = "packed_mesh_tests.rs"]
mod tests;

use std::io::{Read, Write};

use fundacad_core::schema::PACKED_MESH_MAGIC as MAGIC;
use opencascade::mesh_access::MeshAccess;
use opencascade::mesh_import as occ;
use opencascade::primitives::Shape;

use super::scan::MAX_SCAN_TRIANGLES;
use crate::kernel::{self, Kind};

const FACE: u8 = 0;
const COMPOUND: u8 = 1;
const UVS: u8 = 1;
const NORMALS: u8 = 2;
const MAX_DEPTH: usize = 8;
const BLOCK: usize = 1 << 20;
/// Corners a mesh of loose triangles has.
const MAX_CORNERS: u64 = 3 * MAX_SCAN_TRIANGLES;
/// 32 bytes a corner, twice what one with coordinates and normals takes.
const MAX_RAW: u64 = 32 * MAX_CORNERS;
/// The coarsest step in mm, a power of two so a place read back packs to the same number again.
const COARSEST: f64 = 1.0 / 16384.0;
const STEPS_ACROSS: f64 = 2_097_152.0;

pub fn is_packed(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// `None` for a shape that is more than plain triangles, which stays with BinTools.
pub fn pack(shape: &Shape) -> Option<Vec<u8>> {
    if kernel::count(shape, Kind::Edge) + kernel::count(shape, Kind::Vertex) > 0 {
        return None;
    }
    let mut raw = Vec::new();
    put_node(shape, 0, &mut raw)?;
    let blocks: Vec<&[u8]> = raw.chunks(BLOCK).collect();
    let packed = crate::par::map_indexed(blocks.len(), |i| deflate(blocks[i]));
    let mut out = MAGIC.to_vec();
    out.extend((raw.len() as u64).to_le_bytes());
    for p in &packed {
        out.extend((p.len() as u32).to_le_bytes());
    }
    packed.iter().for_each(|p| out.extend(p));
    Some(out)
}

pub fn unpack(data: &[u8]) -> Result<Shape, String> {
    let raw = inflated(data).ok_or("its data is damaged")?;
    let mut at = Cursor(&raw);
    let mut left = (MAX_SCAN_TRIANGLES, MAX_CORNERS);
    let shape = take_node(&mut at, 0, &mut left)?;
    if at.0.is_empty() {
        Ok(shape)
    } else {
        Err("it holds more than its mesh".into())
    }
}

fn deflate(block: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(5));
    let _ = enc.write_all(block);
    enc.finish().unwrap_or_default()
}

fn inflated(data: &[u8]) -> Option<Vec<u8>> {
    let mut at = Cursor(data.strip_prefix(MAGIC)?);
    let size = usize::try_from(at.u64().filter(|n| *n <= MAX_RAW)?).ok()?;
    let sizes: Vec<usize> =
        at.take(size.div_ceil(BLOCK).checked_mul(4)?)?.chunks_exact(4).map(|c| le(c) as usize).collect();
    let mut blocks = Vec::with_capacity(sizes.len());
    for n in sizes {
        blocks.push(at.take(n)?);
    }
    let parts = crate::par::map_indexed(blocks.len(), |i| {
        let want = BLOCK.min(size - i * BLOCK);
        let mut out = Vec::new();
        let read = flate2::read::DeflateDecoder::new(blocks[i]).take(want as u64 + 1).read_to_end(&mut out);
        (read.is_ok() && out.len() == want).then_some(out)
    });
    let parts: Vec<Vec<u8>> = parts.into_iter().collect::<Option<_>>()?;
    at.0.is_empty().then(|| parts.concat())
}

fn put_node(shape: &Shape, depth: usize, out: &mut Vec<u8>) -> Option<()> {
    if kernel::shape_type(shape)? == kernel::ShapeType::Face {
        out.push(FACE);
        return put_face(shape, out);
    }
    if kernel::shape_type(shape)? != kernel::ShapeType::Compound || depth == MAX_DEPTH {
        return None;
    }
    let children = kernel::children(shape);
    out.push(COMPOUND);
    out.extend((children.len() as u32).to_le_bytes());
    children.iter().try_for_each(|c| put_node(c, depth + 1, out))
}

fn take_node(at: &mut Cursor, depth: usize, left: &mut (u64, u64)) -> Result<Shape, String> {
    const DAMAGED: &str = "its data is damaged";
    match at.byte().ok_or(DAMAGED)? {
        FACE => take_face(at, left).ok_or(DAMAGED)?,
        COMPOUND if depth < MAX_DEPTH => {
            let n = at.u32().ok_or(DAMAGED)? as usize;
            if n > at.0.len() {
                return Err(DAMAGED.into());
            }
            let mut children = Vec::with_capacity(n);
            for _ in 0..n {
                children.push(take_node(at, depth + 1, left)?);
            }
            Ok(kernel::compound(&children))
        }
        _ => Err(DAMAGED.into()),
    }
}

fn put_face(face: &Shape, out: &mut Vec<u8>) -> Option<()> {
    let mesh = MeshAccess::new(face);
    if mesh.face_count() != 1 || mesh.face_reversed(0) {
        return None;
    }
    let t = mesh.face_triangulation(0, true)?;
    let (corners, triangles) = (t.nodes.len() / 3, t.triangles.len() / 3);
    if triangles as u64 > MAX_SCAN_TRIANGLES || corners as u64 > MAX_CORNERS {
        return None;
    }
    let indices: Vec<u32> = t.triangles.iter().map(|&i| u32::try_from(i).ok()).collect::<Option<_>>()?;
    let normals: Vec<f32> = t.normals.iter().map(|&n| n as f32).collect();
    let own_normals = !normals.is_empty() && !follow_the_faces(&t.nodes, &indices, &normals);
    let (from, step) = steps(&t.nodes)?;

    out.extend((corners as u32).to_le_bytes());
    out.extend((triangles as u32).to_le_bytes());
    from.iter().chain([&step]).for_each(|v| out.extend(v.to_le_bytes()));
    out.push(if t.uvs.is_empty() { 0 } else { UVS } | if own_normals { NORMALS } else { 0 });
    for axis in 0..3 {
        let mut last = 0i64;
        let codes = t.nodes.iter().skip(axis).step_by(3).map(|v| {
            let q = ((v - from[axis]) / step).round() as i64;
            zigzag(q - std::mem::replace(&mut last, q))
        });
        put_plane(codes.collect(), out);
    }
    let mut next = 0i64;
    let codes = indices.iter().map(|&i| {
        let i = i64::from(i);
        let code = zigzag(next - i);
        next = next.max(i + 1);
        code
    });
    put_plane(codes.collect(), out);
    for axis in 0..if t.uvs.is_empty() { 0 } else { 2 } {
        let mut last = 0u32;
        let codes = t.uvs.iter().skip(axis).step_by(2).map(|v| {
            let b = v.to_bits();
            zigzag(i64::from(b.wrapping_sub(std::mem::replace(&mut last, b)) as i32))
        });
        put_plane(codes.collect(), out);
    }
    if own_normals {
        let folded: Vec<[i16; 2]> = normals.chunks_exact(3).map(|n| fold([n[0], n[1], n[2]])).collect();
        for axis in 0..2 {
            let mut last = 0i16;
            let codes =
                folded.iter().map(|n| zigzag(i64::from(n[axis].wrapping_sub(std::mem::replace(&mut last, n[axis])))));
            put_plane(codes.collect(), out);
        }
    }
    Some(())
}

/// The outer `None` for data that does not add up, the inner error from the kernel.
fn take_face(at: &mut Cursor, left: &mut (u64, u64)) -> Option<Result<Shape, String>> {
    let (corners, triangles) = (at.u32()?, at.u32()?);
    left.0 = left.0.checked_sub(triangles.into())?;
    left.1 = left.1.checked_sub(corners.into())?;
    let (corners, triangles) = (corners as usize, triangles as usize);
    let mut place = [0.0; 4];
    for v in &mut place {
        *v = f64::from_bits(at.u64()?);
        v.is_finite().then_some(())?;
    }
    let (step, flags) = (place[3], at.byte()?);
    (step > 0.0 && flags & !(UVS | NORMALS) == 0).then_some(())?;

    let mut nodes = Vec::new();
    for axis in 0..3 {
        let codes = at.plane(corners)?;
        nodes.resize(3 * corners, 0.0);
        let mut q = 0i64;
        for (i, c) in codes.enumerate() {
            q = q.wrapping_add(unzigzag(c));
            nodes[3 * i + axis] = place[axis] + q as f64 * step;
        }
    }
    let mut next = 0i64;
    let mut indices = Vec::new();
    for c in at.plane(triangles.checked_mul(3)?)? {
        let i = next.checked_sub(unzigzag(c)).filter(|i| (0..corners as i64).contains(i))?;
        next = next.max(i + 1);
        indices.push(i as u32);
    }
    let mut uvs = Vec::new();
    for axis in 0..if flags & UVS == 0 { 0 } else { 2 } {
        let codes = at.plane(corners)?;
        uvs.resize(2 * corners, 0.0);
        let mut bits = 0u32;
        for (i, c) in codes.enumerate() {
            bits = bits.wrapping_add(unzigzag(c) as u32);
            uvs[2 * i + axis] = f32::from_bits(bits);
        }
    }
    uvs.iter().chain(&[0.0]).all(|v: &f32| v.is_finite()).then_some(())?;
    let mut normals = Vec::new();
    if flags & NORMALS != 0 {
        let mut folded = [Vec::new(), Vec::new()];
        for part in &mut folded {
            let mut v = 0i16;
            part.extend(at.plane(corners)?.map(|c| {
                v = v.wrapping_add(unzigzag(c) as i16);
                v
            }));
        }
        normals = (0..corners).flat_map(|i| unfold([folded[0][i], folded[1][i]])).collect();
    }
    Some(
        occ::triangulation_face_with(&nodes, &indices, &uvs, &normals)
            .map_err(|e| format!("the kernel did not take its triangles ({e})")),
    )
}

/// The normals the kernel works out by itself when a mesh brings none, so they need no storage.
fn follow_the_faces(nodes: &[f64], indices: &[u32], normals: &[f32]) -> bool {
    let Ok(plain) = occ::triangulation_face(nodes, indices) else { return false };
    let own = MeshAccess::new(&plain).face_triangulation(0, true).map(|t| t.normals).unwrap_or_default();
    own.len() == normals.len() && own.iter().zip(normals).all(|(a, b)| (*a as f32 - b).abs() < 1e-4)
}

/// Where the counting starts and the size of a step.
fn steps(nodes: &[f64]) -> Option<([f64; 3], f64)> {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in nodes.chunks_exact(3) {
        for k in 0..3 {
            if !p[k].is_finite() {
                return None;
            }
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let across = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
    let far = lo.iter().chain(&hi).fold(0.0, |a: f64, v| a.max(v.abs()));
    let step = 2f64.powi((across / STEPS_ACROSS).min(COARSEST).log2().floor() as i32);
    // Beyond this a double no longer holds every step.
    if !step.is_normal() || across <= 0.0 || far / step > 2f64.powi(50) {
        return None;
    }
    Some((lo.map(|v| (v / step).round() * step), step))
}

fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn unzigzag(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

/// A width in bytes, then the lowest byte of every code, then the next one, which deflates better than whole numbers.
fn put_plane(codes: Vec<u64>, out: &mut Vec<u8>) {
    let most = codes.iter().fold(0, |a, c| a | c);
    let width = (8 - most.leading_zeros() as usize / 8).max(1);
    out.push(width as u8);
    for b in 0..width {
        out.extend(codes.iter().map(|c| (c >> (8 * b)) as u8));
    }
}

/// The octahedral map, about a thousandth of a degree at this size.
fn fold(n: [f32; 3]) -> [i16; 2] {
    let sum = n.iter().map(|v| v.abs()).sum::<f32>().max(f32::MIN_POSITIVE);
    let (mut x, mut y) = (n[0] / sum, n[1] / sum);
    if n[2] < 0.0 {
        (x, y) = ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y));
    }
    [x, y].map(|v| (v * 32767.0).round() as i16)
}

fn unfold(p: [i16; 2]) -> [f32; 3] {
    let [mut x, mut y] = p.map(|v| (f32::from(v) / 32767.0).clamp(-1.0, 1.0));
    let z = 1.0 - x.abs() - y.abs();
    if z < 0.0 {
        (x, y) = ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y));
    }
    let len = (x * x + y * y + z * z).sqrt().max(f32::MIN_POSITIVE);
    [x / len, y / len, z / len]
}

struct Cursor<'a>(&'a [u8]);

fn le(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |a, b| a << 8 | u64::from(*b))
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| le(b) as u32)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take(8).map(le)
    }

    fn plane(&mut self, n: usize) -> Option<impl Iterator<Item = u64> + 'a> {
        let width = usize::from(self.byte()?);
        (1..=8).contains(&width).then_some(())?;
        let all = self.take(n.checked_mul(width)?)?;
        Some((0..n).map(move |i| (0..width).rev().fold(0, |a, b| a << 8 | u64::from(all[b * n + i]))))
    }
}
