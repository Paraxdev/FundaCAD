// The material graph's vector nodes and Switch, in both renderers and the node previews.

// Where the patterns are drawn, moved by op 30, the turn a mapping gave them as a quaternion, and whether it is set.
var<private> g_at: vec3f = vec3f(0.0);
var<private> g_spin: vec4f = vec4f(0.0, 0.0, 0.0, 1.0);
var<private> g_moved: bool = false;
// How a projection's face lies where the patterns are drawn on one: the way its x and its y run and the surface's own.
var<private> g_on_face: bool = false;
var<private> g_face: mat3x3f = mat3x3f(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);

fn g_begin(p: vec3f) {
  g_at = p;
  g_spin = vec4f(0.0, 0.0, 0.0, 1.0);
  g_moved = false;
  g_on_face = false;
}
fn g_spun(q: vec4f, a: vec3f) -> vec3f {
  return a + 2.0 * cross(q.xyz, cross(q.xyz, a) + q.w * a);
}
// The way the surface faces as the turned pattern sees it, and a direction of the pattern's back on the surface.
fn g_turned(a: vec3f) -> vec3f {
  return g_spun(g_spin, select(a, vec3f(0.0, 0.0, 1.0), g_on_face));
}
fn g_unturned(a: vec3f) -> vec3f {
  let b = g_spun(vec4f(-g_spin.xyz, g_spin.w), a);
  return select(b, g_face * b, g_on_face);
}
// How much shorter than its own y the preview's square shows a pattern's.
fn g_tilt() -> f32 {
  return select(G_SQUARE.x, 1.0, g_on_face);
}
// The body's center where a pattern is drawn from it. A wired place counts from the center already.
fn g_middle(c: vec3f) -> vec3f {
  return select(c, vec3f(0.0), g_moved);
}
fn g_place(p: vec3f) -> vec3f {
  return g_at;
}
// Vectors by `op`, the turn by `t` around `b`. A direction of no length counts as z.
fn g_vector(op: u32, a: vec3f, b: vec3f, t: f32) -> vec4f {
  let l = length(b);
  let u = select(b / max(l, 1e-6), vec3f(0.0, 0.0, 1.0), l < 1e-6);
  switch op {
    case 1u: { return vec4f(cross(a, b), 1.0); }
    case 2u: { return vec4f(length(a)); }
    case 3u: { return vec4f(a / max(length(a), 1e-9), 1.0); }
    case 4u: { return vec4f(a - 2.0 * dot(a, u) * u, 1.0); }
    case 5u: { return vec4f(a * cos(t) + cross(u, a) * sin(t) + u * dot(u, a) * (1.0 - cos(t)), 1.0); }
    default: { return vec4f(dot(a, b)); }
  }
}
// The direction `a` as a normal to shade `n` with, kept on the side the surface faces.
fn g_normal(a: vec3f, n: vec3f) -> vec3f {
  let x = a / max(length(a), 1e-9);
  let up = dot(x, n);
  return select(x, normalize(x + n * (0.02 - up)), up < 0.02);
}
// `c` is the middle of the body's box and `t` the value in the register k.x names.
fn g_vectors(op: u32, p: vec3f, n: vec3f, v: vec3f, c: vec3f, k: vec4f, a: vec4f, b: vec4f, t: f32) -> vec4f {
  switch op {
    case 30u: {
      g_at = select(p, clamp(a.xyz, vec3f(-1e7), vec3f(1e7)), k.x > 0.5);
      g_moved = k.x > 0.5;
      g_spin = vec4f(k.yzw, sqrt(max(1.0 - dot(k.yzw, k.yzw), 0.0)));
      g_on_face = k.x > 1.5;
      if (g_on_face) {
        let e = g_beside(b.xyz);
        let y = e * cos(b.w) + cross(b.xyz, e) * sin(b.w);
        g_face = mat3x3f(b.xyz - n * dot(b.xyz, n), y - n * dot(y, n), n);
      }
      return a;
    }
    case 31u: { return vec4f(p - c * k.x, 1.0); }
    case 32u: { return vec4f(v, 1.0); }
    case 33u: { return g_vector(u32(k.y), a.xyz, b.xyz, t); }
    case 34u: { return vec4f(a.xyz + 2.0 * cross(k.xyz, cross(k.xyz, a.xyz) + k.w * a.xyz), 1.0); }
    // The Switch: b from the whole number k.y on, else a.
    case 35u: { return select(a, b, floor(t + 0.5) >= k.y); }
    case 36u: { return vec4f(a.x, b.x, t, 1.0); }
    case 37u: { return vec4f(g_normal(a.xyz, n), 1.0); }
    // The built patterns, in patterns.wgsl, and the places of coords.wgsl.
    case 60u, 61u, 62u, 63u, 64u, 65u, 66u, 67u, 68u, 69u: { return g_pattern(op, p, n, c, k, a); }
    case 80u, 81u, 82u, 83u: { return g_grain(op, p, n, c, k, a, b); }
    default: { return g_tools(op, a, b, k, t); }
  }
}
