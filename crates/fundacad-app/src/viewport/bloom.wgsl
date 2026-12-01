// three's UnrealBloomPass after its high pass (studio.wgsl fs_studio_bright): a separable Gaussian per mip, each mip
// read from the one before, then the mips' weighted sum added to the frame before the tone map.

struct P {
  // Blur: xy one texel of the target along the blur direction in uv, z the centre weight, w the tap pairs.
  // Compose: x strength, y radius, z 1 when the shader encodes sRGB itself.
  head: vec4<f32>,
  offsets: array<vec4<f32>, 3>,
  weights: array<vec4<f32>, 3>,
}

@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var src: texture_2d<f32>;
@group(0) @binding(3) var mip0: texture_2d<f32>;
@group(0) @binding(4) var mip1: texture_2d<f32>;
@group(0) @binding(5) var mip2: texture_2d<f32>;
@group(0) @binding(6) var mip3: texture_2d<f32>;
@group(0) @binding(7) var mip4: texture_2d<f32>;

struct Quad {
  @builtin(position) clip: vec4<f32>,
  @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Quad {
  let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  var out: Quad;
  out.clip = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  out.uv = vec2<f32>(xy.x, 1.0 - xy.y);
  return out;
}

@fragment
fn fs_blur(in: Quad) -> @location(0) vec4<f32> {
  var sum = textureSampleLevel(src, smp, in.uv, 0.0).rgb * p.head.z;
  for (var i = 0u; i < u32(p.head.w); i++) {
    let off = p.head.xy * p.offsets[i / 4u][i % 4u];
    let w = p.weights[i / 4u][i % 4u];
    sum += (textureSampleLevel(src, smp, in.uv + off, 0.0).rgb + textureSampleLevel(src, smp, in.uv - off, 0.0).rgb) * w;
  }
  return vec4<f32>(sum, 1.0);
}

const START: f32 = 0.76;
const DESATURATION: f32 = 0.15;

fn tone(c_in: vec3<f32>) -> vec3<f32> {
  var c = c_in;
  let x = min(c.r, min(c.g, c.b));
  var offset = 0.04;
  if (x < 0.08) {
    offset = x - 6.25 * x * x;
  }
  c = c - vec3<f32>(offset);
  let peak = max(c.r, max(c.g, c.b));
  if (peak < START) {
    return c;
  }
  let d = 1.0 - START;
  let new_peak = 1.0 - d * d / (peak + d - START);
  c = c * (new_peak / peak);
  let g = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
  return mix(c, vec3<f32>(new_peak), g);
}

// composerColor.ts inverseNeutral: the light a tone mapped colour came from.
fn untone(y_in: vec3<f32>) -> vec3<f32> {
  var y = max(y_in, vec3<f32>(0.0));
  let top = min(max(y.r, max(y.g, y.b)), 0.999);
  if (top >= START) {
    let d = 1.0 - START;
    let peak = d * d / (1.0 - top) - d + START;
    let g = 1.0 - 1.0 / (DESATURATION * (peak - top) + 1.0);
    y = max(vec3<f32>(0.0), (min(y, vec3<f32>(top)) - top * g) / (1.0 - g) * peak / top);
  }
  let m = min(y.r, min(y.g, y.b));
  var xm = m + 0.04;
  if (m < 0.04) {
    xm = sqrt(m / 6.25);
  }
  return y + vec3<f32>(xm - m);
}

fn factor(f: f32) -> f32 {
  return mix(f, 1.2 - f, p.head.y);
}

@fragment
fn fs_compose(in: Quad) -> @location(0) vec4<f32> {
  let shown = textureLoad(src, vec2<i32>(in.clip.xy), 0);
  let encoded = p.head.z > 0.5;
  var y = shown.rgb;
  if (encoded) {
    y = pow(y, vec3<f32>(2.2));
  }
  let glow = (factor(1.0) * textureSampleLevel(mip0, smp, in.uv, 0.0).rgb
    + factor(0.8) * textureSampleLevel(mip1, smp, in.uv, 0.0).rgb
    + factor(0.6) * textureSampleLevel(mip2, smp, in.uv, 0.0).rgb
    + factor(0.4) * textureSampleLevel(mip3, smp, in.uv, 0.0).rgb
    + factor(0.2) * textureSampleLevel(mip4, smp, in.uv, 0.0).rgb) * p.head.x;
  // Added to the light before the tone map as FundaCAD 1's OutputPass has it, as a difference so a pixel with no
  // glow keeps exactly what the scene drew.
  let x = untone(y);
  var out = y + tone(x + glow) - tone(x);
  if (encoded) {
    out = pow(clamp(out, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
  }
  return vec4<f32>(out, shown.a);
}
