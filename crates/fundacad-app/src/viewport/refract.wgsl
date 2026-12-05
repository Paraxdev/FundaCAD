// The opaque scene behind the glass (refract.rs): copied out once the solid bodies are drawn, then halved down a
// mip chain, so a rough glass reads a blurred level as three's transmission target does.

struct Chain {
  // x: 1 when the source holds values the shader sRGB encoded. yzw: the clear colour as the source holds it.
  decode: vec4<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var<uniform> chain: Chain;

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
fn fs_first(in: Quad) -> @location(0) vec4<f32> {
  let c = textureSampleLevel(src, smp, in.uv, 0.0).rgb;
  // The empty background goes transparent, premultiplied, so the glass sees the room there as a render would.
  if (all(abs(c - chain.decode.yzw) < vec3<f32>(0.002))) {
    return vec4<f32>(0.0);
  }
  return vec4<f32>(select(c, pow(c, vec3<f32>(2.2)), chain.decode.x > 0.5), 1.0);
}

// Four bilinear taps a source texel off the middle: a tent over 4x4 texels, smooth enough to sample between levels.
@fragment
fn fs_down(in: Quad) -> @location(0) vec4<f32> {
  let t = 1.0 / vec2<f32>(textureDimensions(src));
  var c = textureSampleLevel(src, smp, in.uv + vec2<f32>(-t.x, -t.y), 0.0);
  c += textureSampleLevel(src, smp, in.uv + vec2<f32>(t.x, -t.y), 0.0);
  c += textureSampleLevel(src, smp, in.uv + vec2<f32>(-t.x, t.y), 0.0);
  c += textureSampleLevel(src, smp, in.uv + vec2<f32>(t.x, t.y), 0.0);
  return c * 0.25;
}
