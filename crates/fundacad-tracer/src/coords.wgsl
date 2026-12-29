// Where a point lies in the body's box, to the camera and in its view, and the Projection node, in both renderers and
// the node previews.

// What the host's graph_camera() tells of the view, in the space the graph runs in: the eye, 1 in ortho for parallel
// rays, the unit axes, and half the view's size at a depth of 1 or, for parallel rays, in mm.
struct GCam { eye: vec3f, ortho: f32, right: vec3f, up: vec3f, fwd: vec3f, tan: vec2f }

// How far `p` lies to the right of the eye, above it and ahead of it.
fn g_ahead(cam: GCam, p: vec3f) -> vec3f {
  let d = p - cam.eye;
  return vec3f(dot(d, cam.right), dot(d, cam.up), dot(d, cam.fwd));
}
// The depth to divide by. Reflections show points behind the camera, which lie as far off as those ahead of it.
fn g_deep(cam: GCam, z: f32) -> f32 {
  return select(max(abs(z), 1e-3), 1.0, cam.ortho > 0.5);
}
// `k` is what to give: 0 the place in the body's box and 1 in the view, both from 0 to 1, 2 from the camera in mm,
// 3 the distance to it, 4 the depth, 5 the way it looks at the point.
fn g_from(p: vec3f, c: vec3f, half: vec3f, k: u32) -> vec4f {
  if (k == 0u) {
    return vec4f(select((p - c) / (2.0 * max(half, vec3f(1e-6))) + 0.5, vec3f(0.5), half < vec3f(1e-6)), 1.0);
  }
  let cam = graph_camera();
  let d = g_ahead(cam, p);
  switch k {
    case 1u: {
      return vec4f(0.5 + 0.5 * d.xy / (cam.tan * g_deep(cam, d.z)), 0.0, 1.0);
    }
    case 2u: { return vec4f(d, 1.0); }
    case 3u: { return vec4f(length(d)); }
    case 4u: { return vec4f(d.z); }
    default: { return vec4f(select(d / max(length(d), 1e-6), vec3f(0.0, 0.0, 1.0), cam.ortho > 0.5), 1.0); }
  }
}
// The Projection's face at `p`, laid out in mm. `k` is (way + 8 * axis, its middle from the body's): 0 from the side of
// the box the surface faces most, 1 flat, 2 a cylinder with its ends, 3 a sphere, 4 from the view.
fn g_project(p: vec3f, n: vec3f, c: vec3f, half: vec3f, k: vec4f) -> GFace {
  let code = u32(k.x);
  let way = code & 7u;
  var axis = min((code >> 3u) & 3u, 2u);
  let q = p - c - k.yzw;
  if (g_flat) {
    return GFace(vec3f(1.0, 0.0, 0.0), vec3f(0.0, G_SQUARE), vec2f(q.x, q.y / G_SQUARE.x));
  }
  if (way == 4u) {
    let cam = graph_camera();
    let d = g_ahead(cam, p);
    let m = g_ahead(cam, p - q);
    let scale = g_deep(cam, m.z) / g_deep(cam, d.z);
    return GFace(cam.right, cam.up, d.xy * scale - m.xy);
  }
  if (way == 0u) {
    let w = abs(n) * vec3f(1.0, 1.0002, 1.0004);
    axis = select(select(0u, 1u, w.y > w.x), 2u, w.z > max(w.x, w.y));
  }
  let facing = dot(n, g_unit(axis));
  if (way == 3u || (way == 2u && abs(facing) < 0.70710678)) {
    return g_round(q, axis, half, 1.0, 2u, way == 3u);
  }
  return g_side(q, axis, facing < 0.0);
}
// Note: FXC gives up with an internal error on a row's part picked by a number from the loop below.
fn g_near_part(row: u32, i: u32) -> f32 {
  let v = graph_op(row + (i >> 2u));
  let two = select(v.xy, v.zw, (i & 2u) != 0u);
  return select(two.x, two.y, (i & 1u) != 0u);
}
// The grid near.rs lays over the body, which stands behind the body's own row: the way the distance to the closest other
// body grows and the distance itself, `far` where none is near.
fn g_near_at(p: vec3f, far: f32) -> vec4f {
  let base = 2u + 2u * u32(graph_op(0u).x);
  let at = graph_op(base);
  let cells = vec3u(graph_op(base + 1u).xyz);
  if (cells.x == 0u) { return vec4f(0.0, 0.0, 0.0, far); }
  let q = clamp((p - at.xyz) / at.w, vec3f(0.0), 4.0 * vec3f(cells) - 1e-3);
  let c = min(vec3u(q * 0.25), cells - 1u);
  let i = c.x + cells.x * (c.y + cells.y * c.z);
  let held = g_near_part(base + 2u, i);
  if (held < 0.0) { return vec4f(0.0, 0.0, 0.0, far); }
  let f = q - 4.0 * vec3f(c);
  let o = min(vec3u(f), vec3u(3u));
  let t = f - vec3f(o);
  var sum = vec4f(0.0);
  for (var k = 0u; k < 8u; k++) {
    let by = vec3u(k & 1u, (k >> 1u) & 1u, k >> 2u);
    let e = o + by;
    let j = e.x + 5u * (e.y + 5u * e.z);
    let d = g_near_part(base + u32(held), j);
    let w = select(1.0 - t, t, by == vec3u(1u));
    let s = select(vec3f(-1.0), vec3f(1.0), by == vec3u(1u));
    sum += d * vec4f(s * vec3f(w.y * w.z, w.x * w.z, w.x * w.y), w.x * w.y * w.z);
  }
  return sum;
}
// The Near node. `k` is (how far it looks in mm, what to give): 0 for 1 where the bodies touch down to 0 that far off,
// 1 the distance and 2 the way to the closest one. A preview shows a round body in the middle.
fn g_close(p: vec3f, c: vec3f, k: vec4f) -> vec4f {
  let far = max(k.x, 1e-3);
  var d = vec4f(0.0, 0.0, 0.0, far);
  if (g_flat) {
    d = vec4f(p - c, max(length(p - c) - 0.25 * far, 0.0));
  } else {
    d = g_near_at(p, far);
  }
  if (k.y > 1.5) {
    let long = length(d.xyz);
    return vec4f(select(vec3f(0.0), -d.xyz / max(long, 1e-9), long > 1e-6 && d.w < far), 1.0);
  }
  return vec4f(select(1.0 - clamp(d.w / far, 0.0, 1.0), min(d.w, far), k.y > 0.5));
}
// A direction square to the unit vector `u`, the same one whenever asked.
fn g_beside(u: vec3f) -> vec3f {
  return normalize(cross(u, select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), abs(u.z) > 0.9)));
}
// The Projection node's place on its face, or with 32 added to k.x how that face lies: the way x runs and the turn from
// g_beside of it to the way y runs, for op 30 to hold.
fn g_projected(p: vec3f, n: vec3f, c: vec3f, half: vec3f, k: vec4f) -> vec4f {
  let f = g_project(p, n, c, half, k);
  if (k.x < 32.0) {
    return vec4f(f.at, 0.0, 1.0);
  }
  let a = g_beside(f.u);
  return vec4f(f.u, atan2(dot(f.v, cross(f.u, a)), dot(f.v, a)));
}
