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
  @location(2) highlight: vec4<f32>,
}

@vertex
fn vs(
  @location(0) position: vec3<f32>,
  @location(1) uv: vec2<f32>,
  @location(2) alpha: f32,
  @location(3) highlight: vec4<f32>,
) -> Quad {
  var out: Quad;
  let clip = u.view_proj * vec4<f32>(position, 1.0);
  // Toward the eye like a datum, so an image on a face shows on it.
  out.clip = vec4<f32>(clip.xy, clip.z - 4e-5 * u.eye.w * clip.w, clip.w);
  out.uv = uv;
  out.alpha = alpha;
  out.highlight = highlight;
  return out;
}

@fragment
fn fs(in: Quad) -> @location(0) vec4<f32> {
  let c = textureSample(picture, picture_sampler, in.uv);
  var rgb = c.rgb;
  var a = c.a * in.alpha;
  // The selected image: a light accent wash and a two pixel accent outline along its edge.
  let px = min(in.uv, vec2<f32>(1.0) - in.uv) / max(fwidth(in.uv), vec2<f32>(1e-6));
  if (in.highlight.a > 0.5) {
    rgb = mix(rgb, in.highlight.rgb, 0.12);
    if (min(px.x, px.y) < 2.0) {
      rgb = in.highlight.rgb;
      a = 1.0;
    }
  }
  if (u.encode_srgb.x > 0.5) {
    rgb = pow(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
  }
  return vec4<f32>(rgb, a);
}
