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
      let deep = select(max(d.z, 1e-4), 1.0, cam.ortho > 0.5);
      return vec4f(0.5 + 0.5 * d.xy / (cam.tan * deep), 0.0, 1.0);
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
    let scale = select(m.z / max(d.z, 1e-4), 1.0, cam.ortho > 0.5);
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
