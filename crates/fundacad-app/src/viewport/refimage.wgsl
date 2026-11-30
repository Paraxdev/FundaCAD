// The head of shader.wgsl's Uniforms, bound to the same buffer.
struct Uniforms {
  view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  encode_srgb: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct Quad {
  @builtin(position) clip: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) alpha: f32,
}

@vertex
fn vs(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) alpha: f32) -> Quad {
  var out: Quad;
  let clip = u.view_proj * vec4<f32>(position, 1.0);
  // Toward the eye like a datum, so an image on a face shows on it.
  out.clip = vec4<f32>(clip.xy, clip.z - 4e-5 * clip.w, clip.w);
  out.uv = uv;
  out.alpha = alpha;
  return out;
}

@fragment
fn fs(in: Quad) -> @location(0) vec4<f32> {
  let c = textureSample(picture, picture_sampler, in.uv);
  var rgb = c.rgb;
  if (u.encode_srgb.x > 0.5) {
    rgb = pow(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
  }
  return vec4<f32>(rgb, c.a * in.alpha);
}
