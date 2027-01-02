// Prepended by rq.wgsl or sw.wgsl, which define trace(o, d, tmax, shadow, mask).

struct Light {
  // towards the light, 1 - cos of its angular radius (0 for a delta light)
  dir: vec4f,
  // irradiance, the chance a light sample picks it
  color: vec4f,
}
// A scene light, lamps.rs pack: position and kind (0 point, 1 spot, 2 area, 3 sun), the way it shines (towards a
// sun) and its radius, radiance (intensity for a delta lamp) and the chance a sun is picked by among the suns, an area's
// half width axis or the spot cone's cosine or a sun's 1 - cos, an area's half height axis and the spot's blend width or
// the irradiance of all the suns. 4 more on the kind keeps the lamp out of reflections.
struct Lamp { a: vec4f, b: vec4f, c: vec4f, d: vec4f, e: vec4f }
struct U {
  w: u32, h: u32, sample: u32, row0: u32,
  // flags: bit 0 writes the AOVs, bits 1 and 2 pick the estimator, above them the side of a coarse block
  rows: u32, n_inst: u32, bounces: u32, flags: u32,
  // eye.w the lens aperture radius, fwd.w its focus distance; fwd is unit
  // up.w scales an ortho view plane to the lens its backdrop is seen through, else 0
  eye: vec4f, fwd: vec4f, right: vec4f, up: vec4f,
  // sky_bottom.w a Z up map's turn, in revolutions
  sky_top: vec4f, sky_bottom: vec4f,
  // tone.y 1 for ortho, tone.z how far behind the eye ortho rays start, tone.w the firefly clamp
  tone: vec4f,
  lights: array<Light, 4>,
  // discs, environment layout (0 none, 1 Y up, 2 Z up), the chance a light
  // sample picks the environment as f32 bits, 1 when camera misses show it
  n_lights: vec4u,
  // rgb, w 1 when camera misses show it instead of the sky
  background: vec4f,
  // emitter table start in lights (vec4s), its entries, the chance a light
  // sample picks an emitter and the table's total power, both as f32 bits
  emit: vec4u,
  // the ground's centre, height and half its side
  ground0: vec4f,
  // x 1 when camera rays show its shadow, y the map's luminance irradiance on
  // it, z the gradient's when no map is held, w twice the seed, one more without the blue noise
  ground1: vec4f,
  // lamps, the chance a light sample after the emitters picks one as f32 bits, the subsurface walk's step cap and the
  // scene's diagonal as f32 bits (0 when it holds nothing)
  lamp_n: vec4u,
  // the most diffuse, glossy and transmission bounces, and the bounce Russian roulette starts at
  limits: vec4u,
  // x the firefly clamp on direct light, f32 max when off, y the adaptive sampling target error (0 off), z the samples
  // before it starts, w the noise per sample that takes every sample
  clamps: vec4f,
  // Where lights holds the lamps, how many of them are suns, which come first, and where lamp_tree.rs's nodes over the
  // others and the photon pass's pairs start.
  lamp_at: vec4u,
  // The lines of a print: the height of a layer, of the build plate and the width of a line.
  print: vec4f,
  // The caustic photon pass, caustics.rs: x the gather radius (0 when it is off), y the flux a stored photon power
  // unit carries, z 1 when a
  // body casting shadows lets light through
  caustic: vec4f,
  // targets, light and target pairs, photons a pass traces
  caustic_n: vec4u,
  // Bounding spheres of the solid glass bodies, centre and radius.
  targets: array<vec4f, 8>,
}
struct Inst {
  o2w0: vec4f, o2w1: vec4f, o2w2: vec4f,
  w2o0: vec4f, w2o1: vec4f, w2o2: vec4f,
  // vertex base, index base, material base, triangle base
  base: vec4u,
  // node base, material count, flags (bit 0 relief, bit 1 emitters), emitter table offset
  extra: vec4u,
  // x: one more than the row of pos its texture coordinates start at, 0 for none
  coords: vec4u,
}
struct Mat {
  base: vec4f, emission: vec4f, pbr: vec4f, attenuation: vec4f, coat: vec4f, specular: vec4f, sheen: vec4f,
  // subsurface weight, then its radius per channel
  sss: vec4f,
  // anisotropy, scatter distance, flakes, flake size
  // a thin film's thickness in nm and its index
  film: vec4f,
  // the graph program's first row in mats as bits, y 1 when it has one
  graph: vec4f,
  // how far the highlight is stretched and which way, the diffuse roughness, which way the subsurface scatters
  lobes: vec4f,
  // the coat's color and its index
  dye: vec4f,
}
struct Hit { ok: bool, t: f32, inst: u32, prim: u32, bary: vec2f }

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read_write> accum: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> aov: array<vec4f>;
@group(0) @binding(3) var<storage, read> pos: array<vec4f>;
@group(0) @binding(4) var<storage, read> nrm: array<vec4f>;
@group(0) @binding(5) var<storage, read> idx: array<u32>;
@group(0) @binding(6) var<storage, read> slots: array<u32>;
@group(0) @binding(7) var<storage, read> cols: array<u32>;
@group(0) @binding(8) var<storage, read> insts: array<Inst>;
@group(0) @binding(9) var<storage, read> mats: array<Mat>;
@group(0) @binding(12) var env_map: texture_2d<f32>;
// The environment's tables as env.rs lays them out, then the emitter alias
// table, one (chance, alias, instance, triangle) per emitting triangle, then what u.lamp_at points at.
@group(0) @binding(13) var<storage, read> lights: array<vec4f>;

const PI = 3.14159265;
const SOLID = 1u;
const VERTEX_COLORS = 2u;
const NO_LIGHT = 4u;
const THIN = 8u;
const DRIVEN_GLASS = 16u;
const SHEEN_OF_BASE = 32u;
const PRINT_LINES = 64u;
const PLASTIC = 128u;
// As bsdf.rs: the walk's shortest mean free path as a share of the scene's diagonal and in ray offsets at its entry.
const WALK_MIN_SHARE = 1e-4;
const WALK_EPS_PATHS = 4.0;
const EST_NEE = 1u;
const EST_BSDF = 2u;
const INST_NO_RECEIVE = 4u;
const INST_HOLDOUT = 8u;
const RAY_CAMERA = 1u;
const RAY_SHADOW = 2u;
const RAY_BOUNCE = 4u;
const RAY_NO_SHADOW = 8u;
// Bodies that cast shadows and let light through, which RAY_SHADOW leaves out.
const RAY_GLASS = 16u;
// What a path met in glass since it last scattered off an opaque surface: a transmission, a reflection, solid glass,
// rough glass, the cut out share of a surface that is no glass.
const CH_T = 1u;
const CH_R = 2u;
const CH_S = 4u;
const CH_X = 8u;
const CH_A = 16u;
const SHADOW_GLASS = 16u;

@group(0) @binding(15) var blue: texture_2d<f32>;
@group(0) @binding(16) var graph_pictures: texture_2d_array<f32>;

var<private> seed: u32;
// The camera path's first dimensions come in pairs from a shuffled, scrambled Sobol set, the same set in every
// pixel turned by the pixel's blue noise: unbiased in each pixel, while neighbours' errors cancel at low
// frequencies. Later dimensions, and the photon pass, use the hash.
const BLUE_DIMS = 12u;
var<private> blue_dim: u32 = BLUE_DIMS;
var<private> blue_v: array<f32, 12>;
fn pcg(v: u32) -> u32 {
  let s = v * 747796405u + 2891336453u;
  let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
  return (w >> 22u) ^ w;
}
fn laine_karras(x0: u32, s: u32) -> u32 {
  var x = x0 + s;
  x ^= x * 0x6c50b47cu;
  x ^= x * 0xb82f1e52u;
  x ^= x * 0xc7afe638u;
  x ^= x * 0x8d22f6e6u;
  return x;
}
fn owen(x: u32, s: u32) -> u32 { return reverseBits(laine_karras(reverseBits(x), s)); }
fn sobol2(i0: u32) -> u32 {
  var i = i0;
  var v = 0x80000000u;
  var r = 0u;
  while (i != 0u) {
    if ((i & 1u) != 0u) { r ^= v; }
    i >>= 1u;
    v ^= v >> 1u;
  }
  return r;
}
// Sample n of the pixel at px, all BLUE_DIMS at once so rnd() only indexes them.
fn blue_set(px: vec2u, n: u32) {
  let run = u32(u.ground1.w);
  if ((run & 1u) != 0u) { return; }
  // Seed 0 leaves every hash and the texture's place as they are.
  let turn = select(0u, pcg(run), run != 0u);
  for (var pair = 0u; pair < BLUE_DIMS / 2u; pair++) {
    let ps = pcg(pair + 0x632be5abu) ^ turn;
    let i = owen(n, ps);
    let b = textureLoad(blue, vec2i((px + pair * vec2u(23u, 41u) + vec2u(turn & 63u, (turn >> 6u) & 63u)) & vec2u(63u)), 0);
    let c = (pair * 2u) & 3u;
    let vx = owen(reverseBits(i), pcg(ps ^ (pair * 2u + 1u))) + u32(b[c] * 4294967040.0);
    let vy = owen(sobol2(i), pcg(ps ^ (pair * 2u + 2u))) + u32(b[c + 1u] * 4294967040.0);
    blue_v[pair * 2u] = f32(vx >> 8u) / 16777216.0;
    blue_v[pair * 2u + 1u] = f32(vy >> 8u) / 16777216.0;
  }
  blue_dim = 0u;
}
fn rnd() -> f32 {
  if (blue_dim < BLUE_DIMS) {
    let v = blue_v[blue_dim];
    blue_dim++;
    return v;
  }
  seed = seed * 747796405u + 2891336453u;
  var w = ((seed >> ((seed >> 28u) + 4u)) ^ seed) * 277803737u;
  w = (w >> 22u) ^ w;
  return f32(w) / 4294967296.0;
}
fn basis(n: vec3f) -> mat3x3f {
  let s = select(-1.0, 1.0, n.z >= 0.0);
  let a = -1.0 / (s + n.z);
  let b = n.x * n.y * a;
  return mat3x3f(vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3f(b, s + n.y * n.y * a, -n.y), n);
}
fn onb(n: vec3f, d: vec3f) -> vec3f { return basis(n) * d; }
fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn schlick(f0: vec3f, f90: f32, c: f32) -> vec3f { return f0 + (vec3f(f90) - f0) * pow(1.0 - clamp(c, 0.0, 1.0), 5.0); }
fn g1(c: f32, a: f32) -> f32 {
  let a2 = a * a;
  return 2.0 * c / (c + sqrt(a2 + (1.0 - a2) * c * c));
}
// 1 - (n.h)^2 from the cross product, which keeps a near mirror lobe's peak in f32.
fn d_ggx(n: vec3f, h: vec3f, a: f32) -> f32 {
  let a2 = a * a;
  let c = cross(n, h);
  let nh = dot(n, h);
  let t = dot(c, c) + nh * nh * a2;
  return a2 / (PI * t * t);
}
// A normal visible from v, sampled in the spherical cap (Dupuy and Benyoub 2023).
fn vndf(n: vec3f, v: vec3f, a: f32) -> vec3f {
  let bm = basis(n);
  let vl = transpose(bm) * v;
  let vs = normalize(vec3f(a * vl.x, a * vl.y, max(vl.z, 1e-4)));
  let phi = 2.0 * PI * rnd();
  let z = (1.0 - rnd()) * (1.0 + vs.z) - vs.z;
  let st = sqrt(clamp(1.0 - z * z, 0.0, 1.0));
  let hs = vec3f(st * cos(phi), st * sin(phi), z) + vs;
  return normalize(bm * vec3f(a * hs.x, a * hs.y, max(hs.z, 1e-6)));
}
fn fresnel(ci: f32, eta: f32) -> f32 {
  let s2 = eta * eta * (1.0 - ci * ci);
  if (s2 >= 1.0) { return 1.0; }
  let ct = sqrt(1.0 - s2);
  let rs = (eta * ci - ct) / (eta * ci + ct);
  let rp = (ci - eta * ct) / (ci + eta * ct);
  return 0.5 * (rs * rs + rp * rp);
}
fn env(d: vec3f) -> vec3f {
  return mix(u.sky_bottom.rgb, u.sky_top.rgb, d.z * 0.5 + 0.5) * u.sky_top.w;
}

fn lf(i: u32) -> f32 { return lights[i >> 2u][i & 3u]; }
fn env_on() -> bool { return u.n_lights.y != 0u; }
fn env_chance() -> f32 { return bitcast<f32>(u.n_lights.z); }
// (u, v) of d, v in image rows from row 0 (env.rs uv).
fn env_uv(d: vec3f) -> vec2f {
  if (u.n_lights.y == 1u) {
    return vec2f(fract(atan2(d.z, d.x) / (2.0 * PI) + 0.5), 1.0 - acos(clamp(d.y, -1.0, 1.0)) / PI);
  }
  return vec2f(fract(atan2(-d.y, d.x) / (2.0 * PI) - u.sky_bottom.w), acos(clamp(d.z, -1.0, 1.0)) / PI);
}
fn env_dir(uv: vec2f) -> vec3f {
  if (u.n_lights.y == 1u) {
    let p = (1.0 - uv.y) * PI;
    let t = (uv.x - 0.5) * 2.0 * PI;
    return vec3f(sin(p) * cos(t), cos(p), sin(p) * sin(t));
  }
  let th = uv.y * PI;
  let az = -2.0 * PI * (uv.x + u.sky_bottom.w);
  return vec3f(sin(th) * cos(az), sin(th) * sin(az), cos(th));
}
fn env_texel(uv: vec2f) -> vec2u {
  let wh = vec2u(u32(lf(0u)), u32(lf(1u)));
  return min(vec2u(uv * vec2f(wh)), wh - 1u);
}
// Nearest, the same piecewise constant radiance the pdf follows.
fn env_light(d: vec3f) -> vec3f {
  return max(textureLoad(env_map, env_texel(env_uv(d)), 0).rgb, vec3f(0.0)) * u.sky_top.w;
}
// Bilinear, for camera misses.
fn env_view(d: vec3f) -> vec3f {
  let wh = vec2i(textureDimensions(env_map));
  let p = env_uv(d) * vec2f(wh) - 0.5;
  let f = fract(p);
  let i = vec2i(floor(p));
  let x0 = (i.x % wh.x + wh.x) % wh.x;
  let x1 = (x0 + 1) % wh.x;
  let y0 = clamp(i.y, 0, wh.y - 1);
  let y1 = clamp(i.y + 1, 0, wh.y - 1);
  let a = mix(textureLoad(env_map, vec2i(x0, y0), 0).rgb, textureLoad(env_map, vec2i(x1, y0), 0).rgb, f.x);
  let b = mix(textureLoad(env_map, vec2i(x0, y1), 0).rgb, textureLoad(env_map, vec2i(x1, y1), 0).rgb, f.x);
  return max(mix(a, b, f.y), vec3f(0.0)) * u.sky_top.w;
}
fn cdf_step(base: u32, i: u32) -> f32 {
  return lf(base + i) - select(0.0, lf(base + i - 1u), i > 0u);
}
fn cdf_search(base: u32, n: u32, r: f32) -> u32 {
  var lo = 0u;
  var hi = n - 1u;
  while (lo < hi) {
    let mid = (lo + hi) / 2u;
    if (lf(base + mid) > r) { hi = mid; } else { lo = mid + 1u; }
  }
  return lo;
}
// The solid angle pdf a light sample picks d with, given it picked the map.
fn env_pdf(d: vec3f) -> f32 {
  let w = u32(lf(0u));
  let h = u32(lf(1u));
  let uv = env_uv(d);
  let t = env_texel(uv);
  let s = sin(uv.y * PI);
  if (s <= 0.0) { return 0.0; }
  let p = cdf_step(u32(lf(2u)), t.y) * cdf_step(u32(lf(3u)) + t.y * w, t.x) * f32(w * h);
  return p / (2.0 * PI * PI * s);
}
fn sample_env() -> vec3f {
  let w = u32(lf(0u));
  let h = u32(lf(1u));
  let row = cdf_search(u32(lf(2u)), h, rnd());
  let col = cdf_search(u32(lf(3u)) + row * w, w, rnd());
  return env_dir(vec2f((f32(col) + rnd()) / f32(w), (f32(row) + rnd()) / f32(h)));
}
// Decode pack_paint before interpolation so the blend stays linear.
fn vcol(i: u32) -> vec3f {
  let bits = cols[i];
  let rgb = vec3f(vec3u(bits, bits >> 10u, bits >> 20u) & vec3u(1023u)) / 1023.0;
  return rgb * rgb;
}
// Use the same linear paint at ray hits and at points sampled on a lamp.
fn tri_albedo(m: Mat, it: Inst, ib: u32, bary: vec2f) -> vec3f {
  if ((bitcast<u32>(m.emission.w) & VERTEX_COLORS) == 0u) { return m.base.rgb; }
  let w0 = 1.0 - bary.x - bary.y;
  let paint = w0 * vcol(it.base.x + idx[ib]) + bary.x * vcol(it.base.x + idx[ib + 1u])
    + bary.y * vcol(it.base.x + idx[ib + 2u]);
  return m.base.rgb * paint;
}
// low: from the point to where it lay before a relief moved it. bent: the triangle stands for part of a curved face.
struct Surf { p: vec3f, ng: vec3f, ns: vec3f, front: bool, low: vec3f, bent: bool }
// The hit's point and its geometric and shading normals, both turned to face against d.
fn surf(h: Hit, o: vec3f, d: vec3f) -> Surf {
  let it = insts[h.inst];
  let ib = it.base.y + h.prim * 3u;
  let i0 = it.base.x + idx[ib]; let i1 = it.base.x + idx[ib + 1u]; let i2 = it.base.x + idx[ib + 2u];
  let w0 = 1.0 - h.bary.x - h.bary.y;
  let a = pos[i0].xyz;
  let gl = cross(pos[i1].xyz - a, pos[i2].xyz - a);
  let nl = w0 * nrm[i0] + h.bary.x * nrm[i1] + h.bary.y * nrm[i2];
  let sl = nl.xyz;
  var s: Surf;
  s.p = o + d * h.t;
  s.low = select(vec3f(0.0), normalize(sl) * -nl.w, nl.w != 0.0);
  // Not normalized, else the middle of a triangle reads as flat.
  s.bent = abs(dot(sl, gl)) < 0.99999 * length(gl);
  s.ng = normalize(gl.x * it.w2o0.xyz + gl.y * it.w2o1.xyz + gl.z * it.w2o2.xyz);
  var ns = sl.x * it.w2o0.xyz + sl.y * it.w2o1.xyz + sl.z * it.w2o2.xyz;
  s.ns = select(s.ng, normalize(ns), dot(ns, ns) > 1e-12);
  s.front = dot(s.ng, d) < 0.0;
  if (!s.front) { s.ng = -s.ng; s.ns = -s.ns; }
  if (dot(s.ns, s.ng) < 0.0) { s.ns = s.ng; }
  return s;
}

// capped: the walk ran out of steps inside the mesh or got out of an open one, so the caller shades the entry as
// diffuse rather than lose the path.
struct Walk { ok: bool, capped: bool, s: Surf, thr: vec3f }
// The subsurface random walk (Chiang et al. 2016, as Cycles has it): isotropic scattering inside the mesh until the
// path reaches its surface again, the distance drawn from one channel and weighted over all three. Each step traces
// only as far as its drawn distance, which keeps it cheap. The free path is held to the scene's scale and to a few
// ray offsets `eps`, so the entry's offset is not many free paths deep.
fn walk(o0: vec3f, d0: vec3f, albedo: vec3f, radius: vec3f, eps: f32, lean: f32) -> Walk {
  var w: Walk;
  w.ok = false;
  w.capped = false;
  w.thr = vec3f(1.0);
  let a = clamp(albedo, vec3f(0.0), vec3f(0.999));
  var alb = vec3f(1.0) - exp(a * (vec3f(-5.09406) + a * (vec3f(2.61188) - a * 4.31805)));
  let sc = vec3f(1.9) - a + 3.5 * (a - 0.8) * (a - 0.8);
  let diag = scene_diag();
  let st = 1.0 / max(radius * sc, vec3f(max(diag * WALK_MIN_SHARE, max(WALK_EPS_PATHS * eps, 1e-6))));
  var steps = walk_steps();
  let leans = LOBES && abs(lean) > 1e-3;
  if (leans) {
    // The albedo that gives the same color back at a lean (similarity). The free path stays, so light that leans on
    // gets deeper.
    alb = alb / (1.0 - lean + alb * lean);
    steps = u32(f32(steps) * clamp(1.0 / (1.0 - lean), 1.0, 4.0));
  }
  var o = o0;
  var d = d0;
  for (var k = 0u; k < steps; k++) {
    // A miss scatters in free space, so on an open mesh, through a leak or a wall under eps the walk is outside.
    // Past the scene's diagonal from the entry it surely is, and an unbounded probe that misses proves it, as no
    // closed surface is around it.
    w.capped = diag > 0.0 && dot(o - o0, o - o0) > diag * diag;
    if (!w.capped && (k & 15u) == 8u) { w.capped = !trace(o, d, 1e30, true, 0xFFu).ok; }
    if (w.capped) {
      // Whole, as a closed mesh would have given it back, but for the odd path that weighs many times the others.
      w.thr = min(w.thr, vec3f(8.0));
      return w;
    }
    let c = min(u32(rnd() * 3.0), 2u);
    let sigma = dot(st, select(vec3f(0.0), vec3f(1.0), vec3u(c) == vec3u(0u, 1u, 2u)));
    let t = -log(max(1.0 - rnd(), 1e-12)) / sigma;
    let h = trace(o, d, t, false, 0xFFu);
    if (h.ok) {
      let tr = exp(-st * h.t);
      w.thr *= tr / max(dot(tr, vec3f(1.0 / 3.0)), 1e-12);
      w.s = surf(h, o, d);
      w.s.ng = -w.s.ng;
      w.s.ns = -w.s.ns;
      w.ok = true;
      return w;
    }
    let tr = exp(-st * t);
    w.thr *= alb * st * tr / max(dot(st * tr, vec3f(1.0 / 3.0)), 1e-12);
    o += d * t;
    var z = 1.0 - 2.0 * rnd();
    if (leans) {
      // Henyey and Greenstein's cosine to the way it came.
      let q = (1.0 - lean * lean) / (1.0 + lean * z);
      z = clamp((1.0 + lean * lean - q * q) / (2.0 * lean), -1.0, 1.0);
    }
    let ph = 2.0 * PI * rnd();
    let r = sqrt(max(0.0, 1.0 - z * z));
    let turn = vec3f(r * cos(ph), r * sin(ph), z);
    d = select(turn, onb(d, turn), leans);
    if (k >= 16u) {
      let q = clamp(max(w.thr.x, max(w.thr.y, w.thr.z)), 0.05, 0.98);
      if (rnd() > q) { return w; }
      w.thr /= q;
    }
  }
  w.capped = true;
  w.thr = min(w.thr, vec3f(1.0));
  return w;
}

// What a camera ray that misses shows.
fn backdrop(d: vec3f) -> vec3f {
  let sky = select(env(d), env_view(d), env_on());
  return select(sky, u.background.rgb, u.background.w > 0.0 && u.n_lights.w == 0u);
}
fn mis(a: f32, b: f32) -> f32 { return a * a / (a * a + b * b); }
// The colour a path at `hue`, 0 the red end and 1 the blue, carries for white light: each channel's mean over the
// range is 1.
fn hue_rgb(hue: f32) -> vec3f {
  let c = cos(PI * hue);
  let c2 = c * c;
  return vec3f(select(0.0, 4.0 * c2, hue < 0.5), 2.0 - 2.0 * c2, select(4.0 * c2, 0.0, hue < 0.5));
}
// A colour's index of refraction, `ior` in the middle of the range.
fn hue_iors(ior: f32, dispersion: f32, hue: vec4f) -> vec4f {
  return ior + (2.0 * hue - 1.0) * (ior - 1.0) * 0.025 * dispersion;
}
// A dispersed path's four hues, so evenly spaced that at equal shares they add to white.
fn hue_set(u0: f32) -> vec4f { return 1.0 - abs(2.0 * fract(u0 + vec4f(0.0, 0.25, 0.5, 0.75)) - 1.0); }
// Their colour at `share`, which adds to 1.
fn hue_mix(hues: vec4f, share: vec4f) -> vec3f {
  return hue_rgb(hues.x) * share.x + hue_rgb(hues.y) * share.y + hue_rgb(hues.z) * share.z + hue_rgb(hues.w) * share.w;
}
// `tone` is what dispersion makes of white light on this path: it is held to the light it stands for, else the hues
// bright by luminance are clamped most and glass turns purple.
// indirect picks the clamp: tone.w for light that took a bounce, clamps.x for direct light.
fn add(c0: vec3f, indirect: bool, clamp_on: bool, tone: vec3f) -> vec3f {
  let c = c0 * tone;
  let l = lum(c) / lum(tone);
  let k = select(u.clamps.x, u.tone.w, indirect);
  if (clamp_on && l > k) { return c * (k / l); }
  return c;
}

// The opaque layers: a clear coat over GGX specular over diffuse.
struct Bsdf {
  f0: vec3f, f90: f32,
  diffuse: vec3f, a: f32,
  // the chance a bounce under the coat samples the specular lobe
  ps: f32,
  coat: f32, ca: f32,
  // the chance a bounce samples the coat, and what the coat lets through
  pc: f32, base: f32,
  // Under LOBES only. The coat's reflectance and the way it faces; the way the highlight is stretched and its
  // roughness along and across it, 0 for round; the sheen's color and exponent.
  cf: f32, cn: vec3f,
  way: vec3f, ab: vec2f,
  sheen: vec3f, se: f32,
  // the diffuse color and roughness; the coat's color, one over its index squared for its weight, and what it took on
  // the way in
  color: vec3f, chalk: f32,
  dye: vec4f, dyed: vec3f, cw: f32,
}
// A stretched highlight's distribution, masking and sampled normal.
fn d_ggx2(n: vec3f, t: vec3f, h: vec3f, ab: vec2f) -> f32 {
  let q = vec2f(dot(h, t), dot(h, cross(n, t))) / ab;
  let nh = dot(n, h);
  let k = dot(q, q) + nh * nh;
  return 1.0 / (PI * ab.x * ab.y * k * k);
}
fn g12(n: vec3f, t: vec3f, w: vec3f, c: f32, ab: vec2f) -> f32 {
  let q = vec2f(dot(w, t), dot(w, cross(n, t))) * ab;
  return 2.0 * c / (c + sqrt(c * c + dot(q, q)));
}
fn vndf2(n: vec3f, t: vec3f, v: vec3f, ab: vec2f) -> vec3f {
  let b = cross(n, t);
  let vs = normalize(vec3f(ab.x * dot(v, t), ab.y * dot(v, b), max(dot(v, n), 1e-4)));
  let phi = 2.0 * PI * rnd();
  let z = (1.0 - rnd()) * (1.0 + vs.z) - vs.z;
  let st = sqrt(clamp(1.0 - z * z, 0.0, 1.0));
  let hs = vec3f(st * cos(phi), st * sin(phi), z) + vs;
  return normalize(t * ab.x * hs.x + b * ab.y * hs.y + n * max(hs.z, 1e-6));
}
// What a dyed coat leaves of light that comes in under it along the cosine c.
fn dyed_out(s: Bsdf, c: f32) -> vec3f {
  return mix(vec3f(1.0), s.dyed * coat_dye(s.dye.rgb, coat_long(c, s.dye.w)), s.cw);
}
// rgb f times n.l towards l, w the pdf a bounce picks l with. gloss 0 leaves the highlights out of rgb.
fn bsdf_eval(s: Bsdf, n: vec3f, v: vec3f, l: vec3f, nv: f32, gloss: f32) -> vec4f {
  let under = bsdf_under(s, n, v, l, nv, gloss);
  if (s.coat <= 0.0) { return under; }
  let m = select(n, s.cn, LOBES);
  let ml = dot(m, l);
  if (ml <= 0.0) { return vec4f(under.rgb, (1.0 - s.pc) * under.w); }
  let mv = select(nv, max(dot(m, v), 1e-4), LOBES);
  let h = normalize(v + l);
  let vh = max(dot(v, h), 1e-4);
  let d = g1(mv, s.ca) * d_ggx(m, h, s.ca) / (4.0 * mv);
  let cf = select(0.04, s.cf, LOBES);
  let f = gloss * s.coat * schlick(vec3f(cf), 1.0, vh).x * d * g1(ml, s.ca);
  return vec4f(under.rgb + f, s.pc * d + (1.0 - s.pc) * under.w);
}
// The same of the layers the coat lies over.
fn bsdf_under(s: Bsdf, n: vec3f, v: vec3f, l: vec3f, nv: f32, gloss: f32) -> vec4f {
  let nl = dot(n, l);
  if (nl <= 0.0) { return vec4f(0.0); }
  let h = normalize(v + l);
  let vh = max(dot(v, h), 1e-4);
  var d = d_ggx(n, h, s.a);
  var gv = g1(nv, s.a);
  var gl = g1(nl, s.a);
  var diffuse = s.diffuse / PI;
  if (LOBES) {
    if (s.ab.x > 0.0) {
      d = d_ggx2(n, s.way, h, s.ab);
      gv = g12(n, s.way, v, nv, s.ab);
      gl = g12(n, s.way, l, nl, s.ab);
    }
    if (s.chalk > 0.0) { diffuse *= chalk(s.color, s.chalk, nl, nv, dot(l, v)); }
  }
  let spec = schlick(s.f0, s.f90, vh) * d * gv * gl / (4.0 * nv * nl);
  var f = s.base * (spec * gloss + diffuse);
  var pdf = s.ps * gv * d / (4.0 * nv) + (1.0 - s.ps) * nl / PI;
  if (LOBES) {
    if (s.cw > 0.0) { f *= dyed_out(s, max(dot(s.cn, l), 0.0)); }
    if (s.se > 0.0) {
      let c = cross(n, h);
      f += s.sheen * sheen_lobe(dot(c, c), nl, nv, s.se);
    }
  }
  return vec4f(f * nl, pdf);
}

// rgb the radiance of the light discs along d, w the pdf a light sample picks d with.
fn discs(d: vec3f) -> vec4f {
  var r = vec4f(0.0);
  for (var k = 0u; k < u.n_lights.x; k++) {
    let li = u.lights[k];
    if (li.dir.w > 0.0 && dot(d, li.dir.xyz) >= 1.0 - li.dir.w) {
      let sa = 2.0 * PI * li.dir.w;
      r += vec4f(li.color.rgb / sa, li.color.w / sa);
    }
  }
  return r;
}
fn in_disc(li: Light) -> vec3f {
  if (li.dir.w <= 0.0) { return li.dir.xyz; }
  let q = rnd() * li.dir.w;
  let st = sqrt(max(q * (2.0 - q), 0.0));
  let phi = 2.0 * PI * rnd();
  return onb(li.dir.xyz, vec3f(st * cos(phi), st * sin(phi), 1.0 - q));
}
// t is how far the shadow ray goes.
struct LightSample { l: vec3f, pdf: f32, e: vec3f, t: f32 }

fn lamp_chance() -> f32 { return bitcast<f32>(u.lamp_n.y); }
fn walk_steps() -> u32 { return u.lamp_n.z; }
fn scene_diag() -> f32 { return bitcast<f32>(u.lamp_n.w); }
fn lamp(k: u32) -> Lamp {
  let i = u.lamp_at.x + k * 5u;
  return Lamp(lights[i], lights[i + 1u], lights[i + 2u], lights[i + 3u], lights[i + 4u]);
}
fn lamp_kind(lp: Lamp) -> u32 { return u32(lp.a.w + 0.5) & 3u; }
fn unreflected(k: u32) -> bool { return lights[u.lamp_at.x + k * 5u].w > 3.5; }
// Blender's spotmask for l from the surface towards the lamp.
fn spot(lp: Lamp, l: vec3f) -> f32 {
  if (lamp_kind(lp) != 1u) { return 1.0; }
  let c = dot(-l, lp.b.xyz);
  if (lp.e.w <= 0.0) { return select(0.0, 1.0, c >= lp.d.w); }
  return smoothstep(0.0, 1.0, (c - lp.d.w) / lp.e.w);
}
// 1 - cos of the cone a sphere r wide fills dist away, kept in f32 for a small far sphere.
fn sphere_omc(dist: f32, r: f32) -> f32 {
  let x = clamp(r * r / (dist * dist), 0.0, 1.0);
  return x / (1.0 + sqrt(1.0 - x));
}
fn lamp_area(lp: Lamp) -> f32 { return 4.0 * length(lp.d.xyz) * length(lp.e.xyz); }
// A direction to lamp k from p. e is radiance over the solid angle pdf, pdf is 0 for a delta lamp.
fn sample_lamp(k: u32, p: vec3f) -> LightSample {
  let lp = lamp(k);
  let kind = lamp_kind(lp);
  if (kind == 3u) {
    if (lp.d.w <= 0.0) { return LightSample(lp.b.xyz, 0.0, lp.c.rgb, 1e30); }
    let q = rnd() * lp.d.w;
    let st = sqrt(max(q * (2.0 - q), 0.0));
    let phi = 2.0 * PI * rnd();
    let pdf = 1.0 / (2.0 * PI * lp.d.w);
    return LightSample(onb(lp.b.xyz, vec3f(st * cos(phi), st * sin(phi), 1.0 - q)), pdf, lp.c.rgb / pdf, 1e30);
  }
  if (kind == 2u) {
    if (!(lamp_area(lp) > 0.0)) { return LightSample(lp.b.xyz, 1.0, vec3f(0.0), 0.0); }
    let q = lp.a.xyz + (2.0 * rnd() - 1.0) * lp.d.xyz + (2.0 * rnd() - 1.0) * lp.e.xyz;
    let dv = q - p;
    let t = length(dv);
    let l = dv / max(t, 1e-20);
    let cl = dot(-l, lp.b.xyz);
    if (cl <= 0.0 || t <= 0.0) { return LightSample(l, 1.0, vec3f(0.0), 0.0); }
    let pdf = t * t / (lamp_area(lp) * cl);
    return LightSample(l, pdf, lp.c.rgb / pdf, t * (1.0 - 1e-4));
  }
  let dv = lp.a.xyz - p;
  let dist = length(dv);
  let lc = dv / max(dist, 1e-20);
  let r = lp.b.w;
  if (r <= 0.0) {
    return LightSample(lc, 0.0, lp.c.rgb * spot(lp, lc) / max(dist * dist, 1e-20), dist * (1.0 - 1e-4));
  }
  if (dist <= r) { return LightSample(lc, 1.0, vec3f(0.0), 0.0); }
  let omc = sphere_omc(dist, r);
  let z = 1.0 - rnd() * omc;
  let st = sqrt(max(1.0 - z * z, 0.0));
  let phi = 2.0 * PI * rnd();
  let l = onb(lc, vec3f(st * cos(phi), st * sin(phi), z));
  let b = dot(l, dv);
  let t = b - sqrt(max(b * b - (dist * dist - r * r), 0.0));
  let pdf = 1.0 / (2.0 * PI * omc);
  return LightSample(l, pdf, lp.c.rgb * spot(lp, lc) / pdf, t * (1.0 - 1e-4));
}
// The luminance irradiance a lamp gives a face up at q, for the ground's pick.
fn lamp_up(lp: Lamp, q: vec3f) -> f32 {
  let kind = lamp_kind(lp);
  if (kind == 3u) {
    let e = select(lp.c.rgb, lp.c.rgb * 2.0 * PI * lp.d.w, lp.d.w > 0.0);
    return lum(e) * max(lp.b.z, 0.0);
  }
  let dv = lp.a.xyz - q;
  let d2 = max(dot(dv, dv), 1e-12);
  let l = dv * inverseSqrt(d2);
  if (kind == 2u) { return lum(lp.c.rgb) * lamp_area(lp) * max(l.z, 0.0) * max(dot(-l, lp.b.xyz), 0.0) / d2; }
  let i = select(lp.c.rgb, lp.c.rgb * PI * lp.b.w * lp.b.w, lp.b.w > 0.0);
  return lum(i) * spot(lp, l) * max(l.z, 0.0) / d2;
}
// The most irradiance the lamps under a node may give p, 0 where none of them shines.
fn lamp_reach(node: u32, p: vec3f) -> f32 {
  let i = u.lamp_at.z + node * 3u;
  let ball = lights[i];
  let faces = lights[i + 1u];
  let way = lights[i + 2u];
  let dv = p - ball.xyz;
  let d2 = max(dot(dv, dv), 1e-12);
  let r2 = ball.w * ball.w;
  var c = 1.0;
  if (d2 > r2 && faces.w + way.y < PI) {
    let to = inverseSqrt(d2);
    let off = acos(clamp(dot(dv, faces.xyz) * to, -1.0, 1.0)) - asin(min(ball.w * to, 1.0)) - faces.w;
    if (off >= way.y) { return 0.0; }
    c = max(cos(max(off, 0.0)), 0.01);
  }
  return way.x * c / max(d2, r2);
}
// The chance a lamp sample at p takes a sun, 1 where no other lamp shines.
fn sun_chance(p: vec3f) -> f32 {
  if (u.lamp_at.y == 0u) { return 0.0; }
  if (u.lamp_at.y == u.lamp_n.x) { return 1.0; }
  let other = lamp_reach(0u, p);
  if (other <= 0.0) { return 1.0; }
  let sun = lights[u.lamp_at.x + 4u].w;
  return clamp(sun / (sun + other), 0.1, 0.9);
}
fn sun_share(k: u32) -> f32 { return lights[u.lamp_at.x + k * 5u + 2u].w; }
// The chance that the walk below goes to a node's near half at p, below 0 where neither half shines.
fn near_chance(node: u32, half: u32, p: vec3f) -> f32 {
  let near = lamp_reach(node + 1u, p);
  let far = lamp_reach(node + 2u * half, p);
  return select(-1.0, near / (near + far), near + far > 0.0);
}
// A lamp for a light sample at p and its chance, 0 when none shines there.
struct Pick { k: u32, chance: f32 }
fn pick_lamp(p: vec3f) -> Pick {
  let suns = u.lamp_at.y;
  let ps = sun_chance(p);
  var r = rnd();
  if (r < ps) {
    r /= ps;
    var k = 0u;
    loop {
      let c = sun_share(k);
      if (k + 1u >= suns || r < c) { return Pick(k, ps * c); }
      r -= c;
      k++;
    }
  }
  r = (r - ps) / (1.0 - ps);
  var chance = 1.0 - ps;
  var node = 0u;
  var k = suns;
  var n = u.lamp_n.x - suns;
  while (n > 1u) {
    let half = n / 2u;
    let c = near_chance(node, half, p);
    if (c < 0.0) { return Pick(k, 0.0); }
    if (r < c) {
      r = min(r / c, 0.99999994);
      chance *= c;
      node += 1u;
      n = half;
    } else {
      r = min((r - c) / max(1.0 - c, 1e-20), 0.99999994);
      chance *= 1.0 - c;
      node += 2u * half;
      k += half;
      n -= half;
    }
  }
  return Pick(k, chance);
}
// The chance pick_lamp takes lamp k at p.
fn picked_chance(k: u32, p: vec3f) -> f32 {
  let suns = u.lamp_at.y;
  let ps = sun_chance(p);
  if (k < suns) { return ps * sun_share(k); }
  var chance = 1.0 - ps;
  var node = 0u;
  var at = k - suns;
  var n = u.lamp_n.x - suns;
  while (n > 1u) {
    let half = n / 2u;
    let c = max(near_chance(node, half, p), 0.0);
    if (at < half) {
      chance *= c;
      node += 1u;
      n = half;
    } else {
      chance *= 1.0 - c;
      node += 2u * half;
      at -= half;
      n -= half;
    }
  }
  return chance;
}
// The radiance of lamp k along a ray from o to d before tmax, w the solid angle pdf sample_lamp has there, 0 for a miss.
fn lamp_along(k: u32, o: vec3f, d: vec3f, tmax: f32) -> vec4f {
  let lp = lamp(k);
  let kind = lamp_kind(lp);
  if (kind == 3u) {
    let hit = lp.d.w > 0.0 && dot(d, lp.b.xyz) >= 1.0 - lp.d.w;
    return vec4f(lp.c.rgb, select(0.0, 1.0 / (2.0 * PI * lp.d.w), hit));
  }
  if (kind == 2u) {
    let dn = dot(d, lp.b.xyz);
    let t = dot(lp.a.xyz - o, lp.b.xyz) / dn;
    if (dn < 0.0 && t > 0.0 && t < tmax) {
      let q = o + d * t - lp.a.xyz;
      let su = dot(q, lp.d.xyz) / dot(lp.d.xyz, lp.d.xyz);
      let sv = dot(q, lp.e.xyz) / dot(lp.e.xyz, lp.e.xyz);
      if (abs(su) <= 1.0 && abs(sv) <= 1.0) { return vec4f(lp.c.rgb, t * t / (lamp_area(lp) * -dn)); }
    }
  } else if (lp.b.w > 0.0) {
    let oc = o - lp.a.xyz;
    let b = dot(oc, d);
    let cc = dot(oc, oc) - lp.b.w * lp.b.w;
    let disc = b * b - cc;
    let t = -b - sqrt(max(disc, 0.0));
    if (cc > 0.0 && disc > 0.0 && t > 0.0 && t < tmax) {
      let far = length(oc);
      return vec4f(lp.c.rgb * spot(lp, -oc / far), 1.0 / (2.0 * PI * sphere_omc(far, lp.b.w)));
    }
  }
  return vec4f(0.0);
}
// The radiance of the lamps a bounce ray from o along d meets before tmax, weighted against the light samples. Without
// `all` the lamps kept out of reflections are left out.
fn lamps_along(o: vec3f, d: vec3f, tmax: f32, last_pdf: f32, est: u32, all: bool) -> vec3f {
  var c = vec3f(0.0);
  let suns = u.lamp_at.y;
  let end = suns + max(2u * (u.lamp_n.x - suns), 1u) - 1u;
  // The suns first, which only a ray that leaves the scene meets, then the nodes, past those the ray misses.
  var i = select(suns, 0u, tmax >= 1e30);
  while (i < end) {
    var k = i;
    if (i >= suns) {
      let at = u.lamp_at.z + (i - suns) * 3u;
      let ball = lights[at];
      let way = lights[at + 2u];
      let n = bitcast<u32>(way.z);
      let first = bitcast<u32>(way.w);
      let to = ball.xyz - o;
      let b = dot(to, d);
      let q = to - b * d;
      if (first >= 0x80000000u || dot(q, q) > ball.w * ball.w || b < -ball.w || b - ball.w > tmax) {
        i += 2u * n - 1u;
        continue;
      }
      if (n > 1u) {
        i += 1u;
        continue;
      }
      k = suns + first;
    }
    i += 1u;
    let s = lamp_along(k, o, d, tmax);
    if (s.w <= 0.0 || (!all && unreflected(k))) { continue; }
    var w = 1.0;
    if (last_pdf > 0.0) {
      if (est == EST_NEE) { w = 0.0; } else if (est != EST_BSDF) {
        w = mis(last_pdf, n_samples() * s.w * (1.0 - em_chance()) * lamp_chance() * picked_chance(k, o));
      }
    }
    c += s.rgb * w;
  }
  return c;
}

// Glass whose clearness a node graph varies counts as rough too: a shadow ray would need the graph at every surface it
// crosses.
fn rough_glass(m: Mat) -> bool {
  return m.pbr.y * m.pbr.y >= 1e-3 || (bitcast<u32>(m.emission.w) & DRIVEN_GLASS) != 0u;
}

// What reaches o + d * tmax: rgb the share of the light the glass on the way lets through, w 0 when the ray met no
// glass, 1 when it passed only thin sheets and 2 when it passed solid glass. Smooth glass is passed straight, unbent,
// with its Fresnel, tint and absorption, so it casts a coloured, lighter shadow; an opaque body or rough glass blocks
// it. With `solid_stops` the caller drops the light past solid glass, so meeting any ends the walk; with `opaque` all
// glass blocks it. A surface that is no glass passes the share its opacity cuts out, which counts as a thin sheet.
fn shadow(o: vec3f, d: vec3f, tmax: f32, solid_stops: bool, opaque: bool) -> vec4f {
  var tr = vec3f(1.0);
  var kind = 0.0;
  var p = o;
  var left = tmax;
  // The first trace takes any opaque blocker, the rest the glass in order. One trace in the loop keeps the kernel
  // small.
  var first = true;
  for (var k = 0u; k <= SHADOW_GLASS; k++) {
    let h = trace(p, d, left, first, select(RAY_GLASS, RAY_SHADOW, first));
    if (first) {
      if (h.ok) { return vec4f(0.0); }
      if (!glass_in_scene()) { return vec4f(1.0, 1.0, 1.0, 0.0); }
      first = false;
      continue;
    }
    if (!h.ok) { return vec4f(tr, kind); }
    let m = tri_mat(insts[h.inst], h.prim);
    let trans = m.pbr.z * (1.0 - m.pbr.x);
    let flags = bitcast<u32>(m.emission.w);
    let thin = (flags & THIN) != 0u;
    let s = surf(h, p, d);
    var t = vec3f(0.0);
    kind = max(kind, 1.0);
    if (trans > 0.0 || (flags & DRIVEN_GLASS) != 0u) {
      if (opaque || rough_glass(m)) { return vec4f(0.0); }
      if (solid_stops && !thin) { return vec4f(0.0, 0.0, 0.0, 2.0); }
      let ci = abs(dot(s.ns, d));
      t = vec3f(trans * (1.0 - fresnel(ci, 1.0 / m.pbr.w)));
      if (RICH && m.film.x > 0.0) { t *= film_share(m.film.xy, 0.0, ci, 1.0 / m.pbr.w, true); }
      if (thin || s.front) {
        t *= m.base.rgb;
        if (LOBES) { t *= mix(vec3f(1.0), coat_dye(m.dye.rgb, 2.0 * coat_long(ci, m.dye.w)), m.coat.x); }
      }
      if (!thin) {
        kind = 2.0;
        if (!s.front && (flags & SOLID) != 0u) {
          t *= pow(max(m.attenuation.rgb, vec3f(1e-4)), vec3f(h.t / m.attenuation.w));
        }
      }
    }
    tr *= (1.0 - m.base.a) + m.base.a * t;
    if (max(tr.x, max(tr.y, tr.z)) < 1e-4) { return vec4f(0.0); }
    let eps = 1e-4 * max(1.0, max(abs(s.p.x), max(abs(s.p.y), abs(s.p.z))));
    p = s.p + d * eps;
    left -= h.t + eps;
    if (left <= 0.0) { return vec4f(tr, kind); }
  }
  return vec4f(0.0);
}

// Draws before the last upward one is kept: a map whose light grazes the
// plane rarely passes the cosine coin.
const GROUND_TRIES = 256u;
// From this share of the half side out the shadow fades to none, so a low
// light's shadow, longer than the square, ends without a seam.
const GROUND_FADE = 0.75;
// 0 when the light a sample picks by its share of the irradiance on the
// ground is blocked from q, else 1: an open ground is exactly the background
// and the mean is the share of the light the scene takes from it. Emitters
// are left out, their irradiance on the plane has no closed form.
fn ground_lit(q: vec3f) -> f32 {
  var total = u.ground1.y + u.ground1.z;
  for (var k = 0u; k < u.n_lights.x; k++) {
    total += lum(u.lights[k].color.rgb) * max(u.lights[k].dir.z, 0.0);
  }
  for (var k = 0u; k < u.lamp_n.x; k++) { total += lamp_up(lamp(k), q); }
  var r = rnd() * total;
  var l = vec3f(0.0);
  var picked = false;
  var tl = 1e30;
  for (var k = 0u; k < u.n_lights.x; k++) {
    let w = lum(u.lights[k].color.rgb) * max(u.lights[k].dir.z, 0.0);
    if (!picked && w > 0.0 && r < w) {
      l = in_disc(u.lights[k]);
      picked = true;
    }
    r -= w;
  }
  for (var k = 0u; k < u.lamp_n.x; k++) {
    let w = lamp_up(lamp(k), q);
    if (!picked && w > 0.0 && r < w) {
      let s = sample_lamp(k, q);
      if (s.t <= 0.0) { return 1.0; }
      l = s.l;
      tl = s.t;
      picked = true;
    }
    r -= w;
  }
  if (!picked) {
    let by_map = r < u.ground1.y || u.ground1.z <= 0.0;
    if (by_map && u.ground1.y <= 0.0) { return 1.0; }
    // The gradient is linear in z, so its brightest upward radiance is at the zenith or the horizon.
    let top = max(lum(env(vec3f(0.0, 0.0, 1.0))), lum(env(vec3f(1.0, 0.0, 0.0))));
    // By the map's pdf kept with chance l.z, or by the cosine kept by the
    // gradient's radiance: either way by radiance times the cosine.
    for (var i = 0u; i < GROUND_TRIES; i++) {
      var e: vec3f;
      var keep: f32;
      if (by_map) {
        e = sample_env();
        keep = e.z;
      } else {
        let phi = 2.0 * PI * rnd();
        let s2 = rnd();
        let sr = sqrt(s2);
        e = vec3f(sr * cos(phi), sr * sin(phi), sqrt(1.0 - s2));
        keep = lum(env(e)) / top;
      }
      if (e.z > 0.0) {
        l = e;
        picked = true;
      }
      if (rnd() < keep) { break; }
    }
  }
  if (!picked || l.z <= 0.0) { return 1.0; }
  let eps = 1e-4 * max(1.0, max(abs(q.x), max(abs(q.y), abs(q.z))));
  return shadow(q + vec3f(0.0, 0.0, eps), l, tl, false, true).x;
}
// One light picked by power and a direction inside its disc. e is radiance
// over pdf; pdf is 0 for a delta light, which no bounce can find.
fn sample_light() -> LightSample {
  var r = rnd();
  var k = 0u;
  loop {
    if (k + 1u >= u.n_lights.x || r < u.lights[k].color.w) { break; }
    r -= u.lights[k].color.w;
    k++;
  }
  let li = u.lights[k];
  if (li.dir.w <= 0.0) { return LightSample(li.dir.xyz, 0.0, li.color.rgb / li.color.w, 1e30); }
  let l = in_disc(li);
  let c = discs(l);
  if (c.w <= 0.0) { return LightSample(l, 0.0, vec3f(0.0), 1e30); }
  return LightSample(l, c.w, c.rgb / c.w, 1e30);
}
// rgb the radiance of the discs and the map along d, w the pdf a light sample
// picks d with, the map picked with env_chance.
fn light_along(d: vec3f) -> vec4f {
  let lc = discs(d);
  if (!env_on()) { return lc; }
  let pe = env_chance();
  return vec4f(env_light(d) + lc.rgb, pe * env_pdf(d) + (1.0 - pe) * lc.w);
}
// The pdf of the light samples' picks from the discs and the map.
fn sky_pdf(d: vec3f) -> f32 {
  return n_samples() * light_along(d).w * (1.0 - em_chance()) * (1.0 - lamp_chance());
}
fn em_chance() -> f32 { return bitcast<f32>(u.emit.z); }
// Light samples per bounce: two with emitters, where half of a closed
// emitter's area faces away and its samples are lost to its own shadow.
fn n_samples() -> f32 { return select(1.0, 2.0, u.emit.y > 0u); }
fn o2w(it: Inst, p: vec3f) -> vec3f {
  return vec3f(dot(it.o2w0, vec4f(p, 1.0)), dot(it.o2w1, vec4f(p, 1.0)), dot(it.o2w2, vec4f(p, 1.0)));
}
fn w2o(it: Inst, p: vec3f) -> vec3f {
  return vec3f(dot(it.w2o0, vec4f(p, 1.0)), dot(it.w2o1, vec4f(p, 1.0)), dot(it.w2o2, vec4f(p, 1.0)));
}
// The material whose graph program graph.wgsl reads, its rows packed twelve to a Mat after the materials.
var<private> g_base: u32;
// The body the graph runs on, for camera_foot.wgsl.
var<private> g_it: Inst;
fn graph_op(i: u32) -> vec4f {
  let k = g_base + i / 12u;
  switch i % 12u {
    case 0u: { return mats[k].base; }
    case 1u: { return mats[k].emission; }
    case 2u: { return mats[k].pbr; }
    case 3u: { return mats[k].attenuation; }
    case 4u: { return mats[k].coat; }
    case 5u: { return mats[k].specular; }
    case 6u: { return mats[k].sheen; }
    case 7u: { return mats[k].sss; }
    case 8u: { return mats[k].film; }
    case 9u: { return mats[k].graph; }
    case 10u: { return mats[k].lobes; }
    default: { return mats[k].dye; }
  }
}
fn graph_edge(i: u32) -> vec4f { return pos[i]; }
// The graph of the material a ray along `d` met, its normal in the world.
fn graph_hit(m: Mat, it: Inst, sf: Surf, d: vec3f, ib: u32, bary: vec2f) -> GraphOut {
  g_base = bitcast<u32>(m.graph.x);
  g_it = it;
  let q = w2o(it, sf.p) + sf.low;
  let ns = sf.ns;
  let qn = normalize(ns.x * it.o2w0.xyz + ns.y * it.o2w1.xyz + ns.z * it.o2w2.xyz);
  let qv = -normalize(vec3f(dot(it.w2o0.xyz, d), dot(it.w2o1.xyz, d), dot(it.w2o2.xyz, d)));
  if (G_EDGES && m.graph.z + m.graph.w > 0.0) { graph_wear(q, qn, u32(m.graph.y) - 1u, m.graph.zw); }
  graph_carried(it, ib, bary);
  var go = graph_surface(q, qn, qv);
  let gn = normalize(go.normal.x * it.w2o0.xyz + go.normal.y * it.w2o1.xyz + go.normal.z * it.w2o2.xyz);
  go.normal = vec4f(select(ns, gn, dot(gn, sf.ng) > 0.0), 1.0);
  return go;
}
fn tri_mat(it: Inst, tri: u32) -> Mat {
  var slot = slots[it.base.w + tri] & 0xffffu;
  if (slot >= it.extra.y) { slot = 0u; }
  return mats[it.base.z + slot];
}
// The surface a camera sample landed on as an integer below 2^24, exact in an f32: the body and the face upload.rs
// packs above the slot, then bit 0 for glass and bit 1 for an emitter. 0 is the backdrop, 1 the ground.
fn surface_id(inst: u32, tri: u32, m: Mat) -> f32 {
  let it = insts[inst];
  var h = (inst + 1u) * 0x9E3779B1u ^ (slots[it.base.w + tri] >> 16u) * 0x85EBCA77u;
  h ^= h >> 15u;
  h *= 0x2C1B3C6Du;
  h ^= h >> 12u;
  let glass = m.pbr.z * (1.0 - m.pbr.x) > 0.5;
  let emits = lum(m.emission.rgb) > 0.0;
  return f32(0x800000u | (h & 0x7ffffcu) | select(0u, 1u, glass) | select(0u, 2u, emits));
}
// The denoise guides as means over the pixel's samples, so they blur across an edge as the colour does: albedo and
// depth (0 for a miss), normal and the share that hit, then the first sample's id, the first other id, the share on
// the first id and the mean squared luminance. `taken` is the samples before this one. A negative id says the sample
// was reflected off clear glass, whose own guides only stand in until a sample got through, share -1 as long.
fn write_guides(pix: u32, a: vec4f, n: vec4f, id: f32, l: f32, taken: f32) {
  let i = pix * 3u;
  let l2 = min(l * l, 1e30);
  let k = 1.0 / (taken + 1.0);
  if (taken < 0.5 || (id >= 0.0 && aov[i + 2u].z < 0.0)) {
    aov[i] = a;
    aov[i + 1u] = n;
    aov[i + 2u] = vec4f(abs(id), abs(id), select(1.0, -1.0, id < 0.0), mix(aov[i + 2u].w, l2, k));
    return;
  }
  if (id < 0.0) {
    aov[i + 2u].w += (l2 - aov[i + 2u].w) * k;
    return;
  }
  aov[i] += (a - aov[i]) * k;
  aov[i + 1u] += (n - aov[i + 1u]) * k;
  var g = aov[i + 2u];
  if (id != g.x && g.y == g.x) { g.y = id; }
  g.z += (select(0.0, 1.0, id == g.x) - g.z) * k;
  g.w += (l2 - g.w) * k;
  aov[i + 2u] = g;
}
// After the guides, per 8 x 8 tile and sample parity: the mean luminance noise per sample over the tile's pixels as
// a share of their exposed luminance, the variance of their mean over one sample's, and the samples the tile took.
// A pass reads its sample's parity and writes the other, so no tile reads what another writes in the same pass.
const ADAPTIVE_FLOOR = 0.125;
fn tiles_wide() -> u32 { return (u.w + 7u) / 8u; }
fn tile_slot(parity: u32, t: u32) -> u32 {
  return u.w * u.h * 3u + (parity & 1u) * tiles_wide() * ((u.h + 7u) / 8u) + t;
}
fn pixel_noise(j: u32) -> f32 {
  let a = accum[j];
  let m = lum(a.rgb) / max(a.w, 1.0);
  // The squared mean is over the samples taken, the mean is weighted by chance, so on a thinned tile they can
  // disagree either way and the disagreement counts as noise.
  let sigma = sqrt(abs(aov[j * 3u + 2u].w - m * m)) * u.tone.x / (max(m, 0.0) * u.tone.x + 0.02);
  return min(sigma, 1e9);
}
// Adaptive sampling: a tile takes this sample with a chance of the noisiest of the tiles around it over clamps.w,
// ADAPTIVE_FLOOR once its mean is within the clamps.y target, all from earlier samples. Never under 1 / (samples + 1),
// so the gain below stays at most 1 and the mean never leaves its samples' range.
fn tile_chance(tx: u32, ty: u32, cur: vec4f) -> f32 {
  if (u.clamps.y <= 0.0 || f32(u.sample) < max(u.clamps.z, 1.0)) { return 1.0; }
  let tw = i32(tiles_wide());
  let th = i32((u.h + 7u) / 8u);
  var worst = 0.0;
  for (var dy = -1; dy <= 1; dy++) {
    for (var dx = -1; dx <= 1; dx++) {
      let q = vec2i(i32(tx) + dx, i32(ty) + dy);
      if (q.x < 0 || q.y < 0 || q.x >= tw || q.y >= th) { continue; }
      worst = max(worst, aov[tile_slot(u.sample, u32(q.y * tw + q.x))].x);
    }
  }
  let chance = select(clamp(worst / u.clamps.w, ADAPTIVE_FLOOR, 1.0), ADAPTIVE_FLOOR, worst * sqrt(cur.y) < u.clamps.y);
  // No taken sample moves the mean by more than a quarter of the way.
  return max(chance, 4.0 / f32(u.sample + 1u));
}
// The solid angle pdf a light sample picks an emitter point t away with,
// seen at cosine c to its face: its area pdf is its luminance over the
// table's power, the triangle picked by area times luminance.
fn em_pdf(glow: vec3f, t: f32, c: f32) -> f32 {
  return em_chance() * lum(glow) / bitcast<f32>(u.emit.w) * t * t / max(c, 1e-8);
}
// A point on an emitting triangle picked by power, seen from p.
fn sample_emitter(p: vec3f) -> LightSample {
  let r = rnd() * f32(u.emit.y);
  let k = min(u32(r), u.emit.y - 1u);
  var e = lights[u.emit.x + k];
  if (fract(r) >= e.x) { e = lights[u.emit.x + bitcast<u32>(e.y)]; }
  let it = insts[bitcast<u32>(e.z)];
  let tri = bitcast<u32>(e.w);
  let ib = it.base.y + tri * 3u;
  let a = o2w(it, pos[it.base.x + idx[ib]].xyz);
  let e1 = o2w(it, pos[it.base.x + idx[ib + 1u]].xyz) - a;
  let e2 = o2w(it, pos[it.base.x + idx[ib + 2u]].xyz) - a;
  let su = sqrt(rnd());
  let v = rnd() * su;
  let bary = vec2f(1.0 - su, v);
  let q = a + e1 * bary.x + e2 * bary.y;
  let dv = q - p;
  let t = length(dv);
  let l = dv / max(t, 1e-20);
  let n = cross(e1, e2);
  let m = tri_mat(it, tri);
  let pdf = em_pdf(m.emission.rgb, t, abs(dot(n, l)) / max(length(n), 1e-20));
  if (t <= 0.0 || !(pdf > 0.0) || pdf > 1e30) { return LightSample(l, 1.0, vec3f(0.0), 0.0); }
  let nq = n / max(length(n), 1e-20);
  let glow = graph_light(m, it, q, select(nq, -nq, dot(nq, l) > 0.0), -l, ib, bary);
  return LightSample(l, pdf, glow / pdf, t * (1.0 - 1e-3));
}
// The part of the last sample_lights' e from the discs and the lamps, the lights the photon pass covers.
var<private> lit_photon: vec3f;
// It came from the discs or the map, which lie past the ground.
var<private> lit_sky: bool;
// It came from a lamp kept out of reflections.
var<private> lit_unreflected: bool;
fn sample_lights(p: vec3f) -> LightSample {
  lit_photon = vec3f(0.0);
  lit_sky = false;
  lit_unreflected = false;
  let pm = em_chance();
  if (pm > 0.0 && rnd() < pm) { return sample_emitter(p); }
  let pl = lamp_chance();
  if (pl > 0.0 && rnd() < pl) {
    let q = pick_lamp(p);
    if (!(q.chance > 0.0)) { return LightSample(vec3f(0.0), 1.0, vec3f(0.0), 0.0); }
    let s = sample_lamp(q.k, p);
    let pick = (1.0 - pm) * pl * q.chance;
    lit_photon = s.e / pick;
    lit_unreflected = unreflected(q.k);
    return LightSample(s.l, s.pdf * pick, s.e / pick, s.t);
  }
  lit_sky = true;
  let pe = select(0.0, env_chance(), env_on());
  var l: vec3f;
  if (rnd() < pe) {
    l = sample_env();
  } else {
    let s = sample_light();
    if (s.pdf <= 0.0) {
      lit_photon = s.e / ((1.0 - pe) * (1.0 - pm) * (1.0 - pl));
      return LightSample(s.l, 0.0, lit_photon, 1e30);
    }
    l = s.l;
  }
  let c = light_along(l);
  if (c.w <= 0.0) { return LightSample(l, 0.0, vec3f(0.0), 1e30); }
  let pdf = c.w * (1.0 - pm) * (1.0 - pl);
  lit_photon = discs(l).rgb / pdf;
  return LightSample(l, pdf, c.rgb / pdf, 1e30);
}

fn lights_on() -> bool {
  return u.n_lights.x > 0u || (env_on() && env_chance() > 0.0) || u.emit.y > 0u || u.lamp_n.x > 0u;
}
fn map_seen() -> bool { return env_on() && !(u.background.w > 0.0 && u.n_lights.w == 0u); }
// The map as a ray the camera sees through glass finds it, none where such a ray sees the plain background. `fan` as
// in shade.
fn seen_map(d: vec3f, fan: vec3f) -> vec3f {
  if (!map_seen()) { return vec3f(0.0); }
  return env_view(normalize(d + fan));
}
// Where the ground may shade what such a ray finds, bounces alone find it.
fn under_ground(d: vec3f) -> bool { return u.ground1.x > 0.0 && d.z < 0.0; }

// Light found through glass after an opaque scatter that a light sample or the photons already gave: through smooth
// glass only by transmission the light sample passes it (x, all but the discs and the lamps), and the photons take the
// discs and lamps past solid glass the diffuse lobe sees (y, those). What a surface that is no glass lets past goes to
// the light sample of any scatter.
fn through_glass(chain: u32, unshadowed: bool, soft: bool, gathered: bool, via_diffuse: bool) -> vec2<bool> {
  if (chain == 0u || ((u.flags >> 1u) & 3u) == EST_BSDF) { return vec2<bool>(false, false); }
  let past = soft || (chain & CH_T) == 0u;
  let np = (chain & (CH_T | CH_A)) != 0u && (chain & CH_R) == 0u && (unshadowed || (past && (chain & CH_X) == 0u));
  return vec2<bool>(np, select(np, via_diffuse, (chain & CH_S) != 0u && gathered));
}

// A lamp kept out of reflections still shows through glass, to the camera and to a diffuse bounce.
fn lamps_seen(chain: u32, seen: bool, via_diffuse: bool) -> bool {
  return chain != 0u && (chain & CH_R) == 0u && (seen || via_diffuse);
}

// Light samples at rough glass, and thin films. A scene without either runs a kernel that has none of their code,
// whose registers slow every ray by a tenth and more.
const RICH = true;
// Sheen, stretched highlights, chalk, dyed coats and scattering that leans one way, left out for the same reason.
const LOBES = true;
// The lines of a print, print.wgsl.
const PRINTED = true;
// print.wgsl's `foot` where a ray that has gone `far` along `d` meets a surface facing `n`.
fn print_foot(d: vec3f, n: vec3f, far: f32) -> vec3f {
  let px = 2.0 * length(u.right.xyz) / f32(u.w) * select(far, 1.0, u.tone.y > 0.0);
  // Level and upright, as the picture's own axes are, so lines along Z keep all the pixels they have.
  let level = select(vec2f(d.y, -d.x) / max(length(d.xy), 1e-6), vec2f(1.0, 0.0), length(d.xy) < 1e-4);
  let x = vec3f(level, 0.0);
  let y = cross(x, d);
  let c = dot(d, n);
  let k = 1.0 / select(min(c, -0.02), max(c, 0.02), c > 0.0);
  let a = x - d * (dot(x, n) * k);
  let b = y - d * (dot(y, n) * k);
  return px * (abs(vec3f(a.z, a.x + a.y, a.x - a.y)) + abs(vec3f(b.z, b.x + b.y, b.x - b.y)));
}
// The lobe a path takes at glass: its coat's reflection, else the interface's two ways. eta is the index on the
// path's side over the far one's for each of the path's hues, share the chance the path had by each hue over the sum:
// a rough interface sends every hue every way, so one path carries them all (Wilkie et al. 2014). It goes by the first.
// `film` is the film's thickness and index, `gain` what it may add to the reflection, 0 for none.
struct Glass {
  film: vec2f, gain: f32,
  coated: bool, thin: bool, front: bool,
  a: f32, eta: vec4f, share: vec4f, tint: vec3f,
}
// The chance a path takes to reflect, near what a film reflects at its strongest.
fn glass_chance(c: f32, eta: f32, gain: f32) -> f32 { return 1.0 - (1.0 - fresnel(c, eta)) * (1.0 - gain); }
fn film_gain(film: vec2f, ior: f32) -> f32 {
  if (film.x <= 0.0) { return 0.0; }
  let q = (film.y * film.y - ior) / (film.y * film.y + ior);
  return min(q * q, 0.5);
}
// What the film makes of the way a path took over the chance it had, c the cosine to the facet.
fn film_share(layer: vec2f, gain: f32, c: f32, eta: f32, across: bool) -> vec3f {
  let ior = max(eta, 1.0 / eta);
  var out = c;
  if (eta > 1.0) {
    let k = 1.0 - eta * eta * (1.0 - c * c);
    // All of it reflects, film or not.
    if (k <= 0.0) { return vec3f(1.0); }
    out = sqrt(k);
  }
  let q = (ior - 1.0) / (ior + 1.0);
  let r = film(out, layer.x, layer.y, vec3f(q * q));
  let p = glass_chance(c, eta, gain);
  return select(r / max(p, 1e-4), (1.0 - r) / max(1.0 - p, 1e-4), across);
}
fn glass_facet(g: Glass, eta: f32, n: vec3f, v: vec3f, l: vec3f, across: bool) -> vec3f {
  if (across && g.thin) { return normalize(v + l - 2.0 * dot(l, n) * n); }
  if (!across) { return normalize(v + l); }
  let h = eta * v + l;
  return h * inverseSqrt(max(dot(h, h), 1e-20)) * select(1.0, -1.0, dot(h, n) < 0.0);
}
fn glass_pdf(g: Glass, eta: f32, n: vec3f, v: vec3f, l: vec3f, nv: f32, across: bool) -> f32 {
  let h = glass_facet(g, eta, n, v, l, across);
  if (across && !g.thin) {
    let vh = dot(v, h);
    let lh = -dot(l, h);
    if (vh <= 0.0 || lh <= 0.0) { return 0.0; }
    let q = eta * vh - lh;
    return (1.0 - glass_chance(vh, eta, g.gain)) * g1(nv, g.a) * d_ggx(n, h, g.a) * vh * lh / max(nv * q * q, 1e-20);
  }
  let fr = glass_chance(dot(v, h), eta, g.gain);
  return select(select(fr, 1.0 - fr, across), 1.0, g.coated) * g1(nv, g.a) * d_ggx(n, h, g.a) / (4.0 * nv);
}
// The pdf l is sampled with by each hue times its share. The lobe times the cosine is the pdf times glass_weight.
fn glass_pdfs(g: Glass, n: vec3f, v: vec3f, l: vec3f, nv: f32, across: bool) -> vec4f {
  var r = vec4f(0.0);
  for (var k = 0u; k < 4u; k++) {
    if (g.share[k] <= 0.0) { continue; }
    let p = min(g.share[k] * glass_pdf(g, g.eta[k], n, v, l, nv, across), 1e30);
    // FXC rejects a vector component written through a runtime index.
    r += select(vec4f(0.0), vec4f(p), vec4u(k) == vec4u(0u, 1u, 2u, 3u));
  }
  return r;
}
fn glass_weight(g: Glass, n: vec3f, v: vec3f, l: vec3f, across: bool) -> vec3f {
  var w = select(vec3f(1.0), g.tint, across && (g.thin || g.front));
  var h = n;
  if (g.a >= 1e-3) {
    // What a facet hides of its neighbor's light leaves in the same lobe, else frosted glass swallows a third of it.
    if (g.coated) { w *= g1(abs(dot(n, l)), g.a); }
    h = glass_facet(g, g.eta.x, n, v, l, across);
  }
  if (g.film.x > 0.0) { w *= film_share(g.film, g.gain, max(dot(v, h), 0.0), g.eta.x, across); }
  return w;
}
// The ways a light sample takes: not into the glass, whose own far side stands before every light, nor where the
// shading and the true normal disagree.
fn glass_lit(g: Glass, ng: vec3f, n: vec3f, l: vec3f) -> bool {
  let across = dot(l, ng) < 0.0;
  return across == (dot(l, n) < 0.0) && !(across && g.coated) && (g.thin || across != g.front);
}
// How far a ray leaving glass along d looks for a body touching its face.
fn touch_reach(d: vec3f, ng: vec3f, eps: f32) -> f32 { return 3.0 * eps / max(abs(dot(d, ng)), 0.1); }

const NO_INST = 0xFFFFFFFFu;
// Where a body touches the glass a ray is in, rounding decides which of the two faces the ray meets. It has to be the
// glass's, which may mirror the ray.
fn leave_first(h: Hit, o: vec3f, d: vec3f, within: u32, mask: u32) -> Hit {
  if (!h.ok || within == NO_INST || h.inst == within) { return h; }
  let p = o + d * h.t;
  let own = trace_only(o, d, h.t + 1e-4 * max(1.0, max(abs(p.x), max(abs(p.y), abs(p.z)))), within, mask);
  if (own.ok) { return own; }
  return h;
}

struct Shade { col: vec3f, a: vec4f, n: vec4f, id: f32 }

// One path through the pixel at x, y, its first dimensions from sample n of the blue noise set.
fn shade(x: u32, y: u32, pix: u32, block: u32, n: u32) -> Shade {
  let run = u32(u.ground1.w) >> 1u;
  seed = pix * 9781u + u.sample * 6271u + 1u + select(0u, pcg(run), run != 0u);
  _ = rnd();
  blue_set(vec2u(x, y), n);
  let px = (f32(x) + rnd() * f32(block)) / f32(u.w) * 2.0 - 1.0;
  let py = 1.0 - (f32(y) + rnd() * f32(block)) / f32(u.h) * 2.0;
  var o = u.eye.xyz;
  var d = normalize(u.fwd.xyz + px * u.right.xyz + py * u.up.xyz);
  // The view plane, tone.z behind the eye so bodies behind it still show.
  let plane = u.eye.xyz - u.fwd.xyz * u.tone.z;
  // Ortho rays are parallel and would all see one texel, so the backdrop is looked up as a lens there would see it.
  let fan = (px * u.right.xyz + py * u.up.xyz) * u.up.w;
  if (u.tone.y > 0.0) {
    o = plane + px * u.right.xyz + py * u.up.xyz;
    d = u.fwd.xyz;
  } else if (u.eye.w > 0.0) {
    // Only here, so a pinhole draws the same random sequence as before.
    let focus = o + d * (u.fwd.w / dot(d, u.fwd.xyz));
    let r = u.eye.w * sqrt(rnd());
    let a = 2.0 * PI * rnd();
    o += r * (cos(a) * normalize(u.right.xyz) + sin(a) * normalize(u.up.xyz));
    d = normalize(focus - o);
  }
  graph_start();
  var thr = vec3f(1.0);
  var col = vec3f(0.0);
  // The path's places in the spectrum once glass dispersed it, below 0 before, and how much it has of each.
  var hues = vec4f(-1.0);
  var share = vec4f(1.0, 0.0, 0.0, 0.0);
  var tone = vec3f(1.0);
  let est = (u.flags >> 1u) & 3u;
  let clamp_on = est == 0u;
  // 0 from the camera, below 0 from a scatter with no light sample, else the
  // pdf of the bounce that sent the ray.
  var last_pdf = 0.0;
  // From the camera through specular transmission only, where a noLight glow shows.
  var seen = true;
  // A rough scatter into glass takes no light sample, so a light it finds by chance is held to the indirect clamp.
  var lone = false;
  // last_pdf is a rough scatter's off glass.
  var frosted = false;
  var n_diffuse = 0u;
  var n_glossy = 0u;
  var n_trans = 0u;
  var g_a = vec4f(0.0);
  var g_n = vec4f(0.0);
  var g_id = 0.0;
  // The denoise guides are of the first hit that is not clear glass, else what is behind a pane reads as noise.
  var guide = true;
  // Where a ray leaving glass started on the glass's side, the glass, and how far past its face to look: a body
  // touching the glass there is met first, else the ray, offset past the face, would start behind that body.
  var touch_o = vec3f(0.0);
  var touch_inst = 0u;
  var touch_t = 0.0;
  // The solid glass the ray is in.
  var within = NO_INST;
  var chain = 0u;
  // The last opaque scatter gathered the photons, so they hold its caustic.
  var gathered = false;
  // Its light samples pass smooth glass, which it does where the diffuse lobe dominates; else glass blocks them.
  var soft = false;
  // Its light samples skip the shadow test.
  var unshadowed = false;
  var via_diffuse = false;
  // How far the path has gone.
  var gone = 0.0;
  // Where the camera's own view went down through the ground, w 1 once it did.
  var crossed = vec4f(0.0);
  for (var b = 0u; b < u.bounces; b++) {
    let skip = through_glass(select(chain, 0u, seen), unshadowed, soft, gathered, via_diffuse);
    let skip_np = skip.x;
    let skip_p = skip.y;
    let mask = select(RAY_BOUNCE, RAY_CAMERA, b == 0u);
    var h: Hit;
    h.ok = false;
    // The analytic ground is met from the glass's side too, as a flush body would be.
    var go = o;
    if (touch_t > 0.0) {
      go = touch_o;
      h = trace_other(touch_o, d, touch_t, touch_inst, mask);
      if (h.ok) { o = touch_o; }
      touch_t = 0.0;
    }
    if (!h.ok) { h = leave_first(trace(o, d, 1e30, false, mask), o, d, within, mask); }
    // Lamps are not seen by the camera and block nothing.
    if (last_pdf != 0.0 && u.lamp_n.x > 0u && !skip_p) {
      let lc = lamps_along(o, d, select(1e30, h.t, h.ok), last_pdf, est, lamps_seen(chain, seen, via_diffuse));
      col += add(thr * lc, b >= 2u || lone, clamp_on, tone);
    }
    // Through glass the camera still sees what it sees around it: the ground, from above only, and the backdrop,
    // else a clear body looking down shows the lower sky instead of the floor beside it. last_pdf stays 0 past a
    // cutout, which is still the camera's own view.
    let view = last_pdf == 0.0 || seen;
    let gt = (u.ground0.z - go.z) / d.z;
    let gq = go + d * gt;
    let flush = 1e-4 * max(1.0, max(abs(gq.x), max(abs(gq.y), abs(gq.z))));
    if (view && u.ground1.x > 0.0 && d.z < 0.0 && gt > 0.0
      && all(abs(gq.xy - u.ground0.xy) <= vec2f(u.ground0.w)) && (!h.ok || gt < h.t + flush)) {
      crossed = vec4f(gq, 1.0);
    }
    // The ground shades only the backdrop: a body under it shows, and a clear one flush with it does not lose it.
    let on_ground = view && !h.ok && d.z < 0.0 && crossed.w > 0.0;
    if (!h.ok || on_ground) {
      if (view) {
        let bg = backdrop(normalize(d + fan));
        // Straight from the camera the backdrop is exact, through glass it is light like any other.
        let raw = last_pdf == 0.0;
        // The discs are not in the backdrop; seen in or through glass they are its highlights.
        var w = 1.0;
        if (last_pdf > 0.0 && !under_ground(d)) {
          if (est == EST_NEE) { w = 0.0; } else if (est != EST_BSDF) { w = mis(last_pdf, sky_pdf(d)); }
        }
        if (!raw && !on_ground) { col += add(thr * discs(d).rgb * w, b >= 2u || lone, clamp_on, tone); }
        if (on_ground) {
          let edge = max(abs(crossed.x - u.ground0.x), abs(crossed.y - u.ground0.y)) / u.ground0.w;
          // 1 - f (1 - lit) keeps an open plane exactly the background.
          let gc = thr * bg * (1.0 - (1.0 - smoothstep(GROUND_FADE, 1.0, edge)) * (1.0 - ground_lit(crossed.xyz)));
          col += select(add(gc, b >= 2u || lone, clamp_on, tone), gc, raw);
          if (guide) {
            g_a = vec4f(saturate(thr) * saturate(bg), dot(crossed.xyz - plane, u.fwd.xyz));
            if (b == 0u) { g_n = vec4f(0.0, 0.0, 1.0, 1.0); }
            g_id = select(abs(g_id), 1.0, b == 0u);
          }
          break;
        }
        col += select(add(thr * bg * select(1.0, w, map_seen()), b >= 2u || lone, clamp_on, tone), thr * bg, raw);
        // A sky brighter than white would outweigh the thin dark body that shares its pixel.
        if (guide) {
          g_a = vec4f(saturate(thr) * saturate(bg), g_a.w);
          g_id = abs(g_id);
        }
        break;
      }
      // The gradient has no light sample; a map is weighted like the discs.
      var c = select(env(d), vec3f(0.0), env_on());
      let lc = light_along(d);
      if (lc.w > 0.0) {
        var w = 1.0;
        if (last_pdf > 0.0) {
          if (est == EST_NEE) { w = 0.0; } else if (est != EST_BSDF) { w = mis(last_pdf, sky_pdf(d)); }
        }
        let dl = discs(d).rgb;
        c += (select(lc.rgb - dl, vec3f(0.0), skip_np) + select(dl, vec3f(0.0), skip_p)) * w;
      }
      col += add(thr * c, b >= 2u || lone, clamp_on, tone);
      break;
    }
    let it = insts[h.inst];
    if (b == 0u && (it.extra.z & INST_HOLDOUT) != 0u) {
      let bg = backdrop(normalize(d + fan));
      col += bg;
      g_a = vec4f(saturate(bg), 0.0);
      break;
    }
    let tri = h.prim;
    let ib = it.base.y + tri * 3u;
    let sf = surf(h, o, d);
    var ng = sf.ng;
    var ns = sf.ns;
    var p = sf.p;
    let front = sf.front;
    let eps = 1e-4 * max(1.0, max(abs(p.x), max(abs(p.y), abs(p.z))));
    var m = tri_mat(it, tri);
    // The light table holds the mean glow, so the weights go by it and not by what a graph gives this point.
    let mean_glow = m.emission.rgb;
    let flags = bitcast<u32>(m.emission.w);
    var albedo = tri_albedo(m, it, ib, h.bary);
    var metal = m.pbr.x;
    var roughness = m.pbr.y;
    // The way the coat faces.
    var cn = ns;
    graph_went(h.t);
    if (m.graph.y > 0.0) {
      let go = graph_hit(m, it, sf, d, ib, h.bary);
      albedo = mix(albedo, go.base.rgb, go.base.w);
      roughness = mix(roughness, go.rough.x, go.rough.y);
      metal = mix(metal, go.metal.x, go.metal.y);
      ns = go.normal.xyz;
      graph_mat(&m, albedo);
      if (LOBES) {
        let c = graph_coat(go.normal.xyz);
        let up = normalize(c.x * it.w2o0.xyz + c.y * it.w2o1.xyz + c.z * it.w2o2.xyz);
        cn = select(cn, up, dot(up, ng) > 0.0);
      }
    }
    if (PRINTED) {
      gone += h.t;
      if ((flags & PRINT_LINES) != 0u) {
        // print.wgsl takes the normal that points out.
        let turn = select(-1.0, 1.0, front);
        let lines = printed(u.print.xyz, p, sf.ns * turn, print_foot(d, ng, gone));
        albedo *= lines.cavity;
        let pn = lines.n * turn;
        ns = select(ns, pn, dot(pn, ng) > 0.0);
        cn = ns;
        if ((flags & PLASTIC) != 0u) {
          metal = 0.0;
          roughness = lines.rough;
        }
      }
    }
    // Light absorbed on the way through a solid, Beer's law from its colour at its distance.
    if (!front && (flags & SOLID) != 0u) {
      thr *= pow(max(m.attenuation.rgb, vec3f(1e-4)), vec3f(h.t / m.attenuation.w));
    }
    if (guide) {
      // Solid glass whose shape curves bends each ray its own way, and guides better than what lies behind it.
      let polished = m.pbr.z * (1.0 - metal) > 0.95 && roughness * roughness < 1e-3 && m.base.a >= 1.0;
      let clear = polished && ((flags & THIN) != 0u || !sf.bent);
      if (b == 0u || !clear) {
        g_a = vec4f(saturate(thr) * select(albedo, vec3f(1.0), polished), dot(p - plane, u.fwd.xyz));
        g_n = vec4f(ns, 1.0);
        g_id = f32(u32(surface_id(h.inst, tri, m)) ^ (u32(abs(g_id)) & 0x7ffffcu));
        if (clear) { g_id = -g_id; }
      }
      guide = clear;
    }
    if ((flags & NO_LIGHT) != 0u) {
      if (seen) { col += thr * tone * m.emission.rgb; }
    } else {
      var we = 1.0;
      if (last_pdf > 0.0 && (it.extra.z & 2u) != 0u && lum(mean_glow) > 0.0) {
        if (est == EST_NEE) { we = 0.0; } else if (est != EST_BSDF) { we = mis(last_pdf, n_samples() * em_pdf(mean_glow, h.t, abs(dot(ng, d)))); }
      }
      if (skip_np && (it.extra.z & 2u) != 0u) { we = 0.0; }
      col += add(thr * m.emission.rgb * we, b >= 2u, clamp_on, tone);
    }
    if (rnd() > m.base.a) {
      // shadow() passes this share too.
      if (m.pbr.z * (1.0 - m.pbr.x) > 0.0 || (flags & DRIVEN_GLASS) != 0u) {
        chain |= CH_T | select(0u, CH_S, (flags & SOLID) != 0u) | select(0u, CH_X, rough_glass(m));
      } else {
        chain |= CH_A;
      }
      // What it left out is found by the bounce alone.
      if (last_pdf > 0.0) { last_pdf = -1.0; }
      o = p + d * eps;
      continue;
    }
    var v = -d;
    var nv = max(dot(ns, v), 1e-4);
    let alpha = max(roughness * roughness, 1e-4);
    let trans = m.pbr.z * (1.0 - metal);
    let glass = rnd() < trans;
    let cf = select(0.04, coat_f0(m.dye.w), LOBES);
    let cv = select(nv, max(dot(cn, v), 1e-4), LOBES);
    var s: Bsdf;
    var gl: Glass;
    if (glass) {
      last_pdf = -1.0;
      n_trans++;
      if (n_trans > u.limits.z) { break; }
      chain |= select(0u, CH_S, (flags & SOLID) != 0u) | select(0u, CH_X, rough_glass(m));
      gl.front = front;
      gl.thin = (flags & THIN) != 0u;
      gl.coated = m.coat.x > 0.0 && rnd() < m.coat.x * schlick(vec3f(cf), 1.0, cv).x;
      gl.a = select(alpha, max(m.coat.y * m.coat.y, 1e-4), gl.coated);
      gl.tint = albedo;
      if (LOBES) { gl.tint *= mix(vec3f(1.0), coat_dye(m.dye.rgb, 2.0 * coat_long(cv, m.dye.w)), m.coat.x); }
      if (LOBES && gl.coated) {
        ns = cn;
        nv = cv;
      }
      var ior = vec4f(m.pbr.w);
      if (m.coat.z > 0.0 && !gl.coated) {
        if (hues.x < 0.0) {
          hues = hue_set(rnd());
          share = vec4f(0.25);
        }
        ior = hue_iors(m.pbr.w, m.coat.z, hues);
      }
      if (RICH && !gl.coated) {
        gl.film = m.film.xy;
        gl.gain = film_gain(gl.film, m.pbr.w);
      }
      gl.eta = select(ior, 1.0 / ior, front || gl.thin);
      gl.share = share;
    } else {
      s.f0 = mix(vec3f(0.04 * m.coat.w) * m.specular.rgb, albedo, metal);
      s.f90 = mix(m.coat.w, 1.0, metal);
      if (RICH && m.film.x > 0.0) {
        s.f0 = film_f0(film(nv, m.film.x, m.film.y, s.f0), nv) * s.f90;
      }
      let fv = schlick(s.f0, s.f90, nv);
      let sss = m.sss.x * (1.0 - metal);
      s.diffuse = albedo * (1.0 - metal) * (1.0 - fv) * (1.0 - m.sss.x);
      s.a = alpha;
      s.ps = mix(clamp(lum(fv), 0.05, 0.95), 1.0, metal);
      s.coat = m.coat.x;
      s.ca = max(m.coat.y * m.coat.y, 1e-4);
      s.pc = m.coat.x * schlick(vec3f(cf), 1.0, cv).x;
      s.base = 1.0 - s.pc;
      // The sheen's own reflectance, and what it and the coat's color leave of light that goes under the surface.
      var fuzz = 0.0;
      var under = vec3f(1.0);
      if (LOBES) {
        s.cf = cf;
        s.cn = cn;
        if (m.lobes.x > 0.0) {
          let up = normalize(vec3f(it.o2w0.z, it.o2w1.z, it.o2w2.z));
          let side = normalize(vec3f(it.o2w0.x, it.o2w1.x, it.o2w2.x));
          s.way = stretch_way(sf.ns, ns, up, side, m.lobes.y);
          s.ab = stretch_ab(alpha, m.lobes.x);
        }
        s.color = albedo;
        s.chalk = m.lobes.z;
        if (m.coat.x > 0.0 && any(m.dye.rgb != vec3f(1.0))) {
          s.dye = m.dye;
          s.cw = m.coat.x;
          s.dyed = coat_dye(m.dye.rgb, coat_long(cv, m.dye.w));
          under = dyed_out(s, 1.0);
        }
        let fuzzy = m.specular.w * select(m.sheen.rgb, 0.5 * (albedo + 1.0), (flags & SHEEN_OF_BASE) != 0u);
        if (any(fuzzy > vec3f(0.0))) {
          let e = sheen_albedo(nv, m.sheen.w);
          s.sheen = fuzzy / max(e, 1.0);
          s.se = sheen_exp(m.sheen.w);
          fuzz = lum(fuzzy) * min(e, 1.0);
          let keep = 1.0 - max(fuzzy.x, max(fuzzy.y, fuzzy.z)) * min(e, 1.0);
          s.base *= keep;
          s.coat *= keep;
          under *= keep;
        }
      }
      seen = false;
      frosted = false;
      chain = 0u;
      if (sss > 0.0) {
        // Under the surface with the chance of the light the specular lets in, else the layers above it.
        let p_sss = sss * (1.0 - lum(fv));
        if (rnd() < p_sss) {
          let r1 = rnd(); let r2 = 2.0 * PI * rnd();
          let sr = sqrt(r1);
          let into = onb(-ns, vec3f(sr * cos(r2), sr * sin(r2), sqrt(1.0 - r1)));
          let w = walk(p - ng * eps, into, albedo, m.sss.yzw, eps, m.lobes.w);
          if (LOBES) { thr *= under; }
          if (w.capped) {
            // The walk's own throughput keeps the fallback from adding light, bounded by the walk's albedo cap.
            thr *= clamp(albedo, vec3f(0.0), vec3f(0.999)) * w.thr * sss * (vec3f(1.0) - fv) / p_sss;
          } else {
            if (!w.ok) { break; }
            thr *= w.thr * sss * (vec3f(1.0) - fv) / p_sss;
            p = w.s.p;
            ng = w.s.ng;
            ns = w.s.ns;
          }
          v = ns;
          nv = 1.0;
          // It leaves through a white Lambertian surface, its colour already taken by the walk.
          s.f0 = vec3f(0.0);
          s.f90 = 0.0;
          s.diffuse = vec3f(1.0);
          s.ps = 0.0;
          s.coat = 0.0;
          s.pc = 0.0;
          s.base = 1.0;
          s.ab = vec2f(0.0);
          s.chalk = 0.0;
          s.cw = 0.0;
          s.sheen = vec3f(0.0);
          s.se = 0.0;
          fuzz = 0.0;
        } else {
          thr /= 1.0 - p_sss;
          s.ps = mix(clamp(lum(fv) / max(lum(fv) + lum(s.diffuse), 1e-4), 0.05, 0.95), 1.0, metal);
        }
      }
      if (LOBES && fuzz > 0.0) {
        // The cosine lobe finds the sheen, so it gets the sheen's share of the bounces.
        let share = fuzz / (fuzz + s.base * lum(s.diffuse + fv) + s.pc);
        s.ps *= 1.0 - share;
        s.pc *= 1.0 - share;
      }
      // Only the first diffuse scatter gathers: deeper ones add little to the caustic and cost as much.
      unshadowed = (it.extra.z & INST_NO_RECEIVE) != 0u;
      gathered = caustics_on() && n_diffuse == 0u && !unshadowed && any(s.diffuse > vec3f(0.0));
      soft = (1.0 - s.pc) * (1.0 - s.ps) >= 0.5;
    }
    if (lights_on() && est != EST_BSDF && (!glass || (RICH && gl.a >= 1e-3))) {
      let n = n_samples();
      let frost = RICH && glass;
      for (var k = 0.0; k < n; k += 1.0) {
        let ls = sample_lights(p);
        if (ls.t <= 0.0) { continue; }
        let across = dot(ls.l, ng) <= 0.0;
        if (across && !frost) { continue; }
        var f: vec4f;
        var lit = tone;
        if (frost) {
          if (!glass_lit(gl, ng, ns, ls.l)) { continue; }
          if (lit_unreflected && !(across && lamps_seen(chain | CH_T, seen, via_diffuse))) { continue; }
          let ps = glass_pdfs(gl, ns, v, ls.l, nv, across);
          let pdf = dot(ps, vec4f(1.0));
          f = vec4f(glass_weight(gl, ns, v, ls.l, across) * pdf, pdf);
          if (hues.x >= 0.0) { lit = hue_mix(hues, ps / max(pdf, 1e-30)); }
        } else {
          f = bsdf_eval(s, ns, v, ls.l, nv, select(1.0, 0.0, lit_unreflected));
        }
        if (!any(f.rgb > vec3f(0.0))) { continue; }
        let so = p + ng * select(eps, -eps, across);
        // A bounce ray stops at every body. Where this sample gets past one that a bounce cannot
        // (no shadow test here, or a body casting none), only the sample finds the light, at weight 1.
        let weigh = ls.pdf > 0.0 && est != EST_NEE && (frost || !lit_unreflected);
        var reach = weigh;
        var probe = 0u;
        var e = ls.e;
        if (frost) {
          // What a bounce this way would find, and past the same bodies.
          probe = RAY_BOUNCE;
          if (seen) {
            if (lit_sky) {
              if (under_ground(ls.l)) { continue; }
              if (ls.pdf > 0.0) { e = (discs(ls.l).rgb + seen_map(ls.l, fan)) / ls.pdf; }
            }
          } else {
            let skip = through_glass(chain | select(CH_R, CH_T, across), unshadowed, soft, gathered, via_diffuse);
            e = select(e - lit_photon, vec3f(0.0), skip.x) + select(lit_photon, vec3f(0.0), skip.y);
          }
          if (!any(e > vec3f(0.0))) { continue; }
          if (across && trace_other(p + ng * eps, ls.l, touch_reach(ls.l, ng, eps), h.inst, RAY_BOUNCE).ok) { continue; }
        } else if (unshadowed) {
          probe = select(0u, RAY_BOUNCE, weigh);
        } else {
          let stops = gathered && all(lit_photon == ls.e);
          let sh = shadow(so, ls.l, ls.t, stops, !soft);
          // Glass in the way: a bounce through it finds no light (skip_np, skip_p), so the sample takes it all.
          // The discs and the lamps past solid glass are the photons' caustic.
          if (sh.w > 1.5 && gathered) { e = max(e - lit_photon, vec3f(0.0)); }
          e *= sh.rgb;
          if (!any(e > vec3f(0.0))) { continue; }
          if (sh.w > 0.0) { reach = false; } else { probe = select(0u, RAY_NO_SHADOW, weigh); }
        }
        if (probe != 0u && trace(so, ls.l, ls.t, true, probe).ok) {
          if (frost) { continue; }
          reach = false;
        }
        var w = 1.0;
        if (reach) { w = mis(n * ls.pdf, f.w); }
        col += add(thr * f.rgb * e * (w / n), b >= 1u || (frost && lone), clamp_on, lit);
      }
    }
    guide = guide && glass;
    if (glass) {
      let rough = RICH && gl.a >= 1e-3;
      let hm = select(vndf(ns, v, gl.a), ns, !rough && !gl.coated);
      var across = false;
      if (gl.coated || rnd() < glass_chance(dot(v, hm), gl.eta.x, gl.gain)) {
        chain |= CH_R;
        guide = false;
        d = reflect(d, hm);
        if (gl.coated && dot(d, ng) <= 0.0) { break; }
        o = p + ng * eps;
      } else {
        across = true;
        if (gl.thin) {
          // Both faces of the sheet at once: the reflected direction mirrored through it, so it is not bent.
          let r = reflect(d, hm);
          d = r - 2.0 * dot(r, ns) * ns;
        } else {
          d = refract(d, hm, gl.eta.x);
          if (dot(d, d) < 1e-8) { d = reflect(-v, hm); across = false; }
        }
        chain |= select(CH_R, CH_T, across);
        guide = guide && across;
        o = p + ng * select(eps, -eps, across);
        if (across && !gl.thin) { within = select(NO_INST, h.inst, front); }
        if (across && (gl.thin || !front)) {
          touch_o = p + ng * eps;
          touch_inst = h.inst;
          touch_t = touch_reach(d, ng, eps);
        }
      }
      thr *= glass_weight(gl, ns, v, d, across);
      if (rough) {
        let ps = glass_pdfs(gl, ns, v, d, nv, across);
        let pdf = dot(ps, vec4f(1.0));
        if (pdf > 0.0) { share = ps / pdf; }
        if (pdf > 0.0 && lights_on() && glass_lit(gl, ng, ns, d)) { last_pdf = pdf; }
        frosted = last_pdf > 0.0;
        lone = lone || !frosted;
      } else {
        // Each hue leaves a smooth interface its own way.
        if (!gl.coated) { share = vec4f(1.0, 0.0, 0.0, 0.0); }
      }
      if (hues.x >= 0.0) { tone = hue_mix(hues, share); }
    } else {
      if (gathered) {
        var lc = thr * s.base * s.diffuse / PI * caustic_gather(p, ng);
        if (LOBES && s.cw > 0.0) { lc *= dyed_out(s, 1.0); }
        col += add(lc, b >= 1u || lone, clamp_on, tone);
      }
      var l: vec3f;
      var diffuse = false;
      if (rnd() < s.pc) {
        l = reflect(d, vndf(select(ns, cn, LOBES), v, s.ca));
      } else if (rnd() < s.ps) {
        if (LOBES && s.ab.x > 0.0) {
          l = reflect(d, vndf2(ns, s.way, v, s.ab));
        } else {
          l = reflect(d, vndf(ns, v, s.a));
        }
      } else {
        diffuse = true;
        let r1 = rnd(); let r2 = 2.0 * PI * rnd();
        let sr = sqrt(r1);
        l = onb(ns, vec3f(sr * cos(r2), sr * sin(r2), sqrt(1.0 - r1)));
      }
      if (dot(l, ng) <= 0.0) { break; }
      via_diffuse = diffuse;
      if (diffuse) { n_diffuse++; } else { n_glossy++; }
      if (n_diffuse > u.limits.x || n_glossy > u.limits.y) { break; }
      let f = bsdf_eval(s, ns, v, l, nv, 1.0);
      if (f.w <= 0.0) { break; }
      thr *= f.rgb / f.w;
      last_pdf = f.w;
      d = l;
      o = p + ng * eps;
    }
    if (b >= u.limits.w) {
      let q = clamp(max(thr.x, max(thr.y, thr.z)), 0.05, 0.95);
      if (rnd() > q) { break; }
      thr /= q;
    }
  }
  // A NaN or infinity would spread through the filter; the exponent test holds where the compiler folds x != x.
  if (any((bitcast<vec3u>(col) & vec3u(0x7f800000u)) == vec3u(0x7f800000u))) { col = vec3f(0.0); }
  return Shade(col, g_a, g_n, g_id);
}

// The tile's noise sum in fixed point, 64 pixels of NOISE_TOP fitting in 32 bits.
var<workgroup> tile_noise: atomic<u32>;
const NOISE_TOP = 64.0;
const NOISE_FIXED = 65536.0;

@compute @workgroup_size(8, 8)
fn main(
  @builtin(global_invocation_id) id: vec3u,
  @builtin(workgroup_id) wg: vec3u,
  @builtin(local_invocation_index) li: u32,
) {
  let block = u.flags >> 3u;
  let x = id.x * block;
  let y = id.y * block + u.row0;
  let inside = x < u.w && y < u.h && id.y < u.rows;
  let pix = y * u.w + x;
  // Bands start on a multiple of 8 rows, so a workgroup is one tile. Every pixel counts every pass and a tile that
  // takes the sample with chance p moves its mean by (sample - mean) / (p passes): unbiased, as p comes from
  // earlier samples only, and a skipped tile's whole workgroup traces nothing.
  let mapped = block == 1u && (u.flags & 1u) != 0u;
  let tx = wg.x;
  let ty = (u.row0 >> 3u) + wg.y;
  let t = ty * tiles_wide() + tx;
  var cur = vec4f(0.0, 1.0, f32(u.sample), 0.0);
  var chance = 1.0;
  var take = true;
  if (mapped) {
    cur = aov[tile_slot(u.sample, t)];
    chance = tile_chance(tx, ty, cur);
    take = chance >= 1.0 || f32(pcg(pcg(u.sample) ^ t) >> 8u) / 16777216.0 < chance;
  }
  // One call site, as the DX12 compiler inlines the whole path at each.
  var s: Shade;
  if (inside && take) { s = shade(x, y, pix, block, u32(cur.z)); }
  if (!mapped) {
    if (inside) {
      if (block == 1u) {
        accum[pix] += vec4f(s.col, 1.0);
      } else {
        for (var j = y; j < min(y + block, u.h); j++) {
          for (var i = x; i < min(x + block, u.w); i++) {
            accum[j * u.w + i] = vec4f(s.col, 1.0);
          }
        }
      }
    }
    return;
  }
  if (inside) {
    let a = accum[pix];
    let m = a.rgb / max(a.w, 1.0);
    var add = m;
    if (take) {
      write_guides(pix, s.a, s.n, s.id, lum(s.col), cur.z);
      add = select(m + (s.col - m) / chance, s.col, chance >= 1.0);
    }
    accum[pix] = vec4f(max(a.rgb + add, vec3f(0.0)), a.w + 1.0);
    atomicAdd(&tile_noise, u32(min(pixel_noise(pix), NOISE_TOP) * NOISE_FIXED));
  }
  workgroupBarrier();
  if (li == 0u) {
    var g = cur.y;
    if (take) {
      let gain = 1.0 / (chance * f32(u.sample + 1u));
      g = (1.0 - gain) * (1.0 - gain) * g + gain * gain;
    }
    let px = min(8u, u.w - tx * 8u) * min(8u, u.h - ty * 8u);
    let noise = f32(atomicLoad(&tile_noise)) / (NOISE_FIXED * f32(px));
    aov[tile_slot(u.sample + 1u, t)] = vec4f(noise, g, cur.z + select(0.0, 1.0, take), 0.0);
  }
}
