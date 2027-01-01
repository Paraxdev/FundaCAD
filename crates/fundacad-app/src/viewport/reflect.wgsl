// reflect.rs: one ray a pixel marched over the occlusion prepass, what it meets read from the still frame history.
// `march` and `lobe` mirror reflect.rs's CPU twins, keep them alike. hdr.wgsl is appended.

struct Reflect {
  view_proj: mat4x4<f32>,
  prev_view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  axis: vec4<f32>,
  params: vec4<f32>,
  rough: vec4<f32>,
  march: vec4<f32>,
}

@group(0) @binding(0) var<uniform> r: Reflect;
@group(0) @binding(1) var pos_map: texture_2d<f32>;
@group(0) @binding(2) var normal_map: texture_2d<f32>;
@group(0) @binding(3) var history: texture_2d<f32>;

const PI: f32 = 3.14159265;
// Past every scene, within a half float.
const FAR: f32 = 6e4;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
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

fn ray_depth(p: vec3<f32>) -> f32 {
  if (r.eye.w > 0.5) {
    return dot(r.eye.xyz - p, r.axis.xyz);
  }
  return length(p - r.eye.xyz);
}

fn clip_px(c: vec4<f32>) -> vec2<f32> {
  return (c.xy / c.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * vec2<f32>(textureDimensions(pos_map));
}

fn edge_fade(uv: vec2<f32>) -> f32 {
  let e = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
  return smoothstep(0.0, r.march.z, e);
}

// A GGX distributed half vector for `xi`, the direction it reflects the eye into, zero below the surface.
fn lobe(n: vec3<f32>, v: vec3<f32>, rough: f32, xi: vec2<f32>) -> vec3<f32> {
  let a = rough * rough;
  let cos_t = sqrt(max((1.0 - xi.x) / (1.0 + (a * a - 1.0) * xi.x), 0.0));
  let sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
  let phi = 2.0 * PI * xi.y;
  let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
  let t = normalize(cross(up, n));
  let b = cross(n, t);
  let h = t * (sin_t * cos(phi)) + b * (sin_t * sin(phi)) + n * cos_t;
  let l = h * (2.0 * dot(v, h)) - v;
  return select(vec3<f32>(0.0), l, dot(l, n) > 0.0);
}

struct Ray {
  s0: vec2<f32>,
  d: vec2<f32>,
  iw0: f32,
  iw1: f32,
  q0: vec3<f32>,
  q1: vec3<f32>,
}

fn point_at(ray: Ray, t: f32) -> vec3<f32> {
  return (ray.q0 + (ray.q1 - ray.q0) * t) / (ray.iw0 + (ray.iw1 - ray.iw0) * t);
}

fn depth_at(ray: Ray, t: f32) -> f32 {
  return ray_depth(point_at(ray, t));
}

fn dist_at(ray: Ray, t: f32) -> f32 {
  return min(length(point_at(ray, t) - ray.q0 / ray.iw0), FAR);
}

// The pixel a ray met and how far to trust it, 0 on a miss. Up to `clear` mm the ray was seen to meet nothing, and
// from `blocked` on, when above 0, something whose light the frame does not show is in its way.
struct Met {
  px: vec2<f32>,
  trust: f32,
  clear: f32,
  blocked: f32,
}

// Thin CAD walls fade out: a ray meeting a surface seen from the eye but facing away from the ray would have met the
// wall's hidden back. So does one that only passes behind a rim, as in a slot, and never comes near the surface it is
// seen behind.
fn march(p: vec3<f32>, n: vec3<f32>, dir: vec3<f32>, jitter: f32) -> Met {
  let size = vec2<f32>(textureDimensions(pos_map));
  let thick = r.march.w;
  let p0 = p + n * thick * 0.1;
  var len = r.axis.w;
  let c0 = r.view_proj * vec4<f32>(p0, 1.0);
  var c1 = r.view_proj * vec4<f32>(p0 + dir * len, 1.0);
  let near = c0.w * 0.01;
  if (r.eye.w < 0.5 && c1.w < near) {
    len = len * (c0.w - near) / (c0.w - c1.w);
    c1 = r.view_proj * vec4<f32>(p0 + dir * len, 1.0);
  }
  let s0 = clip_px(c0);
  let d = clip_px(c1) - s0;
  var t_end = 1.0;
  if (d.x > 0.0) {
    t_end = min(t_end, (size.x - s0.x) / d.x);
  } else if (d.x < 0.0) {
    t_end = min(t_end, -s0.x / d.x);
  }
  if (d.y > 0.0) {
    t_end = min(t_end, (size.y - s0.y) / d.y);
  } else if (d.y < 0.0) {
    t_end = min(t_end, -s0.y / d.y);
  }
  t_end = clamp(t_end, 0.0, 1.0);
  let span = length(d);
  if (span * t_end < 1.0) {
    return Met(vec2<f32>(0.0), 0.0, 0.0, 0.0);
  }
  let ray = Ray(s0, d, 1.0 / c0.w, 1.0 / c1.w, p0 / c0.w, (p0 + dir * len) / c1.w);
  let steps = u32(r.march.x);
  var prev = 0.0;
  var prev_depth = depth_at(ray, 0.0);
  var hit = -1.0;
  var clear = -1.0;
  for (var i = 0u; i < steps; i++) {
    let t = max(t_end * (f32(i) + 1.0 - jitter) / f32(steps), 1.0 / span);
    let depth = depth_at(ray, t);
    let s = at(s0 + d * t);
    var diff = -1.0;
    if (s.w > 0.5) {
      diff = depth - ray_depth(s.xyz);
    }
    if (diff > 0.0 && diff < thick + abs(depth - prev_depth)) {
      hit = t;
      break;
    }
    if (diff <= 0.0) {
      prev = t;
    } else if (clear < 0.0) {
      clear = dist_at(ray, prev);
    }
    prev_depth = depth;
  }
  if (hit < 0.0) {
    if (clear < 0.0) {
      clear = select(dist_at(ray, t_end), FAR, t_end >= 1.0 && len >= r.axis.w);
    }
    return Met(vec2<f32>(0.0), 0.0, clear, 0.0);
  }
  var lo = prev;
  var hi = hit;
  for (var k = 0u; k < u32(r.march.y); k++) {
    let m = (lo + hi) * 0.5;
    let s = at(s0 + d * m);
    if (s.w > 0.5 && depth_at(ray, m) > ray_depth(s.xyz)) {
      hi = m;
    } else {
      lo = m;
    }
  }
  let px = s0 + d * hi;
  let met = dist_at(ray, hi);
  clear = select(clear, met, clear < 0.0);
  if (at(px).w < 0.5) {
    return Met(px, 0.0, clear, 0.0);
  }
  let nh = textureLoad(normal_map, vec2<i32>(floor(px)), 0).xyz;
  let on = point_at(ray, hi);
  // The buffers hold one point a pixel, so a hit is no surer than half a pixel of the way there.
  let slack = max(length(on - point_at(ray, lo)), 0.5 * met / max(span * hi, 1.0));
  let off = abs(dot(at(px).xyz - on, nh)) - slack;
  let conf = edge_fade(px / size) * (1.0 - smoothstep(0.75, 1.0, hi)) * smoothstep(0.0, 0.25, dot(nh, -dir))
    * (1.0 - smoothstep(thick * r.params.y, thick * r.params.y * 2.0, off));
  return Met(px, conf, clear, met);
}

// The light the ray met and its weight, or with weight 0 `Met`'s clear and blocked for area_lights.wgsl.
@fragment
fn fs_reflect(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let px = floor(frag.xy);
  let here = textureLoad(pos_map, vec2<i32>(px), 0);
  if (here.w < 0.5) {
    return vec4<f32>(0.0);
  }
  let nr = textureLoad(normal_map, vec2<i32>(px), 0);
  let rough = nr.w;
  let frame = r.params.x;
  let still = frame > 0.5;
  var weight = 1.0 - smoothstep(r.rough.x, r.rough.y, rough);
  if (!still) {
    weight *= 1.0 - smoothstep(r.rough.z * 0.5, r.rough.z, rough);
  }
  if (weight <= 0.0) {
    return vec4<f32>(0.0);
  }
  let p = here.xyz;
  let n = normalize(nr.xyz);
  let v = select(normalize(r.eye.xyz - p), r.axis.xyz, r.eye.w > 0.5);
  var dir = reflect(-v, n);
  if (still) {
    let xi = vec2<f32>(fract(noise(px) + frame * 0.618034), fract(noise(px.yx + vec2<f32>(17.0)) + frame * 0.7548777));
    dir = lobe(n, v, rough, xi);
  }
  if (dot(dir, n) <= 0.0) {
    return vec4<f32>(0.0);
  }
  let hit = march(p, n, normalize(dir), fract(noise(px + vec2<f32>(5.0, 11.0)) + frame * 0.381966));
  let missed = vec4<f32>(hit.clear, hit.blocked, 0.0, 0.0);
  if (hit.trust <= 0.0) {
    return missed;
  }
  let world = textureLoad(pos_map, vec2<i32>(floor(hit.px)), 0).xyz;
  let c = r.prev_view_proj * vec4<f32>(world, 1.0);
  if (c.w <= 1e-6) {
    return missed;
  }
  let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
    return missed;
  }
  let hs = vec2<i32>(textureDimensions(history));
  var col = textureLoad(history, clamp(vec2<i32>(uv * vec2<f32>(hs)), vec2<i32>(0), hs - 1), 0).rgb;
  if (r.params.w > 0.5) {
    col = from_srgb(col);
  }
  col = unneutral(col) / max(r.params.z, 1e-3);
  return vec4<f32>(col, hit.trust * weight * edge_fade(uv));
}
