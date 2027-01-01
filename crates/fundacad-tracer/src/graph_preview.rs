//! A material graph program evaluated over a flat square on the GPU, the small picture the node editor shows above a
//! node: the same graph.wgsl interpreter the studio view and the tracer run, so the picture matches what they draw.

use crate::graph_gpu::Runner;
pub use crate::graph_gpu::{backends, Failure};

#[cfg(test)]
#[path = "graph_preview_tests.rs"]
mod tests;

const WORKGROUP: u32 = 8;

/// The ops that sample a pattern, their k.x the feature scale in mm, as graph.wgsl reads them.
const PATTERNS: [f32; 11] = [2.0, 3.0, 4.0, 5.0, 6.0, 12.0, 13.0, 61.0, 62.0, 63.0, WEAVE];

/// Each instruction whose pattern has a size, by its two rows.
fn sized(program: &[[f32; 4]]) -> impl Iterator<Item = (&[f32; 4], &[f32; 4])> {
    let count = program.first().map_or(0, |h| h[0].max(0.0) as usize);
    (0..count).filter_map(|i| Some((program.get(1 + 2 * i)?, program.get(2 + 2 * i)?)))
}

/// The side in mm a program's preview covers: `least`, widened so the largest pattern in it shows ten features.
pub fn span(program: &[[f32; 4]], least: f32) -> f32 {
    sized(program)
        .filter_map(|(h, k)| match h[0] {
            PICTURE => Some(k[0] * 1.1),
            TILES => Some(k[0] * 4.0),
            GROWN => Some(k[0] * if k[3] > 3.5 { 2.5 } else { 10.0 }),
            CHIPS => Some(k[0] * 3.0),
            TIMBER => Some(k[0] * 14.0),
            STRANDS => Some(k[0] * 2.0),
            FADE => Some(k[1]),
            crate::near::OP_NEAR => Some(k[0] * 2.0),
            op => PATTERNS.contains(&op).then_some(k[0] * 10.0),
        })
        .chain(crate::wear::reach(program).map(|r| r * 2.0))
        .fold(least, f32::max)
}

/// The size in mm of what each pattern in a program repeats, or of what it changes over.
pub fn features(program: &[[f32; 4]]) -> impl Iterator<Item = f32> + '_ {
    sized(program)
        .filter_map(|(h, k)| match h[0] {
            PICTURE => Some(k[0] * 0.04),
            TILES => Some(k[0] * 0.25),
            GROWN => Some(k[0]),
            CHIPS => Some(k[1]),
            TIMBER => Some(k[0]),
            STRANDS => Some(k[1]),
            FADE => Some(k[1]),
            crate::near::OP_NEAR => Some(k[0]),
            op => PATTERNS.contains(&op).then_some(k[0]),
        })
        .chain(crate::wear::reach(program))
        .filter(|f| *f > 0.0)
}

/// The side in mm of a part on which the woven cloth and the pressed chips in a program read as cloth and chips, 0
/// for a program with neither.
pub fn cloth(program: &[[f32; 4]]) -> f32 {
    sized(program)
        .map(|(h, k)| match h[0] {
            WEAVE => k[0] * 28.0,
            CHIPS => k[0] * 6.0,
            _ => 0.0,
        })
        .fold(0.0, f32::max)
}

/// The Picture op, its k.x the picture's width in mm. The square shows it once.
const PICTURE: f32 = 14.0;
/// The tiles, wood and marble, and the gradient by position, whose length is in k.y.
const TILES: f32 = 60.0;
const GROWN: f32 = 65.0;
const FADE: f32 = 66.0;
/// Woven cloth, and the chips of thread, whose width is in k.y.
const WEAVE: f32 = 70.0;
const CHIPS: f32 = 71.0;
const TIMBER: f32 = 80.0;
const STRANDS: f32 = 82.0;

const MAIN: &str = r#"
struct Params { side: u32, span: f32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> program: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> pixels: array<u32>;
@group(0) @binding(3) var graph_pictures: texture_2d_array<f32>;

const TILT = 0.6;
fn middle() -> vec3f {
  return vec3f(0.0, 0.0, 0.37 * params.span + 1.3);
}
// The square stands in for a body around its middle, with a number of its own.
fn graph_op(i: u32) -> vec4f {
  let row = program[min(i, arrayLength(&program) - 1u)];
  if (i == 0u) {
    return vec4f(row.x, middle());
  }
  return select(row, vec4f(vec3f(0.5 * params.span), 0.5), i > 2u * u32(program[0].x));
}

fn graph_edge(i: u32) -> vec4f {
  return vec4f(0.0);
}

// The eye the direction to it goes by, looking straight at the square, which fills its view.
fn graph_camera() -> GCam {
  let along = vec3f(0.0, cos(TILT), sin(TILT));
  let n = vec3f(0.0, -sin(TILT), cos(TILT));
  return GCam(middle() + n * 0.3 * params.span, 0.0, vec3f(1.0, 0.0, 0.0), along, -n, vec2f(0.5 / 0.3));
}

fn to_srgb(c: f32) -> f32 {
  let x = clamp(c, 0.0, 1.0);
  return select(1.055 * pow(x, 1.0 / 2.4) - 0.055, 12.92 * x, x <= 0.0031308);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.side || id.y >= params.side) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / f32(params.side);
  // Row 0 is the top of the picture, so y grows up the plane as it does on a part's face.
  let s = vec2f(uv.x - 0.5, 0.5 - uv.y) * params.span;
  // A plane tilted off z = 0 and lifted off it, so a 2D noise (flat along z) and a 3D one differ, and the eye close
  // over its middle, so the view angle and a Fresnel's rise change across it.
  let along = vec3f(0.0, cos(TILT), sin(TILT));
  let n = vec3f(0.0, -sin(TILT), cos(TILT));
  let mid = middle();
  let p = mid + vec3f(s.x, 0.0, 0.0) + along * s.y;
  let v = normalize(mid + n * (0.3 * params.span) - p);
  // Slanted edges a quarter tile apart, outer and inner in turn: they stay in sight where a tile crops the square.
  let apart = 0.5 * params.span;
  let u = s.x - 0.3 * s.y;
  let outer = (floor(u / apart) + 0.5) * apart;
  let inner = round(u / apart) * apart;
  let run = vec3f(0.3 * params.span, 0.0, 0.0) + along * params.span;
  g_outer_a = vec4f(mid + vec3f(outer, 0.0, 0.0) - run, 0.0);
  g_outer_b = mid + vec3f(outer, 0.0, 0.0) + run;
  g_inner_a = vec4f(mid + vec3f(inner, 0.0, 0.0) - run, 0.0);
  g_inner_b = mid + vec3f(inner, 0.0, 0.0) + run;
  g_flat = true;
  g_foot = params.span / f32(params.side);
  let o = graph_run(p, n, v);
  // A picture's transparent parts show a pale checker.
  let square = (id.x / 8u + id.y / 8u) & 1u;
  let rgb = mix(vec3f(select(0.5, 0.65, square == 0u)), o.base.rgb, o.base.w);
  let c = vec3f(to_srgb(rgb.r), to_srgb(rgb.g), to_srgb(rgb.b));
  let b = vec3u(round(c * 255.0));
  pixels[id.y * params.side + id.x] = b.x | (b.y << 8u) | (b.z << 16u) | (255u << 24u);
}
"#;

/// The preview shader: the interpreter and the entry point that runs it over the square.
pub fn shader_source() -> String {
    format!("{}\n{}", crate::GRAPH_WGSL, MAIN)
}

pub struct GraphPreview(Runner);

impl GraphPreview {
    /// On a device of its own, picked as [`Runner::new`] does.
    pub fn new(prefer: Option<&str>) -> Result<GraphPreview, String> {
        Runner::new(prefer, "node previews", &shader_source()).map(GraphPreview)
    }

    /// The pictures later renders sample, uploaded when they are another set than the last.
    pub fn set_pictures(&self, atlas: &crate::pictures::Atlas) {
        self.0.set_pictures(atlas);
    }

    /// The program over a `span` mm square as `side` x `side` RGBA bytes in sRGB, the top row first.
    pub fn render(&self, program: &[[f32; 4]], side: u32, span: f32) -> Result<Vec<u8>, Failure> {
        // One row more than the program, which is the half box a Picture reads.
        let mut ops = program.to_vec();
        ops.resize(program.len().max(1) + 1, [0.0; 4]);
        let groups = side.div_ceil(WORKGROUP);
        let blank = vec![0u8; (side * side * 4) as usize];
        self.0.run([side, span.to_bits(), 0, 0], &ops, &blank, [groups, groups])
    }
}
