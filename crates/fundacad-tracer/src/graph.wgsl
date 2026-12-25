// The material graph interpreter the viewport and the tracer share, so both draw the same patterns without a shader
// per material. The host defines graph_op(i), the i-th vec4 of the material's program as the app's
// shader_program.rs compiles it: a header, the instruction count and the body's box centre, then two vec4s per
// instruction, (op, dst, a, b) and its constants, then half the box's size. Positions are in mm, a pattern's scale is its feature size.

const G_MAX: u32 = 128u;
const G_TAU: f32 = 6.283185307;

// Each sink's value and how much of it replaces the material's own: base colour, roughness, metallic, and the bump's
// height with its strength; and a normal map's normal with 1 in w.
struct GraphOut { base: vec4f, rough: vec2f, metal: vec2f, height: vec2f, normal: vec4f }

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
// Gradient noise in `dims` dimensions: 2 reads the xy plane, 4 adds `w` as two 3D slices a unit of `w` apart,
// blended smoothly, so a moving `w` animates it.
// Note: every call site is inlined into each graph_run the kernels hold, so these keep to one or two noise calls.
fn g_noise_d(p: vec3f, w: f32, dims: u32) -> f32 {
  let q = select(p, vec3f(p.xy, 0.0), dims == 2u);
  if (dims != 4u) {
    return g_noise(q);
  }
  let i = floor(w);
  let f = w - i;
  let o0 = (g_rand(vec3f(i, 91.0, 37.0)) - 0.5) * 128.0;
  let o1 = (g_rand(vec3f(i + 1.0, 91.0, 37.0)) - 0.5) * 128.0;
  return mix(g_noise(q + o0), g_noise(q + o1), f * f * f * (f * (f * 6.0 - 15.0) + 10.0));
}
// The noise kinds from 0 to 1. `x` is (lacunarity, offset, gain, kind + 8 * dims code), the dims code 0 for 3D,
// 1 for 2D and 2 for 4D; `w` is the fourth coordinate. Kind 0 is the fractal noise g_fbm draws, 1 multiplies the
// octaves, 2 is ridged, 3 hybrid and 4 terrain whose octaves grow with the height below them. One loop serves
// every kind, so the noise is inlined once.
fn g_noise_kind(p0: vec3f, w: f32, detail: f32, rough: f32, distortion: f32, x: vec4f) -> f32 {
  let code = u32(max(x.w, 0.0));
  let kind = code % 8u;
  let dims = select(select(3u, 2u, code / 8u == 1u), 4u, code / 8u == 2u);
  let lac = max(x.x, 1.0);
  let offset = x.y;
  let gain = x.z;
  let g = clamp(rough, 0.0, 1.0);
  var p = p0;
  if (distortion > 0.0) {
    var shift = vec3f(0.0);
    for (var j = 0u; j < 3u; j++) {
      let axis = vec3f(f32(j == 0u), f32(j == 1u), f32(j == 2u));
      shift += axis * g_noise_d(p0 + vec3f(dot(axis, vec3f(17.3, -41.7, 83.1))), w, dims);
    }
    p += distortion * shift;
  }
  let n = u32(clamp(detail, 0.0, 15.0)) + 1u;
  var a = 1.0;
  var s = select(0.0, 1.0, kind == 1u);
  var t = 0.0;
  var weight = 1.0;
  for (var k = 0u; k < n; k++) {
    let v = g_noise_d(p, w, dims);
    switch kind {
      case 1u: {
        s *= a * v + 1.0;
      }
      case 2u: {
        let r = offset - abs(v);
        let rw = r * r * weight;
        weight = clamp(rw * gain, 0.0, 1.0);
        s += rw * a;
        t += a * max(offset * offset, 1e-3);
      }
      case 3u: {
        let h = (v + offset) * a;
        s += min(weight, 1.0) * h;
        t += a * (1.0 + offset);
        weight *= gain * h;
      }
      case 4u: {
        if (k == 0u) {
          s = offset + v;
          t = offset + 1.0;
        } else {
          s += (v + offset) * a * max(s, 0.0) / max(t, 1e-3);
          t += a * (offset + 1.0);
        }
      }
      default: {
        s += a * v;
        t += a;
      }
    }
    a *= g;
    p *= lac;
  }
  switch kind {
    case 1u: { return clamp(0.5 * s, 0.0, 1.0); }
    case 2u, 3u: { return clamp(s / t, 0.0, 1.0); }
    case 4u: { return clamp(s / max(t, 1e-3), 0.0, 1.0); }
    default: { return clamp(0.5 + 0.5 * s / t, 0.0, 1.0); }
  }
}
// The cell pattern by `metric` (0 straight, 1 block, 2 largest axis) and `feature` (0 nearest, 1 second nearest,
// 2 distance to the edge between cells, 3 a nearest distance rounded where cells meet).
fn g_cells(p: vec3f, metric: u32, feature: u32) -> f32 {
  let i = floor(p);
  var d1 = 8.0;
  var d2 = 8.0;
  var soft = 0.0;
  for (var z = -1; z <= 1; z++) {
    for (var y = -1; y <= 1; y++) {
      for (var x = -1; x <= 1; x++) {
        let c = i + vec3f(f32(x), f32(y), f32(z));
        let e = abs(c + g_rand(c) - p);
        var d = length(e);
        if (metric == 1u) {
          d = e.x + e.y + e.z;
        } else if (metric == 2u) {
          d = max(e.x, max(e.y, e.z));
        }
        soft += exp(-8.0 * d);
        if (d < d1) {
          d2 = d1;
          d1 = d;
        } else if (d < d2) {
          d2 = d;
        }
      }
    }
  }
  switch feature {
    case 1u: { return clamp(d2, 0.0, 1.0); }
    case 2u: { return clamp(d2 - d1, 0.0, 1.0); }
    case 3u: { return clamp(-log(max(soft, 1e-6)) / 8.0, 0.0, 1.0); }
    default: { return clamp(d1, 0.0, 1.0); }
  }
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
// The grain axis in the xz plane at `angle`, the axis brushed, scratched and ringed patterns share.
fn g_axis(angle: f32) -> vec3f {
  return vec3f(cos(angle), 0.0, sin(angle));
}
// Bands across `angle` in the xy plane, or with `rings` set, rings around the grain axis whose pith lies off the
// part, so long faces show bent stripes and end faces arcs. `warp` bends either with a noise stretched along the grain.
fn g_wave(p: vec3f, angle: f32, warp: f32, rings: bool) -> f32 {
  var s: f32;
  var w: vec3f;
  if (rings) {
    let ax = g_axis(angle);
    let side = cross(ax, vec3f(0.0, 1.0, 0.0));
    let c = vec2f(p.y + 13.0, dot(p, side) + 9.0);
    s = length(c);
    w = vec3f(dot(p, ax) * 0.06, c * 0.35);
  } else {
    let d = g_dir(angle);
    s = p.x * d.x + p.y * d.y;
    w = vec3f(s * 0.35, (p.y * d.x - p.x * d.y) * 0.06, p.z * 0.35);
  }
  var bend = 0.0;
  if (warp > 0.0) {
    bend = warp * g_noise(w);
  }
  return 0.5 + 0.5 * sin(G_TAU * (s + bend));
}
// Sparse thin lines along `d` in a plane, 1 on a scratch.
fn g_scratch2(uv: vec2f, d: vec2f) -> f32 {
  let s = dot(uv, d);
  let t = dot(uv, vec2f(-d.y, d.x)) * 4.0;
  let row = floor(t);
  let r = g_rand(vec3f(row, floor(s * 0.5), 7.0));
  let line = 1.0 - smoothstep(0.0, 0.04, abs(fract(t) - r.x));
  return line * step(0.6, r.y);
}
// Fine streaks along `d` in a plane.
fn g_brushed2(uv: vec2f, d: vec2f) -> f32 {
  let s = dot(uv, d);
  let t = dot(uv, vec2f(-d.y, d.x));
  return clamp(0.5 + 0.5 * g_noise(vec3f(s * 0.08, t * 24.0, 3.0)), 0.0, 1.0);
}
// The grain axis as it runs across one axis plane. A plane square to the axis has none, so it falls back to `angle`
// in its own coordinates, which keeps angles 0 and a quarter turn as they always drew.
fn g_plane_dir(along: vec2f, angle: f32) -> vec2f {
  return normalize(along + 0.05 * g_dir(angle));
}
// A flat pattern on the three axis planes, blended by how squarely the surface faces each, its lines following one
// grain axis so faces sharing it agree.
fn g_triplanar(p: vec3f, n: vec3f, angle: f32, brushed: bool) -> f32 {
  var w = pow(abs(n), vec3f(4.0));
  w /= max(w.x + w.y + w.z, 1e-6);
  let ax = g_axis(angle);
  let dx = g_plane_dir(ax.yz, angle);
  let dy = g_plane_dir(ax.xz, angle);
  let dz = g_plane_dir(ax.xy, angle);
  if (brushed) {
    return w.x * g_brushed2(p.yz, dx) + w.y * g_brushed2(p.xz, dy) + w.z * g_brushed2(p.xy, dz);
  }
  return w.x * g_scratch2(p.yz, dx) + w.y * g_scratch2(p.xz, dy) + w.z * g_scratch2(p.xy, dz);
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
fn g_reg(f: f32) -> u32 {
  return min(u32(max(f, 0.0)), G_REGS - 1u);
}

// The program at `p` on a surface facing `n`, seen from `v`.
fn graph_run(p: vec3f, n: vec3f, v: vec3f) -> GraphOut {
  var o: GraphOut;
  var r: array<vec4f, G_REGS>;
  let head = graph_op(0u);
  let count = min(u32(head.x), G_MAX);
  // Where the patterns are drawn, moved by op 30.
  var at = p;
  for (var i = 0u; i < count; i++) {
    let h = graph_op(1u + 2u * i);
    let k = graph_op(2u + 2u * i);
    let dst = g_reg(h.y);
    let a = r[g_reg(h.z)];
    let b = r[g_reg(h.w)];
    let q = at / max(k.x, 0.01);
    var x = a;
    switch u32(h.x) {
      case 1u: { x = k; }
      case 2u: { x = vec4f(g_fbm(q, k.y, k.z, k.w)); }
      case 3u: { x = vec4f(g_voronoi(q)); }
      case 4u: { x = vec4f(g_wave(q, k.y, k.z, k.w > 0.5)); }
      case 5u: { x = vec4f(g_triplanar(q, n, k.y, false)); }
      case 6u: { x = vec4f(g_triplanar(q, n, k.y, true)); }
      case 7u: { x = vec4f(pow(1.0 - clamp(abs(dot(n, v)), 0.0, 1.0), max(k.x, 0.01))); }
      case 8u: { x = mix(a, b, clamp(r[g_reg(k.x)].x, 0.0, 1.0)); }
      // A colour ramp's segment: toward stop k.rgb at k.w from the one at h.w, held past either end.
      case 9u: { x = mix(r[dst], vec4f(k.rgb, 1.0), clamp((a.x - h.w) / max(k.w - h.w, 1e-5), 0.0, 1.0)); }
      case 10u: { x = g_math(u32(k.x), a, b); }
      // A noise kind other than the plain 3D fractal: its extra settings in a, the fourth coordinate in b.
      case 12u: { x = vec4f(g_noise_kind(q, b.x, k.y, k.z, k.w, a)); }
      case 13u: { x = vec4f(g_cells(q, u32(k.y), u32(k.z))); }
      // A colour linked into a value input reads as its luminance, the colour being linear.
      case 11u: { x = vec4f(dot(a.rgb, vec3f(0.2126, 0.7152, 0.0722))); }
      // The picture's number in h.w, its settings in a.
      case 14u: { x = g_picture(at, n, k, i32(h.w), a, head.yzw, graph_op(1u + 2u * count).xyz); }
      case 15u: { x = vec4f(dot(a, k)); }
      case 16u: { x = vec4f(n, 1.0); }
      // k.y 2 lets the material's own color through where a picture is transparent.
      case 20u: { o.base = vec4f(clamp(a.rgb, vec3f(0.0), vec3f(1.0)), k.x * mix(1.0, clamp(a.w, 0.0, 1.0), max(k.y - 1.0, 0.0))); }
      case 21u: { o.rough = vec2f(clamp(a.x, 0.0, 1.0), k.x); }
      case 22u: { o.metal = vec2f(clamp(a.x, 0.0, 1.0), k.x); }
      case 23u: { o.height = vec2f(a.x * k.y, k.x); }
      case 24u: { o.normal = vec4f(g_normal(a.xyz, n), 1.0); }
      // Another input of the Material node: its slot in k.x, the range it holds to in k.y and k.z, times k.w.
      case 25u: { graph_param(u32(k.x), clamp(a, vec4f(k.y), vec4f(k.z)) * k.w); }
      case 30u: { at = select(p, a.xyz, k.x > 0.5); }
      case 31u: { x = vec4f(p - head.yzw * k.x, 1.0); }
      case 32u: { x = vec4f(v, 1.0); }
      case 33u: { x = g_vector(u32(k.y), a.xyz, b.xyz, r[g_reg(k.x)].x); }
      case 34u: { x = vec4f(a.xyz + 2.0 * cross(k.xyz, cross(k.xyz, a.xyz) + k.w * a.xyz), 1.0); }
      // The Switch: b from the whole number k.y on, else a.
      case 35u: { x = select(a, b, floor(r[g_reg(k.x)].x + 0.5) >= k.y); }
      case 36u: { x = vec4f(a.x, b.x, r[g_reg(k.x)].x, 1.0); }
      default: {}
    }
    r[dst] = x;
  }
  return o;
}
