// The material graph interpreter the viewport and the tracer share, so both draw the same patterns without a shader
// per material. The host defines graph_op(i), the i-th vec4 of the material's program as the app's
// shader_program.rs compiles it: a header whose x is the instruction count, then two vec4s per instruction, (op, dst,
// a, b) and its constants. Positions are in mm, a pattern's scale is its feature size.

const G_REGS: u32 = 12u;
const G_MAX: u32 = 23u;
const G_TAU: f32 = 6.283185307;

// Each sink's value and how much of it replaces the material's own: base colour, roughness, metallic, and the bump's
// height with its strength.
struct GraphOut { base: vec4f, rough: vec2f, metal: vec2f, height: vec2f }

fn g_pcg(v0: vec3u) -> vec3u {
  var v = v0 * 1664525u + 1013904223u;
  v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  v ^= v >> vec3u(16u);
  v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
  return v;
}
fn g_rand(c: vec3f) -> vec3f {
  return vec3f(g_pcg(bitcast<vec3u>(vec3i(c)))) * (1.0 / 4294967296.0);
}
fn g_grad(c: vec3f, f: vec3f) -> f32 {
  return dot(g_rand(c) * 2.0 - 1.0, f);
}
// Gradient noise, about -1 to 1.
fn g_noise(p: vec3f) -> f32 {
  let i = floor(p);
  let f = p - i;
  let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  let x00 = mix(g_grad(i, f), g_grad(i + vec3f(1.0, 0.0, 0.0), f - vec3f(1.0, 0.0, 0.0)), u.x);
  let x10 = mix(g_grad(i + vec3f(0.0, 1.0, 0.0), f - vec3f(0.0, 1.0, 0.0)), g_grad(i + vec3f(1.0, 1.0, 0.0), f - vec3f(1.0, 1.0, 0.0)), u.x);
  let x01 = mix(g_grad(i + vec3f(0.0, 0.0, 1.0), f - vec3f(0.0, 0.0, 1.0)), g_grad(i + vec3f(1.0, 0.0, 1.0), f - vec3f(1.0, 0.0, 1.0)), u.x);
  let x11 = mix(g_grad(i + vec3f(0.0, 1.0, 1.0), f - vec3f(0.0, 1.0, 1.0)), g_grad(i + vec3f(1.0), f - vec3f(1.0)), u.x);
  return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z) * 1.6;
}
// Fractal noise from 0 to 1: `detail` octaves past the first, each `rough` as strong, warped by `distortion`.
fn g_fbm(p0: vec3f, detail: f32, rough: f32, distortion: f32) -> f32 {
  var p = p0;
  if (distortion > 0.0) {
    p += distortion * vec3f(g_noise(p0 + vec3f(17.3)), g_noise(p0 + vec3f(-41.7)), g_noise(p0 + vec3f(83.1)));
  }
  var a = 1.0;
  var s = 0.0;
  var w = 0.0;
  let n = u32(clamp(detail, 0.0, 15.0)) + 1u;
  for (var k = 0u; k < n; k++) {
    s += a * g_noise(p);
    w += a;
    a *= clamp(rough, 0.0, 1.0);
    p *= 2.0;
  }
  return clamp(0.5 + 0.5 * s / w, 0.0, 1.0);
}
// Distance to the nearest of one random point per cell.
fn g_voronoi(p: vec3f) -> f32 {
  let i = floor(p);
  var d = 8.0;
  for (var z = -1; z <= 1; z++) {
    for (var y = -1; y <= 1; y++) {
      for (var x = -1; x <= 1; x++) {
        let c = i + vec3f(f32(x), f32(y), f32(z));
        d = min(d, length(c + g_rand(c) - p));
      }
    }
  }
  return clamp(d, 0.0, 1.0);
}
fn g_dir(angle: f32) -> vec2f {
  return vec2f(cos(angle), sin(angle));
}
fn g_wave(p: vec3f, angle: f32) -> f32 {
  let d = g_dir(angle);
  return 0.5 + 0.5 * sin(G_TAU * (p.x * d.x + p.y * d.y));
}
// Sparse thin lines along `angle` in a plane, 1 on a scratch.
fn g_scratch2(uv: vec2f, angle: f32) -> f32 {
  let d = g_dir(angle);
  let s = dot(uv, d);
  let t = dot(uv, vec2f(-d.y, d.x)) * 4.0;
  let row = floor(t);
  let r = g_rand(vec3f(row, floor(s * 0.5), 7.0));
  let line = 1.0 - smoothstep(0.0, 0.04, abs(fract(t) - r.x));
  return line * step(0.6, r.y);
}
// Fine streaks along `angle` in a plane.
fn g_brushed2(uv: vec2f, angle: f32) -> f32 {
  let d = g_dir(angle);
  let s = dot(uv, d);
  let t = dot(uv, vec2f(-d.y, d.x));
  return clamp(0.5 + 0.5 * g_noise(vec3f(s * 0.08, t * 24.0, 3.0)), 0.0, 1.0);
}
// A flat pattern on the three axis planes, blended by how squarely the surface faces each.
fn g_triplanar(p: vec3f, n: vec3f, angle: f32, brushed: bool) -> f32 {
  var w = pow(abs(n), vec3f(4.0));
  w /= max(w.x + w.y + w.z, 1e-6);
  if (brushed) {
    return w.x * g_brushed2(p.yz, angle) + w.y * g_brushed2(p.xz, angle) + w.z * g_brushed2(p.xy, angle);
  }
  return w.x * g_scratch2(p.yz, angle) + w.y * g_scratch2(p.xz, angle) + w.z * g_scratch2(p.xy, angle);
}
fn g_math(op: u32, a: vec4f, b: vec4f) -> vec4f {
  switch op {
    case 1u: { return a - b; }
    case 2u: { return a * b; }
    case 3u: { return min(a, b); }
    case 4u: { return max(a, b); }
    case 5u: { return pow(max(a, vec4f(0.0)), b); }
    default: { return a + b; }
  }
}
fn g_reg(f: f32) -> u32 {
  return min(u32(max(f, 0.0)), G_REGS - 1u);
}

// The program at `p` on a surface facing `n`, seen from `v`.
fn graph_run(p: vec3f, n: vec3f, v: vec3f) -> GraphOut {
  var o: GraphOut;
  var r: array<vec4f, 12>;
  let count = min(u32(graph_op(0u).x), G_MAX);
  for (var i = 0u; i < count; i++) {
    let h = graph_op(1u + 2u * i);
    let k = graph_op(2u + 2u * i);
    let dst = g_reg(h.y);
    let a = r[g_reg(h.z)];
    let b = r[g_reg(h.w)];
    let q = p / max(k.x, 0.01);
    var x = a;
    switch u32(h.x) {
      case 1u: { x = k; }
      case 2u: { x = vec4f(g_fbm(q, k.y, k.z, k.w)); }
      case 3u: { x = vec4f(g_voronoi(q)); }
      case 4u: { x = vec4f(g_wave(q, k.y)); }
      case 5u: { x = vec4f(g_triplanar(q, n, k.y, false)); }
      case 6u: { x = vec4f(g_triplanar(q, n, k.y, true)); }
      case 7u: { x = vec4f(pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), max(k.x, 0.01))); }
      case 8u: { x = mix(a, b, clamp(r[g_reg(k.x)].x, 0.0, 1.0)); }
      // A colour ramp's segment: toward stop k.rgb at k.w from the one at h.w, held past either end.
      case 9u: { x = mix(r[dst], vec4f(k.rgb, 1.0), clamp((a.x - h.w) / max(k.w - h.w, 1e-5), 0.0, 1.0)); }
      case 10u: { x = g_math(u32(k.x), a, b); }
      // A colour linked into a value input reads as its luminance, the colour being linear.
      case 11u: { x = vec4f(dot(a.rgb, vec3f(0.2126, 0.7152, 0.0722))); }
      case 20u: { o.base = vec4f(clamp(a.rgb, vec3f(0.0), vec3f(1.0)), k.x); }
      case 21u: { o.rough = vec2f(clamp(a.x, 0.0, 1.0), k.x); }
      case 22u: { o.metal = vec2f(clamp(a.x, 0.0, 1.0), k.x); }
      case 23u: { o.height = vec2f(a.x * k.y, k.x); }
      default: {}
    }
    r[dst] = x;
  }
  return o;
}

// The normal `n` tilted by the program's bump, from its height a step to either side along the surface.
fn graph_normal(p: vec3f, n: vec3f, v: vec3f, at: GraphOut) -> vec3f {
  if (at.height.y <= 0.0) {
    return n;
  }
  let t1 = normalize(select(cross(n, vec3f(0.0, 0.0, 1.0)), cross(n, vec3f(0.0, 1.0, 0.0)), abs(n.z) > 0.9));
  let t2 = cross(n, t1);
  let e = 0.01;
  let h1 = graph_run(p + t1 * e, n, v).height.x;
  let h2 = graph_run(p + t2 * e, n, v).height.x;
  let g = (vec2f(h1, h2) - at.height.x) / e;
  return normalize(n - at.height.y * (g.x * t1 + g.y * t2));
}
