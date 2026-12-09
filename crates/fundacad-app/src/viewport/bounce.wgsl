// bounce.rs: ao.wgsl's horizon search, each surface that raises a horizon lighting the pixel by the share of the
// cosine weighted hemisphere it newly hides, its light read from the still frame history.
// `gather` mirrors bounce.rs's CPU twin and `unneutral` reflect.wgsl's, keep them alike.

struct Bounce {
  view_proj: mat4x4<f32>,
  prev_view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  axis: vec4<f32>,
  right: vec4<f32>,
  up: vec4<f32>,
  frame: vec4<f32>,
  params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> b: Bounce;
@group(0) @binding(1) var pos_map: texture_2d<f32>;
@group(0) @binding(2) var normal_map: texture_2d<f32>;
@group(0) @binding(3) var history: texture_2d<f32>;

const PI: f32 = 3.14159265;
const TOP: f32 = 0.98;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn to_px(p: vec3<f32>) -> vec2<f32> {
  let c = b.view_proj * vec4<f32>(p, 1.0);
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

fn unneutral(o: vec3<f32>) -> vec3<f32> {
  let start = 0.76;
  let d = 0.24;
  var c = o;
  let peak = max(c.r, max(c.g, c.b));
  if (peak >= start) {
    let np = min(peak, TOP);
    c = c * ((d * d / (1.0 - np) - d + start) / peak);
  }
  let x = min(c.r, min(c.g, c.b));
  var offset = 0.04;
  if (x < 0.04) {
    let m = max(x, 0.0);
    offset = sqrt(m / 6.25) - m;
  }
  return c + vec3<f32>(offset);
}

// What the history holds for world point `q` before the gain, zero off its screen.
fn light(q: vec3<f32>) -> vec3<f32> {
  let c = b.prev_view_proj * vec4<f32>(q, 1.0);
  if (c.w <= 1e-6) {
    return vec3<f32>(0.0);
  }
  let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
    return vec3<f32>(0.0);
  }
  let hs = vec2<i32>(textureDimensions(history));
  var col = textureLoad(history, clamp(vec2<i32>(uv * vec2<f32>(hs)), vec2<i32>(0), hs - 1), 0).rgb;
  if (b.params.x > 0.5) {
    col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(2.2));
  }
  return unneutral(col) / max(b.up.w, 1e-3);
}

fn arc(h: f32, cos_n: f32, ang_n: f32) -> f32 {
  return (cos_n + 2.0 * h * sin(ang_n) - cos(2.0 * h - ang_n)) / 4.0;
}

fn angle(c: f32, sign: f32, ang_n: f32) -> f32 {
  return ang_n + clamp(sign * acos(clamp(c, -1.0, 1.0)) - ang_n, -PI * 0.5, PI * 0.5);
}

struct Slice {
  p: vec3<f32>,
  axis: vec3<f32>,
  v: vec3<f32>,
  cos_n: f32,
  ang_n: f32,
  pl: f32,
}

// One side's sample at `q`: the light it adds in rgb and the side's horizon cosine after it in w. A helper per side
// for the reason ao.wgsl's `horizon` is one.
fn side(q: vec2<f32>, s: Slice, low: f32, best: f32, sign: f32) -> vec4<f32> {
  let o = at(q);
  if (o.w < 0.5) {
    return vec4<f32>(0.0, 0.0, 0.0, best);
  }
  var d = o.xyz - s.p;
  d = d - s.axis * dot(d, s.axis);
  let dist = length(d);
  if (dist < 1e-6) {
    return vec4<f32>(0.0, 0.0, 0.0, best);
  }
  let radius = b.right.w;
  let fall = clamp(1.0 - dist * dist / (radius * radius), 0.0, 1.0);
  let c = low + (dot(d, s.v) / dist - low) * fall;
  if (c <= best) {
    return vec4<f32>(0.0, 0.0, 0.0, best);
  }
  let w = s.pl * (arc(angle(best, sign, s.ang_n), s.cos_n, s.ang_n) - arc(angle(c, sign, s.ang_n), s.cos_n, s.ang_n));
  return vec4<f32>(light(o.xyz) * max(w, 0.0), c);
}

fn gather(px: vec2<f32>) -> vec3<f32> {
  let here = at(px);
  if (here.w < 0.5) {
    return vec3<f32>(0.0);
  }
  let p = here.xyz;
  let n = normalize(textureLoad(normal_map, vec2<i32>(floor(px)), 0).xyz);
  let v = select(normalize(b.eye.xyz - p), b.axis.xyz, b.axis.w > 0.5);
  let radius = b.right.w;
  let r_px = min(length(to_px(p + b.right.xyz * radius) - to_px(p)), b.frame.w);
  if (r_px < 1.0) {
    return vec3<f32>(0.0);
  }
  let frame = b.frame.x;
  let slices = u32(b.frame.y);
  let steps = u32(b.frame.z);
  let turn = fract(noise(px) + frame * 0.618034);
  let jitter = fract(noise(px.yx + vec2<f32>(17.0)) + frame * 0.7548777);
  var sum = vec3<f32>(0.0);
  var open = 0.0;
  for (var s = 0u; s < slices; s++) {
    let phi = (f32(s) + turn) * PI / f32(slices);
    let omega = vec2<f32>(cos(phi), -sin(phi));
    let dir = b.right.xyz * cos(phi) + b.up.xyz * sin(phi);
    let axis = normalize(cross(dir, v));
    let ortho = cross(v, axis);
    let pn = n - axis * dot(n, axis);
    let pl = length(pn);
    if (pl < 1e-4) {
      continue;
    }
    let cos_n = clamp(dot(pn, v) / pl, -1.0, 1.0);
    let ang_n = sign(dot(ortho, pn)) * acos(cos_n);
    let sl = Slice(p, axis, v, cos_n, ang_n, pl);
    let low = vec2<f32>(cos(ang_n + PI * 0.5), cos(ang_n - PI * 0.5));
    var hc = low;
    for (var k = 0u; k < steps; k++) {
      let t = (f32(k) + jitter) / f32(steps);
      let off = omega * max(t * t * r_px, f32(k) + 1.0);
      let a = side(px + off, sl, low.x, hc.x, 1.0);
      let c = side(px - off, sl, low.y, hc.y, -1.0);
      sum += a.rgb + c.rgb;
      hc = vec2<f32>(a.w, c.w);
    }
    open += pl * (arc(ang_n - PI * 0.5, cos_n, ang_n) + arc(ang_n + PI * 0.5, cos_n, ang_n));
  }
  if (open <= 0.0) {
    return vec3<f32>(0.0);
  }
  return sum / open;
}

@fragment
fn fs_gather(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  return vec4<f32>(gather(floor(frag.xy)), 1.0);
}
