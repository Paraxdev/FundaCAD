// The bakes studio_look.rs reads back: the key light's depth, the contact darkness and body heights seen from under
// the floor, and the sky those bodies hide from each floor point.

struct Bake {
  view_proj: mat4x4<f32>,
  // x: the floor's height, y: its reach, z: the model's height, which the stored heights are a share of.
  floor: vec4<f32>,
}

@group(0) @binding(0) var<uniform> bake: Bake;

struct Out {
  @builtin(position) clip: vec4<f32>,
  @location(0) height: f32,
}

@vertex
fn vs_bake(@location(0) position: vec3<f32>, @location(1) at: vec3<f32>) -> Out {
  let p = position + at;
  return Out(bake.view_proj * vec4<f32>(p, 1.0), p.z);
}

// Drawn with a max blend over a clear of zero: r the contact darkness of the lowest body, g one less the lowest
// height, b the highest and a the coverage. Every channel is zero where no body is, so a bilinear tap divided by a
// gives the heights of the bodies alone.
@fragment
fn fs_contact(in: Out) -> @location(0) vec4<f32> {
  let h = in.height - bake.floor.x;
  let k = 1.0 - clamp(h / max(bake.floor.y, 1e-6), 0.0, 1.0);
  let n = clamp(h / max(bake.floor.z, 1e-6), 0.0, 1.0);
  return vec4<f32>(k, 1.0 - n, n, 1.0);
}

struct Sky {
  contact_view_proj: mat4x4<f32>,
  inverse: mat4x4<f32>,
  // x: the floor's height, y: how far round a point to look, z: the model's height, w: the sky map's side.
  floor: vec4<f32>,
}

@group(0) @binding(1) var<uniform> sky: Sky;
@group(0) @binding(2) var heights: texture_2d<f32>;
@group(0) @binding(3) var heights_smp: sampler;

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

const SKY_DIRS: i32 = 32;
const SKY_STEPS: i32 = 24;

// The lowest and highest body over q, z under 0.5 where none covers it.
fn column(q: vec2<f32>) -> vec3<f32> {
  let p = sky.contact_view_proj * vec4<f32>(q, sky.floor.x, 1.0);
  let uv = p.xy / p.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  let t = textureSampleLevel(heights, heights_smp, uv, 0.0);
  let a = max(t.a, 1e-6);
  return vec3<f32>((1.0 - t.g / a) * sky.floor.z, t.b / a * sky.floor.z, t.a);
}

// studio_look.rs floor_sky_occlusion is the CPU twin. Each step along a direction stands for a ring of the floor,
// and a body over it hides the elevations from its bottom seen across the ring's far edge to its top seen across
// the near edge, a span of cos² elevation. The spans merge so overlapping rings count once.
fn sky_hidden(at: vec2<f32>) -> f32 {
  let reach = sky.floor.y;
  if (reach <= 0.0) {
    return 0.0;
  }
  var hidden = 0.0;
  for (var i = 0; i < SKY_DIRS; i++) {
    let a = (f32(i) + 0.5) * 6.2831853 / f32(SKY_DIRS);
    let dir = vec2<f32>(cos(a), sin(a));
    var lo: array<f32, SKY_STEPS>;
    var hi: array<f32, SKY_STEPS>;
    var n = 0;
    for (var k = 0; k < SKY_STEPS; k++) {
      let t = (f32(k) + 0.5) / f32(SKY_STEPS);
      let c = column(at + dir * t * t * reach);
      let near = f32(k) / f32(SKY_STEPS);
      let far = f32(k + 1) / f32(SKY_STEPS);
      let dn = near * near * reach;
      let df = far * far * reach;
      let s = dn * dn / (dn * dn + c.y * c.y + 1e-12);
      let e = df * df / (df * df + c.x * c.x + 1e-12);
      if (c.z < 0.5 || e <= s) {
        continue;
      }
      var j = n;
      while (j > 0 && lo[j - 1] > s) {
        lo[j] = lo[j - 1];
        hi[j] = hi[j - 1];
        j--;
      }
      lo[j] = s;
      hi[j] = e;
      n++;
    }
    var end = 0.0;
    for (var j = 0; j < n; j++) {
      hidden += max(hi[j] - max(lo[j], end), 0.0);
      end = max(end, hi[j]);
    }
  }
  return hidden / f32(SKY_DIRS);
}

@fragment
fn fs_sky(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  let uv = at.xy / sky.floor.w;
  let w = sky.inverse * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
  return vec4<f32>(sky_hidden(w.xy / w.w), 0.0, 0.0, 1.0);
}
