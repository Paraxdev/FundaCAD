// ao.rs: the horizon search over the solid bodies' world position and normal, blended into the history.
// `visibility` mirrors ao.rs's CPU twin, keep the two alike.

struct Ao {
  view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  axis: vec4<f32>,
  right: vec4<f32>,
  up: vec4<f32>,
  frame: vec4<f32>,
}

@group(0) @binding(0) var<uniform> ao: Ao;
@group(0) @binding(1) var pos_map: texture_2d<f32>;
@group(0) @binding(2) var normal_map: texture_2d<f32>;
@group(0) @binding(3) var history: texture_2d<f32>;

const PI: f32 = 3.14159265;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn to_px(p: vec3<f32>) -> vec2<f32> {
  let c = ao.view_proj * vec4<f32>(p, 1.0);
  return (c.xy / c.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * vec2<f32>(textureDimensions(pos_map));
}

fn noise(px: vec2<f32>) -> f32 {
  return fract(52.982918 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

fn at(q: vec2<f32>) -> vec4<f32> {
  let size = vec2<i32>(textureDimensions(pos_map));
  let i = vec2<i32>(floor(q));
  if (any(i < vec2<i32>(0)) || any(i >= size)) {
    return vec4<f32>(0.0);
  }
  return textureLoad(pos_map, i, 0);
}

// One side's horizon cosine after the sample at `q`. A helper per side instead of an inner loop indexing `hc[side]`:
// FXC cannot write a vector component by a dynamic index, so it tried to unroll the whole search and gave up.
fn horizon(q: vec2<f32>, p: vec3<f32>, axis: vec3<f32>, v: vec3<f32>, radius: f32, low: f32, best: f32) -> f32 {
  let s = at(q);
  if (s.w < 0.5) {
    return best;
  }
  var d = s.xyz - p;
  d = d - axis * dot(d, axis);
  let dist = length(d);
  if (dist < 1e-6) {
    return best;
  }
  let fall = clamp(1.0 - dist * dist / (radius * radius), 0.0, 1.0);
  return max(best, low + (dot(d, v) / dist - low) * fall);
}

fn arc(h: f32, cos_n: f32, ang_n: f32) -> f32 {
  return (cos_n + 2.0 * h * sin(ang_n) - cos(2.0 * h - ang_n)) / 4.0;
}

fn visibility(px: vec2<f32>) -> f32 {
  let here = at(px);
  if (here.w < 0.5) {
    return 1.0;
  }
  let p = here.xyz;
  let n = normalize(textureLoad(normal_map, vec2<i32>(floor(px)), 0).xyz);
  let v = select(normalize(ao.eye.xyz - p), ao.axis.xyz, ao.axis.w > 0.5);
  let radius = ao.right.w;
  let r_px = min(length(to_px(p + ao.right.xyz * radius) - to_px(p)), ao.frame.w);
  if (r_px < 1.0) {
    return 1.0;
  }
  let frame = ao.frame.x;
  let slices = u32(ao.frame.y);
  let steps = u32(ao.frame.z);
  let turn = fract(noise(px) + frame * 0.618034);
  let jitter = fract(noise(px.yx + vec2<f32>(17.0)) + frame * 0.7548777);
  var seen = 0.0;
  var open = 0.0;
  for (var s = 0u; s < slices; s++) {
    let phi = (f32(s) + turn) * PI / f32(slices);
    let omega = vec2<f32>(cos(phi), -sin(phi));
    let dir = ao.right.xyz * cos(phi) + ao.up.xyz * sin(phi);
    let axis = normalize(cross(dir, v));
    let ortho = cross(v, axis);
    let pn = n - axis * dot(n, axis);
    let pl = length(pn);
    if (pl < 1e-4) {
      continue;
    }
    let cos_n = clamp(dot(pn, v) / pl, -1.0, 1.0);
    let ang_n = sign(dot(ortho, pn)) * acos(cos_n);
    let low = vec2<f32>(cos(ang_n + PI * 0.5), cos(ang_n - PI * 0.5));
    var hc = low;
    for (var k = 0u; k < steps; k++) {
      let t = (f32(k) + jitter) / f32(steps);
      let off = omega * max(t * t * r_px, f32(k) + 1.0);
      hc.x = horizon(px + off, p, axis, v, radius, low.x, hc.x);
      hc.y = horizon(px - off, p, axis, v, radius, low.y, hc.y);
    }
    let h0 = ang_n + clamp(-acos(clamp(hc.y, -1.0, 1.0)) - ang_n, -PI * 0.5, PI * 0.5);
    let h1 = ang_n + clamp(acos(clamp(hc.x, -1.0, 1.0)) - ang_n, -PI * 0.5, PI * 0.5);
    seen += pl * (arc(h0, cos_n, ang_n) + arc(h1, cos_n, ang_n));
    open += pl * (arc(ang_n - PI * 0.5, cos_n, ang_n) + arc(ang_n + PI * 0.5, cos_n, ang_n));
  }
  if (open <= 0.0) {
    return 1.0;
  }
  return clamp(seen / open, 0.0, 1.0);
}

@fragment
fn fs_ao(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let px = floor(frag.xy);
  let fresh = visibility(px);
  let before = textureLoad(history, vec2<i32>(px), 0).r;
  return vec4<f32>(mix(before, fresh, ao.up.w), 0.0, 0.0, 1.0);
}
