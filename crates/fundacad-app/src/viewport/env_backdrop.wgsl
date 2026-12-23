struct Backdrop {
  right: vec4<f32>,
  up: vec4<f32>,
  fwd: vec4<f32>,
  // x the light's scale, y the turn in revolutions, z 1 when the target needs sRGB written
  tune: vec4<f32>,
}
@group(0) @binding(0) var<uniform> b: Backdrop;
@group(0) @binding(1) var pano: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

const PI: f32 = 3.14159265;

struct Out {
  @builtin(position) clip: vec4<f32>,
  @location(0) ndc: vec2<f32>,
}

@vertex
fn vs_backdrop(@builtin(vertex_index) i: u32) -> Out {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
  var out: Out;
  out.clip = vec4<f32>(p, 1.0, 1.0);
  out.ndc = p;
  return out;
}

@fragment
fn fs_backdrop(in: Out) -> @location(0) vec4<f32> {
  let d = normalize(b.fwd.xyz + in.ndc.x * b.right.xyz + in.ndc.y * b.up.xyz);
  let uv = vec2<f32>(0.5 - atan2(d.y, d.x) / (2.0 * PI) - b.tune.y, acos(clamp(d.z, -1.0, 1.0)) / PI);
  let c = neutral(textureSampleLevel(pano, smp, uv, 0.0).rgb * b.tune.x);
  if (b.tune.z > 0.5) {
    return vec4<f32>(pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), 1.0);
  }
  return vec4<f32>(c, 1.0);
}
