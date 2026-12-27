//! Dense mechanical exports can have thousands of triangles on each flat face.
//! Rebuild their outlines only when the mesh is one closed, consistently wound shell.

use std::collections::{BTreeMap, HashMap, HashSet};

use glam::DVec3;
use opencascade::mesh_import::PlanarRebuild;
use opencascade::primitives::Shape;

use crate::kernel::{self, Kind};

// Bound both the scratch space and the amount of work handed to the kernel.
const MAX_TRIANGLES: usize = 400_000;
const MAX_REGIONS: usize = 384;
const MAX_BOUNDARY: usize = 8192;
const MAX_CORNERS: usize = 2048;
const PLANE_EPS: f64 = 1e-8;

fn point(pos: &[f64], i: u32) -> Option<DVec3> {
    let k = i as usize * 3;
    let p = DVec3::from_slice(pos.get(k..k + 3)?);
    p.is_finite().then_some(p)
}

fn next(i: usize) -> usize {
    if i % 3 == 2 {
        i - 2
    } else {
        i + 1
    }
}

struct Shell {
    points: Vec<DVec3>,
    corners: Vec<u32>,
    opposite: Vec<usize>,
}

impl Shell {
    fn read(pos: &[f64], idx: &[u32]) -> Option<Self> {
        let n = idx.len() / 3;
        if !(4..=MAX_TRIANGLES).contains(&n) || idx.len() % 3 != 0 {
            return None;
        }
        // Reject curved scans before allocating a table of edges.
        let mut directions = HashSet::new();
        for tri in idx.chunks_exact(3).step_by(n.div_ceil(1024)) {
            let a = point(pos, tri[0])?;
            let normal = (point(pos, tri[1])? - a).cross(point(pos, tri[2])? - a).try_normalize()?;
            directions.insert(normal.to_array().map(|x| (x * 1e4).round() as i32));
            if directions.len() > MAX_REGIONS {
                return None;
            }
        }

        // Match identical coordinates, including signed zeros. Rounding a gap shut would hide a hole.
        let mut ids = HashMap::new();
        let mut points = Vec::new();
        let mut corners = Vec::with_capacity(idx.len());
        for &i in idx {
            let p = point(pos, i)?;
            let key = p.to_array().map(|x| if x == 0.0 { 0 } else { x.to_bits() });
            let id = *ids.entry(key).or_insert_with(|| {
                points.push(p);
                (points.len() - 1) as u32
            });
            // A connected closed triangular surface has V = F/2 + 2 - 2*genus.
            if points.len() > n / 2 + 2 {
                return None;
            }
            corners.push(id);
        }
        drop(ids);

        let mut edges = HashMap::with_capacity(corners.len());
        for i in 0..corners.len() {
            let edge = (corners[i], corners[next(i)]);
            if edge.0 == edge.1 || edges.insert(edge, i).is_some() {
                return None;
            }
        }
        let mut opposite = Vec::with_capacity(corners.len());
        for i in 0..corners.len() {
            opposite.push(*edges.get(&(corners[next(i)], corners[i]))?);
        }
        drop(edges);

        // A pinched vertex can have several independent rings despite every edge having a mate.
        let mut seen = vec![false; corners.len()];
        let mut ring = vec![false; points.len()];
        for i in 0..corners.len() {
            if seen[i] {
                continue;
            }
            if std::mem::replace(&mut ring[corners[i] as usize], true) {
                return None;
            }
            let mut j = i;
            while !seen[j] {
                seen[j] = true;
                j = next(opposite[j]);
            }
        }
        Some(Self { points, corners, opposite })
    }

    fn triangle(&self, face: usize) -> [DVec3; 3] {
        [0, 1, 2].map(|i| self.points[self.corners[3 * face + i] as usize])
    }

    fn rebuild(&self) -> Option<Shape> {
        let mut seen = vec![false; self.corners.len() / 3];
        let mut seeds = vec![0];
        let mut regions = Vec::new();
        let mut remaining = MAX_BOUNDARY;
        let mut corners_left = MAX_CORNERS;
        let mut area = 0.0;
        let mut volume = 0.0;
        let base = self.points[0];
        while let Some(seed) = seeds.pop() {
            if seen[seed] {
                continue;
            }
            if regions.len() == MAX_REGIONS {
                return None;
            }
            let [origin, b, c] = self.triangle(seed);
            let normal = (b - origin).cross(c - origin).try_normalize()?;
            let mut boundary = BTreeMap::new();
            let mut pending = vec![seed];
            seen[seed] = true;
            while let Some(face) = pending.pop() {
                let [a, b, c] = self.triangle(face);
                let cross = (b - a).cross(c - a);
                area += cross.length() / 2.0;
                volume += (a - base).dot(cross) / 6.0;
                for i in 3 * face..3 * face + 3 {
                    let neighbor = self.opposite[i] / 3;
                    let [v, w, x] = self.triangle(neighbor);
                    let other = (w - v).cross(x - v).try_normalize()?;
                    if normal.dot(other) > 1.0 - 1e-12
                        && [v, w, x].iter().all(|p| normal.dot(*p - origin).abs() <= PLANE_EPS)
                    {
                        if !seen[neighbor] {
                            seen[neighbor] = true;
                            pending.push(neighbor);
                        }
                    } else {
                        remaining = remaining.checked_sub(1)?;
                        if boundary.insert(self.corners[i], self.corners[next(i)]).is_some() {
                            return None;
                        }
                        seeds.push(neighbor);
                    }
                }
            }
            let loops = self.outlines(boundary, origin, normal, &mut corners_left)?;
            regions.push((origin, normal, loops));
        }
        if seen.contains(&false) || regions.len() < 4 || !area.is_finite() || !volume.is_finite() || volume.abs() < 1e-9
        {
            return None;
        }
        let mut rebuild = PlanarRebuild::default();
        for (origin, normal, loops) in &regions {
            if !rebuild.add_region(origin.to_array(), normal.to_array(), loops).ok()? {
                return None;
            }
        }
        let shape = rebuild.finish(1e-7).ok()??;
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-7 * b.abs();
        let clean = kernel::Skin { solids: 1, ..Default::default() };
        (kernel::skin(&shape) == clean
            && kernel::count(&shape, Kind::Face) == regions.len()
            && shape.is_valid().ok()?
            && same(kernel::area(&shape), area)
            && same(kernel::volume(&shape).abs(), volume.abs()))
        .then_some(shape)
    }

    fn outlines(
        &self,
        mut boundary: BTreeMap<u32, u32>,
        origin: DVec3,
        normal: DVec3,
        corners_left: &mut usize,
    ) -> Option<Vec<Vec<[f64; 3]>>> {
        let mut loops = Vec::new();
        let mut outer = None;
        while let Some((&start, _)) = boundary.first_key_value() {
            let mut vertices = Vec::new();
            let mut v = start;
            loop {
                vertices.push(self.points[v as usize]);
                v = boundary.remove(&v)?;
                if v == start {
                    break;
                }
            }
            let n = vertices.len();
            let mut points = Vec::new();
            let mut sum = 0.0;
            for i in 0..n {
                let a = vertices[(i + n - 1) % n];
                let b = vertices[i];
                let c = vertices[(i + 1) % n];
                sum += normal.dot((b - origin).cross(c - origin));
                if (b - a).cross(c - b) != DVec3::ZERO || (b - a).dot(c - b) <= 0.0 {
                    points.push(b.to_array());
                }
            }
            if points.len() < 3 || sum == 0.0 {
                return None;
            }
            *corners_left = corners_left.checked_sub(points.len())?;
            if sum > 0.0 && outer.replace(loops.len()).is_some() {
                return None;
            }
            loops.push(points);
        }
        loops.swap(0, outer?);
        Some(loops)
    }
}

pub(super) fn solid(pos: &[f64], idx: &[u32]) -> Option<Shape> {
    Shell::read(pos, idx)?.rebuild()
}
