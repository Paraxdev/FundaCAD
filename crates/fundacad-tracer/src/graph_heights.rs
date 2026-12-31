//! How far a material's Displacement moves points of a body's surface, by the same graph.wgsl interpreter that draws the
//! material, so the moved surface and the pattern on it agree.

use crate::graph_gpu::{Failure, Runner};
use crate::wear;

#[cfg(test)]
#[path = "graph_heights_tests.rs"]
mod tests;

const WORKGROUP: usize = 64;
/// Points per dispatch, few enough that a heavy program stays well under the driver's time limit.
const BATCH: usize = 1 << 14;

const MAIN: &str = r#"
struct Params { count: u32, edges: u32, foot: f32, worn: u32 }
// `h` holds u until the height is there.
struct Point { p: vec3f, h: f32, n: vec3f, v: f32 }
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> program: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> points: array<Point>;
@group(0) @binding(3) var graph_pictures: texture_2d_array<f32>;

fn graph_op(i: u32) -> vec4f {
  return program[i];
}

fn graph_edge(i: u32) -> vec4f {
  return program[params.edges + i];
}

// The moved surface stays put while the eye moves, so what depends on the eye sees every point from straight above.
fn graph_camera() -> GCam {
  return GCam(vec3f(0.0, 0.0, 1e4), 1.0, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0, 0.0, -1.0), vec2f(1e3));
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.count) {
    return;
  }
  let at = points[id.x];
  g_outer_a = vec4f(0.0, 0.0, 0.0, -1.0);
  g_inner_a = vec4f(0.0, 0.0, 0.0, -1.0);
  if (params.worn != 0u) {
    let last = program[params.edges - 1u].xy;
    graph_wear(at.p, at.n, 0u, last);
  }
  g_foot = params.foot;
  g_uv = vec2f(at.h, at.v);
  points[id.x].h = graph_run(at.p, at.n, at.n).height.x;
}
"#;

pub fn shader_source() -> String {
    format!("{}\n{}", crate::GRAPH_WGSL, MAIN)
}

pub struct GraphHeights(Runner);

impl GraphHeights {
    /// On a device of its own, picked as [`Runner::new`] does.
    pub fn new(prefer: Option<&str>) -> Result<GraphHeights, String> {
        Runner::new(prefer, "displacement", &shader_source()).map(GraphHeights)
    }

    pub fn set_pictures(&self, atlas: &crate::pictures::Atlas) {
        self.0.set_pictures(atlas);
    }

    /// The program's height in mm at each point and normal. `program` ends with its body's row, `edges` are the body's
    /// [`wear::field`] rows, needed when the program measures to them, and `foot` the mm between points, under which a
    /// pattern fades to its mean. `uvs` are the points' texture coordinates, empty for none. `stop` is asked between
    /// batches and gives an empty answer.
    pub fn heights(
        &self,
        program: &[[f32; 4]],
        edges: &[[f32; 4]],
        points: &[([f32; 3], [f32; 3])],
        uvs: &[[f32; 2]],
        foot: f32,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<f32>, Failure> {
        let [outer, inner] = wear::reach(program);
        let worn = !edges.is_empty() && outer + inner > 0.0;
        let mut rows = program.to_vec();
        rows.push([outer, inner, 0.0, 0.0]);
        let first = rows.len() as u32;
        rows.extend_from_slice(if worn { edges } else { &[] });
        let mut out = Vec::with_capacity(points.len());
        for (b, batch) in points.chunks(BATCH).enumerate() {
            if stop() {
                return Ok(vec![]);
            }
            let data: Vec<u8> = batch
                .iter()
                .enumerate()
                .flat_map(|(i, (p, n))| {
                    let [u, v] = uvs.get(b * BATCH + i).copied().unwrap_or([1e30; 2]);
                    [p[0], p[1], p[2], u, n[0], n[1], n[2], v]
                })
                .flat_map(f32::to_le_bytes)
                .collect();
            let groups = [batch.len().div_ceil(WORKGROUP) as u32, 1];
            let params = [batch.len() as u32, first, foot.to_bits(), worn as u32];
            let done = self.0.run(params, &rows, &data, groups)?;
            out.extend(done.chunks_exact(32).map(|r| f32::from_le_bytes([r[12], r[13], r[14], r[15]])));
        }
        Ok(out)
    }
}
