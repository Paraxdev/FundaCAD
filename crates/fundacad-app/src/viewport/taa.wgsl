// taa.rs: the moving frame resolve, the history reprojected through the last view, clipped to this frame's
// neighbourhood in YCoCg and blended in. The helpers mirror taa.rs's CPU twins, keep the two alike. hdr.wgsl is
// appended for `finite`.

struct Taa {
  view_proj: mat4x4<f32>,
  prev: mat4x4<f32>,
  inv: mat4x4<f32>,
  // z, centre x and y, half its side, half 0 for no floor.
  floor: vec4<f32>,
  // The frame's size and the prepass's.
  size: vec4<f32>,
  // The blend, the clip's sigma, and a pixel's world size per unit of clip w now and in the last view.
  params: vec4<f32>,
  eye: vec4<f32>,
  // Toward the eye, w 1 for an orthographic view.
  axis: vec4<f32>,
}

@group(0) @binding(0) var<uniform> t: Taa;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var history: texture_2d<f32>;
@group(0) @binding(3) var pos_map: texture_2d<f32>;
@group(0) @binding(4) var normal_map: texture_2d<f32>;
@group(0) @binding(5) var prev_pos: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn ycocg(c: vec3<f32>) -> vec3<f32> {
  return vec3<f32>(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}

fn rgb(c: vec3<f32>) -> vec3<f32> {
  return vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Toward the box's centre until it is inside, which keeps the history's hue where a per channel clamp would not.
fn clip_box(h: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec3<f32> {
  let c = 0.5 * (lo + hi);
  let e = 0.5 * (hi - lo) + vec3<f32>(1e-5);
  let v = h - c;
  let a = abs(v / e);
  let m = max(a.x, max(a.y, a.z));
  if (m > 1.0) {
    return c + v / m;
  }
  return h;
}

fn catmull_rom(x: f32) -> f32 {
  let a = abs(x);
  if (a <= 1.0) {
    return (1.5 * a - 2.5) * a * a + 1.0;
  }
  if (a < 2.0) {
    return ((-0.5 * a + 2.5) * a - 4.0) * a + 2.0;
  }
  return 0.0;
}

fn load_clamped(tex: texture_2d<f32>, p: vec2<i32>) -> vec4<f32> {
  let size = vec2<i32>(textureDimensions(tex));
  return textureLoad(tex, clamp(p, vec2<i32>(0), size - 1), 0);
}

// The history at `at` pixels through a 4x4 Catmull-Rom, which keeps edges sharp where a bilinear fetch blurs them
// a little more every frame.
fn history_at(at: vec2<f32>) -> vec3<f32> {
  let q = at - vec2<f32>(0.5);
  let base = floor(q);
  let f = q - base;
  var sum = vec3<f32>(0.0);
  for (var j = 0; j < 4; j++) {
    let wy = catmull_rom(f.y - f32(j - 1));
    for (var i = 0; i < 4; i++) {
      let w = catmull_rom(f.x - f32(i - 1)) * wy;
      sum += w * load_clamped(history, vec2<i32>(base) + vec2<i32>(i - 1, j - 1)).rgb;
    }
  }
  return max(sum, vec3<f32>(0.0));
}

fn unproject(ndc: vec3<f32>) -> vec3<f32> {
  let p = t.inv * vec4<f32>(ndc, 1.0);
  return p.xyz / p.w;
}

// Where a pixel the prepass has no body in shows: the catcher floor, else the far plane.
fn backdrop(uv: vec2<f32>) -> vec3<f32> {
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let near = unproject(vec3<f32>(ndc, 0.0));
  let far = unproject(vec3<f32>(ndc, 1.0));
  let d = far - near;
  if (t.floor.w > 0.0 && abs(d.z) > 1e-12) {
    let s = (t.floor.x - near.z) / d.z;
    let p = near + d * s;
    if (s > 0.0 && s < 1.0 && all(abs(p.xy - t.floor.yz) <= vec2<f32>(t.floor.w))) {
      return p;
    }
  }
  return far;
}

// Whether the point the last view saw at the reprojected pixel is this one, within the larger of the two views'
// pixel sizes: off its plane means something else was there, along it allows the pixel's own spread.
fn same_surface(here: vec3<f32>, n: vec3<f32>, v: vec3<f32>, before: vec3<f32>, pixel: f32) -> bool {
  let d = before - here;
  return abs(dot(d, n)) <= 2.0 * pixel && length(d) <= 3.0 * pixel / max(abs(dot(n, v)), 0.2);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let px = vec2<i32>(floor(frag.xy));
  let raw = textureLoad(scene, px, 0);
  let now = vec4<f32>(finite(raw.rgb), raw.a);
  var m1 = vec3<f32>(0.0);
  var m2 = vec3<f32>(0.0);
  var lo = vec3<f32>(1e9);
  var hi = vec3<f32>(-1e9);
  for (var dy = -1; dy <= 1; dy++) {
    for (var dx = -1; dx <= 1; dx++) {
      let c = ycocg(finite(load_clamped(scene, px + vec2<i32>(dx, dy)).rgb));
      m1 += c;
      m2 += c * c;
      lo = min(lo, c);
      hi = max(hi, c);
    }
  }
  let mean = m1 / 9.0;
  let sigma = sqrt(max(m2 / 9.0 - mean * mean, vec3<f32>(0.0)));
  let box_lo = max(lo, mean - t.params.y * sigma);
  let box_hi = min(hi, mean + t.params.y * sigma);

  let uv_now = frag.xy / t.size.xy;
  let pp = clamp(vec2<i32>(uv_now * t.size.zw), vec2<i32>(0), vec2<i32>(t.size.zw) - 1);
  let here = textureLoad(pos_map, pp, 0);
  let surface = here.w > 0.5;
  var world = here.xyz;
  if (!surface) {
    world = backdrop(uv_now);
  }
  let c = t.prev * vec4<f32>(world, 1.0);
  if (c.w <= 1e-6) {
    return now;
  }
  let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
    return now;
  }
  let pq = clamp(vec2<i32>(uv * t.size.zw), vec2<i32>(0), vec2<i32>(t.size.zw) - 1);
  let before = textureLoad(prev_pos, pq, 0);
  if (surface != (before.w > 0.5)) {
    return now;
  }
  if (surface) {
    let n = normalize(textureLoad(normal_map, pp, 0).xyz);
    let v = select(normalize(t.eye.xyz - world), t.axis.xyz, t.axis.w > 0.5);
    let w_now = (t.view_proj * vec4<f32>(world, 1.0)).w;
    let pixel = max(t.params.z * abs(w_now), t.params.w * abs(c.w));
    if (!same_surface(world, n, v, before.xyz, pixel)) {
      return now;
    }
  }
  let h = clip_box(ycocg(finite(history_at(uv * t.size.xy))), box_lo, box_hi);
  return vec4<f32>(mix(rgb(h), now.rgb, t.params.x), now.a);
}
