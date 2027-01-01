use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::caustics;
use crate::material::{
    pack_material, tri_slots, Fed, GpuMaterial, PageMaterial, Printed, FLAG_DRIVEN_GLASS, FLAG_SOLID, LOBE_SLOT,
};
use crate::scene::{pack_inst, BodyDesc, GpuInst, Mesh, INST_EMITTERS};
use crate::wear;

use super::accel::GpuBlas;
use super::pipelines::{Draws, Extras};
use super::{buffer, bytes, storage, Tracer};

/// Every triangle that lights the scene, in world space, as the alias table
/// the shader picks one by power (area times luminance) with.
#[derive(Default)]
pub(super) struct Emitters {
    /// chance, alias, instance and triangle as bits per entry
    pub(super) table: Vec<[f32; 4]>,
    pub(super) count: u32,
    pub(super) total: f32,
}

/// What `write_lamps` last put behind the emitters.
#[derive(Default)]
pub(super) struct LampTable {
    /// The look's lights it was made from, None when it has to be written again.
    of: Option<(crate::Lamps, super::Lights)>,
    /// `lamp_at` in trace.wgsl.
    pub(super) at: [u32; 4],
    pub(super) pairs: u32,
    /// All the pairs' flux.
    pub(super) flux: f32,
    pub(super) targets: Vec<[f32; 4]>,
}

/// A material's place, its program, the box its pictures are projected from, where its body's edges start, the body's
/// own number and what is near it.
type Graph<'a> = (usize, &'a [[f32; 4]], [[f32; 3]; 2], Option<u32>, f32, &'a [[f32; 4]]);

/// The graph programs after the materials, a material's twelve rows at a time, each material told where its own starts.
/// A program is stored per body, with the box its pictures are projected from.
fn append_graphs(mats: &mut Vec<GpuMaterial>, graphs: &[Graph]) {
    for (at, program, [lo, hi], edges, number, near) in graphs {
        let [outer, inner] = edges.map_or([0.0; 2], |_| wear::reach(program));
        let looks = crate::near::reach(program) > 0.0;
        let mut program = program.to_vec();
        for k in 0..3 {
            program[0][k + 1] = 0.5 * (lo[k] + hi[k]);
        }
        program.push([0.5 * (hi[0] - lo[0]), 0.5 * (hi[1] - lo[1]), 0.5 * (hi[2] - lo[2]), *number]);
        if looks {
            program.extend_from_slice(near);
        }
        let first = mats.len() as u32;
        for chunk in program.chunks(12) {
            let mut r = [[0.0f32; 4]; 12];
            r[..chunk.len()].copy_from_slice(chunk);
            mats.push(GpuMaterial {
                base: r[0],
                emission: r[1],
                pbr: r[2],
                attenuation: r[3],
                coat: r[4],
                specular: r[5],
                sheen: r[6],
                subsurface: r[7],
                film: r[8],
                graph: r[9],
                lobes: r[10],
                dye: r[11],
            });
        }
        let m = &mut mats[*at];
        m.graph = [f32::from_bits(first), 1.0 + edges.unwrap_or(0) as f32, outer, inner];
        if driven(&program).any(|slot| slot == 7 || slot == 9) {
            m.film[3] = 1.0;
        }
        let fed = fed(&program);
        if fed.metal || fed.rough || driven(&program).any(|slot| slot <= 4) {
            m.emission[3] = f32::from_bits(m.flags() | FLAG_DRIVEN_GLASS);
        }
    }
}

/// The slots of the material's inputs a program drives through graph.wgsl's op 25.
fn driven(program: &[[f32; 4]]) -> impl Iterator<Item = u32> + '_ {
    let ops = program.first().map_or(0, |h| h[0] as usize);
    let rows = program.get(1..1 + 2 * ops).unwrap_or(&[]);
    rows.chunks_exact(2).filter(|r| r[0][0] == crate::GRAPH_PARAM_OP).map(|r| r[1][0] as u32)
}

/// What a program feeds of the inputs that make or roughen glass, by graph.wgsl's sinks and layers.
fn fed(program: &[[f32; 4]]) -> Fed {
    let ops = program.first().map_or(0, |h| h[0] as usize);
    let rows = program.get(1..1 + 2 * ops).unwrap_or(&[]);
    let sinks = |op: f32| rows.chunks_exact(2).any(|r| r[0][0] == op && r[1][0] > 0.0 || r[0][0] == 43.0);
    let slot = |s: u32| driven(program).any(|x| x == s);
    Fed { glass: slot(0), metal: sinks(22.0), rough: sinks(21.0), coat: slot(8) }
}

/// graph.wgsl's Edge, Occlusion and what follows them, which every kernel draws once it wears.
const WEAR_OPS: std::ops::RangeInclusive<f32> = 40.0..=44.0;

/// Whether a program holds more values at once than the plain kernel has room for, no_picture.wgsl's G_REGS less the
/// one the outputs write to.
fn crowded(program: &[[f32; 4]]) -> bool {
    let ops = program.first().map_or(0, |h| h[0] as usize);
    let rows = program.get(1..1 + 2 * ops).unwrap_or(&[]);
    rows.chunks_exact(2).any(|r| (r[0][0] < 20.0 || WEAR_OPS.contains(&r[0][0])) && r[0][1] >= 11.0)
}

/// Whether a graph program has a Picture op: after its header each instruction's first row starts with its op.
fn shows_picture(program: &[[f32; 4]]) -> bool {
    program.iter().skip(1).step_by(2).any(|r| r[0] == crate::GRAPH_PICTURE_OP)
}

/// Whether a material measures to the edges of its body.
fn wears(m: &PageMaterial) -> bool {
    wear::reach(&m.graph) != [0.0; 2]
}

fn extras_of<'a>(materials: impl Iterator<Item = &'a PageMaterial>) -> Extras {
    let mut e = Extras::default();
    for m in materials {
        let packed = pack_material(m);
        e.rich |= packed.rich_with(fed(&m.graph));
        e.lobes |= packed.lobed() || driven(&m.graph).any(|slot| slot >= LOBE_SLOT);
        e.draws = e.draws.max(draws(&m.graph));
        e.wear |= wears(m);
        e.printed |= m.printed != Printed::No;
    }
    e
}

/// The place in `Tracer::kernels` of the trace kernel a scene of these materials runs on.
pub fn kernel_of<'a>(materials: impl Iterator<Item = &'a PageMaterial>) -> usize {
    extras_of(materials).index()
}

/// Whether a program uses an op from `op` on that is not the wear's.
fn uses_from(program: &[[f32; 4]], op: f32) -> bool {
    let ops = program.first().map_or(0, |h| h[0] as usize);
    let rows = program.get(1..1 + 2 * ops).unwrap_or(&[]);
    rows.chunks_exact(2).any(|r| r[0][0] >= op && !WEAR_OPS.contains(&r[0][0]))
}

fn draws(program: &[[f32; 4]]) -> Draws {
    if uses_from(program, crate::GRAPH_BUILT_OP) {
        Draws::Patterns
    } else if uses_from(program, crate::GRAPH_VECTOR_OP) {
        Draws::Vectors
    } else if shows_picture(program) || crowded(program) || driven(program).next().is_some() {
        Draws::Pictures
    } else {
        Draws::Plain
    }
}

fn own_box(points: &[[f32; 3]]) -> [[f32; 3]; 2] {
    let Some(first) = points.first() else { return [[0.0; 3]; 2] };
    points
        .iter()
        .fold([*first; 2], |[lo, hi], p| [[0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))])
}

fn world(xf: &[f32; 12], p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|r| xf[r * 4] * p[0] + xf[r * 4 + 1] * p[1] + xf[r * 4 + 2] * p[2] + xf[r * 4 + 3])
}

/// The power of each triangle of `mesh` placed by `xf`, zero for the ones
/// whose slot does not light.
fn tri_powers(mesh: &Mesh, xf: &[f32; 12], mats: &[GpuMaterial]) -> Vec<f32> {
    let slots = tri_slots(&mesh.groups, mesh.tri_count());
    let world = |i: u32| world(xf, mesh.positions.get(i as usize).copied().unwrap_or_default());
    mesh.indices
        .chunks_exact(3)
        .zip(slots)
        .map(|(t, slot)| {
            let m = mats.get(slot as usize).unwrap_or(&mats[0]);
            let lum = m.light_power();
            if lum <= 0.0 {
                return 0.0;
            }
            let (a, b, c) = (world(t[0]), world(t[1]), world(t[2]));
            let e1 = [0, 1, 2].map(|k| (b[k] - a[k]) as f64);
            let e2 = [0, 1, 2].map(|k| (c[k] - a[k]) as f64);
            let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let area = 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            (area * lum as f64) as f32
        })
        .collect()
}

/// Vose's alias table over `entries` of (instance, triangle, power).
fn alias_table(entries: &[(u32, u32, f32)]) -> Emitters {
    let n = entries.len();
    let total: f64 = entries.iter().map(|e| e.2 as f64).sum();
    if n == 0 || total <= 0.0 {
        return Emitters::default();
    }
    let mut prob: Vec<f64> = entries.iter().map(|e| e.2 as f64 * n as f64 / total).collect();
    let mut alias: Vec<u32> = (0..n as u32).collect();
    let (mut small, mut large): (Vec<usize>, Vec<usize>) = (0..n).partition(|&i| prob[i] < 1.0);
    while !small.is_empty() && !large.is_empty() {
        let (s, l) = (small.pop().unwrap(), *large.last().unwrap());
        alias[s] = l as u32;
        prob[l] -= 1.0 - prob[s];
        if prob[l] < 1.0 {
            large.pop();
            small.push(l);
        }
    }
    for i in small.into_iter().chain(large) {
        prob[i] = 1.0;
    }
    let table = entries
        .iter()
        .enumerate()
        .map(|(i, e)| [prob[i] as f32, f32::from_bits(alias[i]), f32::from_bits(e.0), f32::from_bits(e.1)])
        .collect();
    Emitters { table, count: n as u32, total: total as f32 }
}

/// Three equal 10-bit channels keep grays neutral. Square-root spacing gives
/// the dark end more steps in the same word. See vcol in trace.wgsl.
fn pack_paint(rgb: &[f32; 3]) -> u32 {
    let [r, g, b] = rgb.map(|x| (x.clamp(0.0, 1.0).sqrt() * 1023.0).round() as u32);
    r | (g << 10) | (b << 20)
}

pub(super) struct Shading {
    pub(super) pos: wgpu::Buffer,
    pub(super) nrm: wgpu::Buffer,
    pub(super) idx: wgpu::Buffer,
    pub(super) slots: wgpu::Buffer,
    pub(super) cols: wgpu::Buffer,
    pub(super) nodes: wgpu::Buffer,
    pub(super) order: wgpu::Buffer,
    /// vertex base, index base, triangle base, node base per mesh key
    pub(super) offsets: HashMap<String, [u32; 4]>,
    /// Where the edges of each mesh whose material wears start in `pos`, ahead of the vertices.
    pub(super) worn: BTreeMap<String, u32>,
    /// One more than where the texture coordinates of each mesh that has them start in `pos`, two to a row.
    pub(super) coords: HashMap<String, u32>,
}

impl Tracer {
    /// The meshes of the bodies whose material measures to their edges.
    pub(super) fn wearing(&self) -> BTreeSet<String> {
        let wears = |b: &BodyDesc| b.materials.iter().any(wears);
        self.scene.instances().iter().filter(|i| wears(i.body)).map(|i| i.body.key.clone()).collect()
    }

    pub(super) fn upload_geometry(&mut self) {
        let (mut pos, mut nrm, mut idx, mut slots, mut cols, mut nodes, mut order) =
            (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
        let mut offsets = HashMap::new();
        let mut worn = BTreeMap::new();
        let mut coords = HashMap::new();
        for key in self.wearing() {
            let Some(m) = self.scene.mesh(&key) else { continue };
            let rows = wear::field(m.base());
            worn.insert(key, (pos.len() / 4) as u32);
            pos.extend(rows.into_iter().flatten());
            nrm.resize(pos.len(), 0.0);
            cols.resize(pos.len() / 4, u32::MAX);
        }
        for (key, m, _) in self.scene.meshes() {
            let Some(uvs) = m.uvs.as_ref().filter(|u| u.len() == m.positions.len()) else { continue };
            coords.insert(key.to_string(), (pos.len() / 4) as u32 + 1);
            pos.extend(uvs.iter().flatten().copied());
            pos.resize(pos.len().next_multiple_of(4), 0.0);
            nrm.resize(pos.len(), 0.0);
            cols.resize(pos.len() / 4, u32::MAX);
        }
        for (key, m, blas) in self.scene.meshes() {
            let vb = (pos.len() / 4) as u32;
            let ib = idx.len() as u32;
            let tb = slots.len() as u32;
            let nb = (nodes.len() / 2) as u32;
            offsets.insert(key.to_string(), [vb, ib, tb, nb]);
            pos.extend(m.positions.iter().flat_map(|p| [p[0], p[1], p[2], 0.0f32]));
            for i in 0..m.positions.len() {
                let n = m.normals.get(i).copied().unwrap_or([0.0; 3]);
                let lift = m.relief.as_ref().and_then(|r| r.lifts.get(i)).copied().unwrap_or(0.0);
                nrm.extend([n[0], n[1], n[2], lift]);
            }
            idx.extend_from_slice(&m.indices);
            // The face rides above the slot for the denoise's surface ids, trace.wgsl surface_id.
            let faces = m.faces.iter().copied().chain(std::iter::repeat(0));
            slots.extend(
                tri_slots(&m.groups, m.tri_count()).into_iter().zip(faces).map(|(s, f)| s | (f & 0xffff) << 16),
            );
            match &m.colors {
                Some(c) if c.len() == m.positions.len() => cols.extend(c.iter().map(pack_paint)),
                _ => cols.extend(std::iter::repeat_n(u32::MAX, m.positions.len())),
            }
            if let Some(GpuBlas::Sw(t)) = blas {
                for pair in t.nodes.chunks(2) {
                    let (mut a, b) = (pair[0], pair[1]);
                    let first = a[3].to_bits();
                    let leaf = b[3].to_bits() != 0;
                    a[3] = f32::from_bits(if leaf { first + order.len() as u32 } else { first + nb });
                    nodes.push(a);
                    nodes.push(b);
                }
                order.extend_from_slice(&t.order);
            }
        }
        let d = &self.device;
        let q = &self.queue;
        let u = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        self.shading = Shading {
            pos: buffer(d, q, bytes(&pos), u),
            nrm: buffer(d, q, bytes(&nrm), u),
            idx: buffer(d, q, bytes(&idx), u),
            slots: buffer(d, q, bytes(&slots), u),
            cols: buffer(d, q, bytes(&cols), u),
            nodes: buffer(d, q, bytes(&nodes), u),
            order: buffer(d, q, bytes(&order), u),
            offsets,
            worn,
            coords,
        };
        self.bind = None;
    }

    pub(super) fn upload_instances(&mut self) {
        let mut rows: Vec<GpuInst> = vec![];
        let mut mats: Vec<GpuMaterial> = vec![];
        let mut emitting: Vec<(u32, u32, f32)> = vec![];
        let mut graphs: Vec<Graph> = vec![];
        let insts = self.scene.instances();
        let mut bounds: Option<[[f32; 3]; 2]> = None;
        let mut glass = vec![];
        for inst in &insts {
            let mut own: Option<[[f32; 3]; 2]> = None;
            if let Some(mesh) = self.scene.mesh(&inst.body.key) {
                for p in mesh.positions.iter().map(|p| world(&inst.xf, *p)) {
                    for b in [&mut bounds, &mut own] {
                        let b = b.get_or_insert([p, p]);
                        for k in 0..3 {
                            b[0][k] = b[0][k].min(p[k]);
                            b[1][k] = b[1][k].max(p[k]);
                        }
                    }
                }
            }
            let off = self.shading.offsets.get(&inst.body.key).copied().unwrap_or_default();
            let base = mats.len() as u32;
            let mut body: Vec<GpuMaterial> = inst.body.materials.iter().map(pack_material).collect();
            if body.is_empty() {
                body.push(pack_material(&Default::default()));
            }
            let solid_glass = |(k, m): (usize, &GpuMaterial)| {
                let fed = inst.body.materials.get(k).map_or(Fed::default(), |m| fed(&m.graph));
                m.flags() & FLAG_SOLID != 0 && (fed.glass || m.pbr[2] > 0.0) && (fed.metal || m.pbr[0] < 1.0)
            };
            if let Some([lo, hi]) = own.filter(|_| inst.body.cast_shadow && body.iter().enumerate().any(solid_glass)) {
                glass.push(crate::caustics::sphere_of(lo, hi));
            }
            let mut row = pack_inst(&inst.xf, off, base, body.len() as u32);
            row.extra[2] |= inst.body.render_bits();
            row.coords[0] = self.shading.coords.get(&inst.body.key).copied().unwrap_or(0);
            if body.iter().any(|m| m.light_power() > 0.0) {
                if let Some(mesh) = self.scene.mesh(&inst.body.key) {
                    let first = emitting.len() as u32;
                    let i = rows.len() as u32;
                    emitting.extend(
                        tri_powers(mesh, &inst.xf, &body)
                            .into_iter()
                            .enumerate()
                            .filter(|e| e.1 > 0.0)
                            .map(|(t, p)| (i, t as u32, p)),
                    );
                    if emitting.len() as u32 > first {
                        row.extra[2] |= INST_EMITTERS;
                        row.extra[3] = first;
                    }
                }
            }
            rows.push(row);
            let at = mats.len();
            let edges = self.shading.worn.get(&inst.body.key).copied();
            // In the mesh's own space, where the graph is evaluated.
            let own = inst.body.materials.iter().any(|m| !m.graph.is_empty()).then(|| self.scene.mesh(&inst.body.key));
            let own = own.flatten().map_or([[0.0; 3]; 2], |m| own_box(&m.base().positions));
            let near = inst.body.near.as_ref().map_or(&crate::near::NONE[..], |n| n);
            let number = crate::body_number(&inst.body.id);
            graphs.extend(
                inst.body
                    .materials
                    .iter()
                    .enumerate()
                    .filter(|m| !m.1.graph.is_empty())
                    .map(|(k, m)| (at + k, m.graph.as_slice(), own, edges, number, near)),
            );
            mats.extend(body);
        }
        append_graphs(&mut mats, &graphs);
        let worn = || insts.iter().flat_map(|i| &i.body.materials);
        self.pipes.set_extras(&self.device, extras_of(worn()));
        let clear = |m: &&PageMaterial| !m.graph.is_empty() && (pack_material(m).pbr[2] > 0.0 || fed(&m.graph).glass);
        let clear = worn().any(|m| clear(&m)).then(|| extras_of(worn().filter(clear)));
        self.pipes.set_photon_graphs(&self.device, clear);
        self.bounds = bounds;
        self.emitters = alias_table(&emitting);
        let any_glass = insts.iter().any(|i| i.body.ray_mask() & crate::scene::RAY_GLASS != 0);
        self.n_inst = insts.len() as u32;
        self.set_glass(glass, any_glass);
        // A runtime array binding needs room for one element even when the
        // loop traces before the first mesh lands; n_inst keeps it unread.
        if rows.is_empty() {
            rows.push(pack_inst(&[0.0; 12], [0; 4], 0, 0));
        }
        if mats.is_empty() {
            mats.push(pack_material(&Default::default()));
        }
        let u = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        self.insts = buffer(&self.device, &self.queue, bytes(&rows), u);
        self.mats = buffer(&self.device, &self.queue, bytes(&mats), u);
        self.bind = None;
        self.write_emitters();
        self.instance_uploads += 1;
    }

    /// The emitter table into the lights buffer after the environment's
    /// tables, a bigger buffer with both when it no longer fits.
    pub(super) fn write_emitters(&mut self) {
        let base = self.env.tables.len();
        self.fit_lights(base + self.emitters.table.len());
        if !self.emitters.table.is_empty() {
            self.queue.write_buffer(&self.env.lights, base as u64 * 16, bytes(&self.emitters.table));
        }
        self.lamp_table.of = None;
    }

    /// Room for `rows` in the lights buffer. True for a new one, which holds the environment's tables alone.
    fn fit_lights(&mut self, rows: usize) -> bool {
        let need = rows as u64 * 16;
        let short = self.env.lights.size() < need;
        if short {
            self.env.lights = storage(&self.device, need.next_power_of_two(), wgpu::BufferUsages::empty());
            self.queue.write_buffer(&self.env.lights, 0, bytes(&self.env.tables));
            self.lights_made += 1;
        }
        short
    }

    /// The lamps, their tree and the photon pass's pairs into the lights buffer after the emitters, when the look's
    /// lights or what lies before them changed.
    pub(super) fn write_lamps(&mut self) {
        let of = Some((self.look.lamps.clone(), self.look.light_list()));
        if self.lamp_table.of == of {
            return;
        }
        let t = crate::lamp_tree::table(self.look.lamps.as_slice());
        let discs: Vec<[f32; 3]> = self.look.light_list().as_slice().iter().map(|x| x.color).collect();
        let targets = caustics::merge_targets(&self.caustics.spheres, caustics::MAX_TARGETS);
        let (pairs, flux) = caustics::pairs(&discs, &t.lamps, &targets);
        let first = self.env.tables.len() + self.emitters.table.len();
        let nodes = first + t.lamps.len();
        let at = [first, t.suns, nodes, nodes + t.nodes.len()].map(|v| v as u32);
        let rows = [t.lamps, t.nodes, pairs].concat();
        if self.fit_lights(first + rows.len()) {
            self.write_emitters();
        }
        if !rows.is_empty() {
            self.queue.write_buffer(&self.env.lights, first as u64 * 16, bytes(&rows));
        }
        let pairs = first + rows.len() - at[3] as usize;
        self.lamp_table = LampTable { of, at, pairs: pairs as u32, flux, targets };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_keeps_dark_fades_and_unpainted_white() {
        let unpack = |word: u32| [0, 10, 20].map(|s| (((word >> s) & 1023u32) as f32 / 1023.0).powi(2));
        assert_eq!(unpack(u32::MAX), [1.0; 3]);
        assert_eq!(unpack(pack_paint(&[-1.0, 1.5, 0.0])), [0.0, 1.0, 0.0]);
        assert_eq!(unpack(pack_paint(&[1.0, 0.0, 1.0])), [1.0, 0.0, 1.0]);
        let mut last = -1.0;
        for i in 0..=100 {
            let x = i as f32 / 10_000.0;
            let [r, g, b] = unpack(pack_paint(&[x; 3]));
            assert!(r >= last && (r - x).abs() < 0.0001, "{x} decoded to {r}");
            assert_eq!([g, b], [r; 2]);
            last = r;
        }
    }

    #[test]
    fn the_alias_table_picks_each_triangle_by_its_power() {
        let powers = [1.0, 3.0, 0.5, 2.5, 3.0];
        let e = alias_table(&powers.iter().enumerate().map(|(i, p)| (7, i as u32, *p)).collect::<Vec<_>>());
        assert_eq!((e.count, e.total), (5, 10.0));
        let mut got = [0.0f64; 5];
        for (i, row) in e.table.iter().enumerate() {
            got[i] += row[0] as f64 / 5.0;
            got[row[1].to_bits() as usize] += (1.0 - row[0] as f64) / 5.0;
            assert_eq!((row[2].to_bits(), row[3].to_bits()), (7, i as u32));
        }
        for (g, p) in got.iter().zip(powers) {
            assert!((g - p as f64 / 10.0).abs() < 1e-6, "{got:?}");
        }
    }

    #[test]
    fn a_scene_waits_for_the_kernel_with_the_edges_only_when_a_material_reads_them() {
        let op = |code: f32, k: f32| vec![[1.0, 0.0, 0.0, 0.0], [code, 0.0, 0.0, 0.0], [k, 0.0, 0.0, 0.0]];
        let of = |graph| extras_of([PageMaterial { graph, ..Default::default() }].iter());
        let near = |far: f32| {
            let mut p = op(wear::OP_EDGE, 0.0);
            p[2][0] = far;
            p
        };
        assert_eq!(of(vec![]), Extras::default());
        assert!(!of(op(crate::GRAPH_PICTURE_OP, 3.7)).wear);
        assert_eq!(of(near(2.3)), Extras { wear: true, ..Extras::default() });
    }

    #[test]
    fn a_graph_needs_the_rich_kernel_only_where_it_makes_or_roughens_glass() {
        let rich = |material: &str, ops: &[[[f32; 4]; 2]]| {
            let mut m: PageMaterial = serde_json::from_str(material).unwrap();
            m.graph = [vec![[ops.len() as f32, 0.0, 0.0, 0.0]], ops.concat()].concat();
            extras_of([m].iter()).rich
        };
        let sink = |op: f32| [[op, 11.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
        let input = |slot: f32| [[25.0, 11.0, 0.0, 0.0], [slot, 0.0, 1.0, 1.0]];
        let (clear, opaque) = (r#"{"roughness":0,"transmission":1}"#, r#"{"roughness":0.4}"#);
        assert!(!rich(clear, &[sink(20.0), sink(24.0), input(7.0)]));
        assert!(rich(clear, &[sink(21.0)]));
        assert!(!rich(opaque, &[sink(21.0)]) && rich(opaque, &[input(0.0)]));
        let metal = r#"{"roughness":0.4,"transmission":1,"metalness":1}"#;
        assert!(!rich(metal, &[sink(21.0)]) && rich(metal, &[sink(22.0)]));
        let coated = r#"{"roughness":0,"transmission":1,"clearcoatRoughness":0.5}"#;
        assert!(!rich(coated, &[]) && rich(coated, &[input(8.0)]));
    }

    #[test]
    fn a_triangle_lights_by_its_world_area() {
        let mesh = Mesh {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let glow = pack_material(&crate::material::PageMaterial {
            emissive: Some([1.0; 3]),
            emissive_intensity: Some(4.0),
            ..Default::default()
        });
        let xf = [2.0, 0.0, 0.0, 5.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        assert!((tri_powers(&mesh, &xf, &[glow])[0] - 0.5 * 6.0 * 4.0).abs() < 1e-4);
        let none = pack_material(&crate::material::PageMaterial { no_light: true, ..Default::default() });
        assert_eq!(tri_powers(&mesh, &xf, &[none]), vec![0.0]);
    }
}
