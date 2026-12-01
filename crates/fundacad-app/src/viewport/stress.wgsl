// The head of shader.wgsl's Uniforms, bound to the same buffer.
struct Uniforms {
  view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  encode_srgb: vec4<f32>,
  clip: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
// x: how many times its displacement each vertex moves, y: the opacity, below 1 blended over what is behind.
@group(1) @binding(0) var<uniform> deform: vec4<f32>;

struct Varying {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) color: vec3<f32>,
}

@vertex
fn vs(@location(0) position: vec3<f32>, @location(1) displacement: vec3<f32>, @location(2) color: vec3<f32>) -> Varying {
  var out: Varying;
  let world = position + displacement * deform.x;
  out.clip = u.view_proj * vec4<f32>(world, 1.0);
  out.world = world;
  out.color = color;
  return out;
}

@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
  // shader.wgsl's cut, so the overlay opens on the section plane where the bodies do.
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0) {
    let side = (dot(u.clip.xyz, in.world) - u.clip.w) / length(u.clip.xyz);
    if (side > -1e-4 * max(1.0, abs(u.clip.w))) {
      discard;
    }
  }
  // Flat shaded from screen derivatives, as FundaCAD 1's overlay is, so bending needs no new normals.
  var n = normalize(cross(dpdx(in.world), dpdy(in.world)));
  let view_dir = normalize(u.eye.xyz - in.world);
  if (dot(n, view_dir) < 0.0) {
    n = -n;
  }
  let key = normalize(vec3<f32>(0.4, -0.5, 0.8));
  let fill = normalize(vec3<f32>(-0.6, 0.4, 0.2));
  let light = 0.4 + 0.4 * max(dot(n, view_dir), 0.0) + 0.25 * max(dot(n, key), 0.0) + 0.1 * max(dot(n, fill), 0.0);
  var rgb = in.color * min(light, 1.0);
  if (u.encode_srgb.x > 0.5) {
    rgb = pow(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
  }
  return vec4<f32>(rgb, deform.y);
}
