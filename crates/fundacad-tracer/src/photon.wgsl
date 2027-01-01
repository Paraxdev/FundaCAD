// The caustic photon pass, after trace.wgsl, which gathers from it. PHOTON_BUCKETS PHOTON_SLOTS and PHOTON_REGIONS come from
// caustics.rs. Photons leave the discs and the lamps towards the solid glass bodies' bounding spheres, and only one
// that met solid glass is kept, at the first other surface it reaches. Each pass hashes them into a grid of cells two
// gather radii wide: a bucket counts every photon that lands in it and keeps the first PHOTON_SLOTS, the gather scales
// the kept ones up by the count.

// PHOTON_BUCKETS counts, then PHOTON_SLOTS photons of four words per bucket: position and rgb9e5 power, then
// PHOTON_REGIONS bits, hashed like the buckets, for the regions of REGION cells a side whose gathers can find any.
@group(0) @binding(14) var<storage, read_write> grid: array<atomic<u32>>;

const PHOTON_MAP = PHOTON_BUCKETS * (1u + PHOTON_SLOTS * 4u);
const REGION = 8;

fn caustics_on() -> bool { return u.caustic.x > 0.0; }
fn glass_in_scene() -> bool { return u.caustic.z > 0.0; }

fn cell_hash(c: vec3i) -> u32 {
  var h = (bitcast<u32>(c.x) * 0x8da6b343u) ^ (bitcast<u32>(c.y) * 0xd8163841u) ^ (bitcast<u32>(c.z) * 0xcb1ab31fu);
  h ^= h >> 16u;
  h *= 0x7feb352du;
  h ^= h >> 15u;
  return h;
}

fn cell_bucket(c: vec3i) -> u32 { return cell_hash(c) & (PHOTON_BUCKETS - 1u); }

fn region_bit(g: vec3i) -> vec2u {
  let h = cell_hash(g) & (PHOTON_REGIONS - 1u);
  return vec2u(PHOTON_MAP + (h >> 5u), 1u << (h & 31u));
}

// Nine bits per channel over a shared exponent, 2^-24 to 65000.
fn pack_rgbe(c0: vec3f) -> u32 {
  let c = clamp(c0, vec3f(0.0), vec3f(65000.0));
  let m = max(c.x, max(c.y, c.z));
  if (!(m > 1e-20)) { return 0u; }
  var e = max(-16.0, floor(log2(m))) + 16.0;
  var scale = exp2(e - 24.0);
  if (floor(m / scale + 0.5) >= 512.0) {
    e += 1.0;
    scale *= 2.0;
  }
  let q = min(vec3u(floor(c / scale + 0.5)), vec3u(511u));
  return q.x | (q.y << 9u) | (q.z << 18u) | (u32(e) << 27u);
}
fn unpack_rgbe(v: u32) -> vec3f {
  return vec3f(f32(v & 511u), f32((v >> 9u) & 511u), f32((v >> 18u) & 511u)) * exp2(f32(v >> 27u) - 24.0);
}

fn splat(p: vec3f, c: vec3f) {
  let cell = vec3i(floor(p / (2.0 * u.caustic.x)));
  // A gather reads the cells next to its own, so the photon marks the regions of those.
  let lo = vec3i(floor(vec3f(cell - vec3i(1)) / f32(REGION)));
  let hi = vec3i(floor(vec3f(cell + vec3i(1)) / f32(REGION)));
  for (var k = 0u; k < 8u; k++) {
    let g = lo + vec3i(i32(k & 1u), i32((k >> 1u) & 1u), i32(k >> 2u));
    if (any(g > hi)) { continue; }
    let r = region_bit(g);
    // Most photons land where others did, and a load spares them the contended atomic.
    if ((atomicLoad(&grid[r.x]) & r.y) == 0u) { atomicOr(&grid[r.x], r.y); }
  }
  let b = cell_bucket(cell);
  let k = atomicAdd(&grid[b], 1u);
  if (k >= PHOTON_SLOTS) { return; }
  let w = PHOTON_BUCKETS + (b * PHOTON_SLOTS + k) * 4u;
  atomicStore(&grid[w], bitcast<u32>(p.x));
  atomicStore(&grid[w + 1u], bitcast<u32>(p.y));
  atomicStore(&grid[w + 2u], bitcast<u32>(p.z));
  atomicStore(&grid[w + 3u], pack_rgbe(c));
}

// The photon irradiance at p on a face with normal n: the power of the photons within the gather radius, over the
// disc's area. A photon well off the face's plane is on another surface, such as the far side of a thin wall.
fn caustic_gather(p: vec3f, n: vec3f) -> vec3f {
  let r = u.caustic.x;
  let rb = region_bit(vec3i(floor(p / (2.0 * r * f32(REGION)))));
  if ((atomicLoad(&grid[rb.x]) & rb.y) == 0u) { return vec3f(0.0); }
  let base = vec3i(floor(p / (2.0 * r) - 0.5));
  var sum = vec3f(0.0);
  for (var k = 0u; k < 8u; k++) {
    let b = cell_bucket(base + vec3i(i32(k & 1u), i32((k >> 1u) & 1u), i32(k >> 2u)));
    let all = atomicLoad(&grid[b]);
    let kept = min(all, PHOTON_SLOTS);
    var cell = vec3f(0.0);
    for (var s = 0u; s < kept; s++) {
      let w = PHOTON_BUCKETS + (b * PHOTON_SLOTS + s) * 4u;
      let q = vec3f(
        bitcast<f32>(atomicLoad(&grid[w])),
        bitcast<f32>(atomicLoad(&grid[w + 1u])),
        bitcast<f32>(atomicLoad(&grid[w + 2u])),
      );
      let dv = q - p;
      if (dot(dv, dv) < r * r && abs(dot(dv, n)) < 0.25 * r) { cell += unpack_rgbe(atomicLoad(&grid[w + 3u])); }
    }
    if (kept > 0u) { sum += cell * (f32(all) / f32(kept)); }
  }
  return sum * u.caustic.y / (PI * r * r);
}

// power is the photon's flux over its pair's luminance flux, which caustic.y turns back into flux.
struct Photon { o: vec3f, d: vec3f, power: vec3f }

// A pair of a light and a target picked by its flux, then a ray from the light into the target's sphere.
fn emit_photon() -> Photon {
  var ph: Photon;
  ph.power = vec3f(0.0);
  let n = u.caustic_n.y;
  if (n == 0u) { return ph; }
  let r = rnd();
  // Per pair: its running chance, the light (a disc below 4, else 4 plus the lamp) and the target as bits, and its
  // luminance flux.
  var k = 0u;
  var last = n - 1u;
  while (k < last) {
    let mid = (k + last) / 2u;
    if (r < lights[u.lamp_at.w + mid].x) { last = mid; } else { k = mid + 1u; }
  }
  let pr = lights[u.lamp_at.w + k];
  let tg = u.targets[bitcast<u32>(pr.z)];
  let li = bitcast<u32>(pr.y);
  let c = tg.xyz;
  let rad = tg.w;
  var lp: Lamp;
  if (li >= 4u) { lp = lamp(li - 4u); }
  if (li < 4u || lamp_kind(lp) == 3u) {
    // Parallel light: through a disc square to it as wide as the sphere, from past the scene.
    var l: vec3f;
    var e: vec3f;
    if (li < 4u) {
      l = in_disc(u.lights[li]);
      e = u.lights[li].color.rgb;
    } else {
      l = sample_lamp(li - 4u, c).l;
      e = select(lp.c.rgb, lp.c.rgb * 2.0 * PI * lp.d.w, lp.d.w > 0.0);
    }
    let rr = rad * sqrt(rnd());
    let phi = 2.0 * PI * rnd();
    let far = select(10.0 * rad, scene_diag() + rad, scene_diag() > 0.0);
    ph.o = c + onb(l, vec3f(rr * cos(phi), rr * sin(phi), 0.0)) + l * far;
    ph.d = -l;
    ph.power = e * PI * rad * rad / pr.w;
    return ph;
  }
  let kind = lamp_kind(lp);
  var q = lp.a.xyz;
  if (kind == 2u) { q += (2.0 * rnd() - 1.0) * lp.d.xyz + (2.0 * rnd() - 1.0) * lp.e.xyz; }
  let dv = c - q;
  let dist = length(dv);
  var w: vec3f;
  var omega: f32;
  if (dist > rad) {
    let omc = sphere_omc(dist, rad);
    let z = 1.0 - rnd() * omc;
    let st = sqrt(max(1.0 - z * z, 0.0));
    let phi = 2.0 * PI * rnd();
    w = onb(dv / dist, vec3f(st * cos(phi), st * sin(phi), z));
    omega = 2.0 * PI * omc;
  } else {
    // A lamp inside the sphere, such as one in a glass shade, shines all round.
    let z = 1.0 - 2.0 * rnd();
    let st = sqrt(max(1.0 - z * z, 0.0));
    let phi = 2.0 * PI * rnd();
    w = vec3f(st * cos(phi), st * sin(phi), z);
    omega = 4.0 * PI;
  }
  var e: vec3f;
  if (kind == 2u) {
    e = lp.c.rgb * lamp_area(lp) * max(dot(w, lp.b.xyz), 0.0);
  } else {
    let br = lp.b.w;
    e = select(lp.c.rgb, lp.c.rgb * PI * br * br, br > 0.0) * spot(lp, -w);
    if (br > 0.0) {
      let rr = br * sqrt(rnd());
      let phi = 2.0 * PI * rnd();
      q += onb(w, vec3f(rr * cos(phi), rr * sin(phi), 0.0));
    }
  }
  ph.o = q;
  ph.d = w;
  ph.power = e * omega / pr.w;
  return ph;
}

const PHOTON_EVENTS = 32u;
// Off while no glass has a node graph, whose code slows every photon.
const PHOTON_GRAPHS = true;

@compute @workgroup_size(64)
fn photons(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= u.caustic_n.z) { return; }
  let run = u32(u.ground1.w) >> 1u;
  seed = (id.x * 2654435761u) ^ (u.sample * 2246822519u + 3266489917u) ^ select(0u, pcg(run), run != 0u);
  _ = rnd();
  let ph = emit_photon();
  var thr = ph.power;
  let start = max(thr.x, max(thr.y, thr.z));
  if (!(start > 0.0)) { return; }
  var o = ph.o;
  var d = ph.d;
  var bent = false;
  var hue = -1.0;
  var touch_o = vec3f(0.0);
  var touch_inst = 0u;
  var touch_t = 0.0;
  if (PHOTON_GRAPHS) { graph_start(); }
  var within = NO_INST;
  for (var b = 0u; b < PHOTON_EVENTS; b++) {
    // Past the glass a photon lands as a bounce ray would, on bodies casting no shadow too.
    let mask = select(RAY_SHADOW | RAY_GLASS, RAY_BOUNCE, bent);
    var h: Hit;
    h.ok = false;
    if (touch_t > 0.0) {
      h = trace_other(touch_o, d, touch_t, touch_inst, mask);
      if (h.ok) { o = touch_o; }
      touch_t = 0.0;
    }
    if (!h.ok) { h = leave_first(trace(o, d, 1e30, false, mask), o, d, within, mask); }
    if (!h.ok) { return; }
    let it = insts[h.inst];
    let sf = surf(h, o, d);
    let ng = sf.ng;
    var ns = sf.ns;
    let p = sf.p;
    let eps = 1e-4 * max(1.0, max(abs(p.x), max(abs(p.y), abs(p.z))));
    var m = tri_mat(it, h.prim);
    let flags = bitcast<u32>(m.emission.w);
    var painted = vec4f(0.0);
    if (PHOTON_GRAPHS) {
      graph_went(h.t);
      if (m.graph.y > 0.0 && (m.pbr.z > 0.0 || (flags & DRIVEN_GLASS) != 0u)) {
        let go = graph_hit(m, it, sf, d, it.base.y + h.prim * 3u, h.bary);
        painted = go.base;
        m.pbr.x = mix(m.pbr.x, go.metal.x, go.metal.y);
        m.pbr.y = mix(m.pbr.y, go.rough.x, go.rough.y);
        ns = go.normal.xyz;
        graph_mat(&m, painted.rgb);
      }
    }
    if (!sf.front && (flags & SOLID) != 0u) {
      thr *= pow(max(m.attenuation.rgb, vec3f(1e-4)), vec3f(h.t / m.attenuation.w));
    }
    let trans = m.pbr.z * (1.0 - m.pbr.x);
    if (rnd() > m.base.a) {
      // The light samples drop this share past solid glass too.
      if (trans > 0.0 && (flags & SOLID) != 0u) { bent = true; }
      o = p + d * eps;
      continue;
    }
    if (rnd() >= trans) {
      if (bent) { splat(p, thr); }
      return;
    }
    if ((flags & SOLID) != 0u) { bent = true; }
    let albedo = mix(tri_albedo(m, it, it.base.y + h.prim * 3u, h.bary), painted.rgb, painted.w);
    let v = -d;
    let nv = max(dot(ns, v), 1e-4);
    let alpha = max(m.pbr.y * m.pbr.y, 1e-4);
    if (m.coat.x > 0.0 && rnd() < m.coat.x * schlick(vec3f(0.04), 1.0, nv).x) {
      d = reflect(d, vndf(ns, v, max(m.coat.y * m.coat.y, 1e-4)));
      if (dot(d, ng) <= 0.0) { return; }
      thr *= g1(dot(ns, d), max(m.coat.y * m.coat.y, 1e-4));
      o = p + ng * eps;
      continue;
    }
    var ior = m.pbr.w;
    if (m.coat.z > 0.0) {
      if (hue < 0.0) {
        hue = rnd();
        thr *= hue_rgb(hue);
      }
      ior = hue_iors(ior, m.coat.z, vec4f(hue)).x;
    }
    let thin = (flags & THIN) != 0u;
    let eta = select(select(ior, 1.0 / ior, sf.front), 1.0 / ior, thin);
    let rough = alpha >= 1e-3;
    let hm = select(vndf(ns, v, alpha), ns, !rough);
    let gain = film_gain(m.film.xy, m.pbr.w);
    let ci = dot(v, hm);
    let reflects = rnd() < glass_chance(ci, eta, gain);
    if (m.film.x > 0.0) { thr *= film_share(m.film.xy, gain, ci, eta, !reflects); }
    if (reflects) {
      d = reflect(d, hm);
      o = p + ng * eps;
    } else if (thin) {
      let r = reflect(d, hm);
      d = r - 2.0 * dot(r, ns) * ns;
      o = p - ng * eps;
      thr *= albedo;
      touch_o = p + ng * eps;
      touch_inst = h.inst;
      touch_t = touch_reach(d, ng, eps);
    } else {
      d = refract(d, hm, eta);
      if (dot(d, d) < 1e-8) {
        d = reflect(-v, hm);
        o = p + ng * eps;
      } else {
        o = p - ng * eps;
        within = select(NO_INST, h.inst, sf.front);
        if (sf.front) { thr *= albedo; } else {
          touch_o = p + ng * eps;
          touch_inst = h.inst;
          touch_t = touch_reach(d, ng, eps);
        }
      }
    }
    if (rough) { thr *= g1(abs(dot(ns, d)), alpha); }
    if (b >= 4u) {
      let q = clamp(max(thr.x, max(thr.y, thr.z)) / start, 0.05, 1.0);
      if (rnd() > q) { return; }
      thr /= q;
    }
  }
}
