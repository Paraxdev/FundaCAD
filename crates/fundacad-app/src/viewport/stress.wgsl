// The head of shader.wgsl's Uniforms, bound to the same buffer.
struct Uniforms {
  view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  encode_srgb: vec4<f32>,
  clip: vec4<f32>,
  shade: vec4<f32>,
  hatch: vec4<f32>,
}

struct Stress {
  // x: how many times its displacement each vertex moves, y: the opacity, below 1 blended over what is behind.
  deform: vec4<f32>,
  // xyz: the middle of the section cap on the plane, w: half its side. Off when w is zero.
  cap: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var<uniform> s: Stress;

struct Varying {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) color: vec3<f32>,
}

fn cut(world: vec3<f32>) -> bool {
  let side = (dot(u.clip.xyz, world) - u.clip.w) / length(u.clip.xyz);
  return side > -1e-4 * max(1.0, abs(u.clip.w));
}

@vertex
fn vs(@location(0) position: vec3<f32>, @location(1) displacement: vec3<f32>, @location(2) color: vec3<f32>) -> Varying {
  var out: Varying;
  let world = position + displacement * s.deform.x;
  out.clip = u.view_proj * vec4<f32>(world, 1.0);
  out.world = world;
  out.color = color;
  return out;
}

@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
  // shader.wgsl's cut, so the overlay opens on the section plane where the bodies do.
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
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
  return vec4<f32>(rgb, s.deform.y);
}

// shader.wgsl's section count and cap, so the overlay gets the bodies' hatched cap where the plane cuts it.
@fragment
fn fs_count(in: Varying) {
  if (cut(in.world)) {
    discard;
  }
}

fn tone(raw: vec3<f32>) -> vec3<f32> {
  var base = vec3<f32>(0.62, 0.66, 0.72);
  if (dot(u.shade.xyz, u.shade.xyz) > 0.0) {
    let c = dot(raw, u.shade.xyz);
    if (c > 0.02) {
      base = vec3<f32>(0.22, 0.62, 0.3);
    } else if (c < -0.02 && degrees(acos(min(-c, 1.0))) < u.shade.w) {
      base = vec3<f32>(0.8, 0.16, 0.1);
    } else {
      base = vec3<f32>(0.18, 0.44, 0.8);
    }
  }
  return base;
}

@vertex
fn vs_cap(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let n = normalize(u.clip.xyz);
  var a = vec3<f32>(1.0, 0.0, 0.0);
  if (abs(n.x) > 0.9) {
    a = vec3<f32>(0.0, 1.0, 0.0);
  }
  let side = normalize(cross(n, a)) * s.cap.w;
  let up = normalize(cross(n, side)) * s.cap.w;
  let corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
  );
  let c = corners[i];
  return u.view_proj * vec4<f32>(s.cap.xyz + side * c.x + up * c.y, 1.0);
}

@fragment
fn fs_cap(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let colour = tone(normalize(u.clip.xyz));
  let pitch = u.hatch.x;
  let half_width = u.hatch.y * 0.5;
  let t = abs((frag.x + frag.y) % pitch - pitch * 0.5);
  let stripe = 1.0 - smoothstep(half_width - 0.8, half_width + 0.8, t);
  var rgb = mix(colour * 0.42, mix(colour, vec3<f32>(1.0), 0.25), stripe);
  if (u.encode_srgb.x > 0.5) {
    rgb = pow(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
  }
  return vec4<f32>(rgb, 1.0);
}
