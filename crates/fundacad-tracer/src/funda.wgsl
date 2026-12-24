// The FundaCAD denoise (funda.rs): an a-trous filter over the colour demodulated by albedo, stopped by surface id,
// normal, depth and the luminance noise each pixel measured, after a firefly clamp. A pixel whose samples landed on
// more than one surface filters only with its own kind, by noise alone, and at a sharp edge is put back together at
// the end from clean neighbours of each surface by its coverage.

// y0 is the first row of the band a dispatch covers: a pass runs in bands so no single submit trips the GPU watchdog.
struct P {
  w: u32, h: u32, step: u32, samples: u32,
  sigma: f32, glass_raw: u32, firefly: f32, glass_normal: f32,
  y0: u32, pad0: u32, pad1: u32, pad2: u32,
}
@group(0) @binding(0) var<uniform> p: P;
// rgb exposed colour, mean squared luminance
@group(0) @binding(1) var<storage, read> col: array<vec4f>;
// albedo, view depth (0 for a miss)
@group(0) @binding(2) var<storage, read> g0: array<vec4f>;
// mean normal
@group(0) @binding(3) var<storage, read> g1: array<Px>;
// first id, first other id, share on the first id
@group(0) @binding(4) var<storage, read> g2: array<vec4f>;
// rgb, variance of the mean luminance as px packs it
@group(0) @binding(5) var<storage, read> src: array<Px>;
@group(0) @binding(6) var<storage, read_write> dst: array<Px>;

const MIN_ALBEDO = 0.02;
const ID_BACKDROP = 0.0;
const KERNEL = array<f32, 3>(0.375, 0.25, 0.0625);

fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }

// Bit 0 of a surface id marks glass and bit 1 an emitter; ids below 2^23 are the backdrop and the ground.
fn is_surface(id: f32) -> bool { return id >= 8388608.0; }
fn id_bits(id: f32) -> u32 { return u32(id) & 3u; }
fn plain(id: f32) -> bool { return !is_surface(id) || id_bits(id) != 0u; }

// What the colour is divided by: the albedo on an opaque surface, 1 on glass, an emitter and the backdrop.
fn demod(i: u32) -> vec3f {
  let id = g2[i].x;
  let a = g0[i].rgb;
  if (plain(id) || (a.r + a.g + a.b) / 3.0 <= MIN_ALBEDO) { return vec3f(1.0); }
  return max(a, vec3f(MIN_ALBEDO));
}

fn unit(n: vec3f) -> vec3f {
  let l = length(n);
  return select(vec3f(0.0), n / l, l > 1e-6);
}

fn pure(i: u32) -> bool { return g2[i].z >= 0.9999; }

fn depth_of(i: u32) -> f32 { return g0[i].w; }

// Whether j may feed i: a clean pixel takes only clean pixels of its surface; a shared pixel, as in a defocused or
// fine area, takes shared pixels and clean pixels of either of its surfaces.
fn feeds(i: u32, j: u32) -> bool {
  if (pure(i)) { return pure(j) && g2[j].x == g2[i].x; }
  return !pure(j) || g2[j].x == g2[i].x || g2[j].x == g2[i].y;
}

fn index(x: i32, y: i32) -> u32 { return u32(y) * p.w + u32(x); }
fn inside(x: i32, y: i32) -> bool { return x >= 0 && y >= 0 && x < i32(p.w) && y < i32(p.h); }

@compute @workgroup_size(8, 8)
fn prep(@builtin(global_invocation_id) band: vec3u) {
  let gid = vec3u(band.x, band.y + p.y0, 0u);
  if (gid.x >= p.w || gid.y >= p.h) { return; }
  let i = gid.y * p.w + gid.x;
  let c = col[i];
  let a = demod(i);
  let irr = c.rgb / a;
  let n = f32(max(p.samples, 1u));
  let l = luma(c.rgb);
  let la = max(luma(a), MIN_ALBEDO);
  var v = max(c.w - l * l, 0.0) / n / (la * la);
  // With few samples a pixel whose samples all missed the light reads as noise free and black, and nothing would be
  // mixed into it: the noise its surface measured around it stands in, fading out by 64 samples.
  let spatial = clamp((64.0 - n) / 60.0, 0.0, 1.0);
  if (spatial > 0.0) {
    var sv = 0.0;
    var k = 0.0;
    for (var dy = -3; dy <= 3; dy++) {
      for (var dx = -3; dx <= 3; dx++) {
        let x = i32(gid.x) + dx;
        let y = i32(gid.y) + dy;
        if (!inside(x, y)) { continue; }
        let j = index(x, y);
        if (!feeds(i, j)) { continue; }
        let q = col[j];
        let lq = luma(q.rgb);
        let aq = max(luma(demod(j)), MIN_ALBEDO);
        sv += max(q.w - lq * lq, 0.0) / n / (aq * aq);
        k += 1.0;
      }
    }
    v = max(v, spatial * sv / max(k, 1.0));
  }
  let id = g2[i].x;
  if (pure(i) && id == ID_BACKDROP) {
    dst[i] = px(vec4f(c.rgb, 0.0));
  } else {
    dst[i] = px(vec4f(irr, v));
  }
}

// A pixel far brighter than the clean pixels of its surface around it, with a noise to match, is a rare bright path
// the filter would smear into a blot: it is held down to what its neighbours allow. Below 4 samples the measured
// noise means little, so the spread of the neighbours stands in for it.
@compute @workgroup_size(8, 8)
fn firefly(@builtin(global_invocation_id) band: vec3u) {
  let gid = vec3u(band.x, band.y + p.y0, 0u);
  if (gid.x >= p.w || gid.y >= p.h) { return; }
  let i = gid.y * p.w + gid.x;
  let s = src_at(i);
  let id = g2[i].x;
  if (pure(i) && !is_surface(id)) {
    dst[i] = px(s);
    return;
  }
  var ls: array<f32, 24>;
  var vs: array<f32, 24>;
  var k = 0u;
  var sum = 0.0;
  var sum2 = 0.0;
  for (var dy = -2; dy <= 2; dy++) {
    for (var dx = -2; dx <= 2; dx++) {
      let x = i32(gid.x) + dx;
      let y = i32(gid.y) + dy;
      if ((dx == 0 && dy == 0) || !inside(x, y)) { continue; }
      let j = index(x, y);
      let q = src_at(j);
      if (!feeds(i, j)) { continue; }
      let l = luma(q.rgb);
      ls[k] = l;
      vs[k] = q.w;
      sum += l;
      sum2 += l * l;
      k++;
    }
  }
  var v = s.w;
  if (k < 4u) {
    dst[i] = px(s);
    return;
  }
  // Insertion sorts for the medians.
  for (var a = 1u; a < k; a++) {
    let x = ls[a];
    let y = vs[a];
    var b = a;
    while (b > 0u && ls[b - 1u] > x) { ls[b] = ls[b - 1u]; b--; }
    ls[b] = x;
    b = a;
    while (b > 0u && vs[b - 1u] > y) { vs[b] = vs[b - 1u]; b--; }
    vs[b] = y;
  }
  let med_l = ls[k / 2u];
  var med_v = vs[k / 2u];
  if (p.samples < 4u) {
    let m = sum / f32(k);
    med_v = max(sum2 / f32(k) - m * m, 0.0);
    v = med_v;
  }
  let l = luma(s.rgb);
  let top = max(med_l, sum / f32(k)) + p.firefly * sqrt(med_v) + 1e-4;
  if (p.firefly > 0.0 && l > top && (v > p.firefly * med_v || p.samples < 4u)) {
    dst[i] = px(vec4f(s.rgb * (top / l), med_v));
    return;
  }
  dst[i] = px(vec4f(s.rgb, v));
}

@compute @workgroup_size(8, 8)
fn atrous(@builtin(global_invocation_id) band: vec3u) {
  let gid = vec3u(band.x, band.y + p.y0, 0u);
  if (gid.x >= p.w || gid.y >= p.h) { return; }
  let i = gid.y * p.w + gid.x;
  let s = src_at(i);
  let id = g2[i].x;
  if (pure(i) && !is_surface(id) && id == ID_BACKDROP) {
    dst[i] = px(s);
    return;
  }
  if (p.glass_raw != 0u && is_surface(id) && (id_bits(id) & 1u) != 0u) {
    dst[i] = px(s);
    return;
  }
  let glass = is_surface(id) && (id_bits(id) & 1u) != 0u;
  let mixed = !pure(i);
  // The variance the luminance stop reads, blurred over the pixels that feed this one as noise estimates are noisy.
  var vp = 0.0;
  {
    var vw = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
      for (var dx = -1; dx <= 1; dx++) {
        let x = i32(gid.x) + dx;
        let y = i32(gid.y) + dy;
        if (!inside(x, y)) { continue; }
        let j = index(x, y);
        let q = src_at(j);
        if (!feeds(i, j)) { continue; }
        let k = KERNEL[abs(dx) + 1] * KERNEL[abs(dy) + 1];
        vp += q.w * k;
        vw += k;
      }
    }
    vp /= max(vw, 1e-8);
  }
  let lp = luma(s.rgb);
  let np = unit(vec3f(g1[i].xyz));
  let zp = depth_of(i);
  let stop_l = p.sigma * sqrt(vp) + 1e-6;
  let step = i32(p.step);
  var sum = vec3f(0.0);
  var ws = 0.0;
  var v = 0.0;
  for (var dy = -2; dy <= 2; dy++) {
    for (var dx = -2; dx <= 2; dx++) {
      let x = i32(gid.x) + dx * step;
      let y = i32(gid.y) + dy * step;
      if (!inside(x, y)) { continue; }
      let j = index(x, y);
      let q = src_at(j);
      if (!feeds(i, j)) { continue; }
      var w = KERNEL[abs(dx)] * KERNEL[abs(dy)];
      if (!mixed && (is_surface(id) || id != ID_BACKDROP)) {
        w *= pow(max(dot(np, unit(vec3f(g1[j].xyz))), 0.0), select(64.0, p.glass_normal, glass));
        let zq = depth_of(j);
        let reach = min(f32(step) * sqrt(f32(dx * dx + dy * dy)), 8.0);
        w *= exp(-abs(zp - zq) / (0.03 * min(zp, zq) * reach + 1e-4));
      }
      w *= exp(-abs(lp - luma(q.rgb)) / stop_l);
      sum += q.rgb * w;
      v += q.w * w * w;
      ws += w;
    }
  }
  if (ws <= 1e-8) {
    dst[i] = px(s);
    return;
  }
  dst[i] = px(vec4f(sum / ws, v / (ws * ws)));
}

// The final colour: a clean pixel its filtered light times its albedo, a pixel shared by surfaces the filtered
// colour of each surface nearby mixed by the share of samples on it.
fn clean_colour(j: u32) -> vec3f {
  return src_at(j).rgb * demod(j);
}

@compute @workgroup_size(8, 8)
fn compose(@builtin(global_invocation_id) band: vec3u) {
  let gid = vec3u(band.x, band.y + p.y0, 0u);
  if (gid.x >= p.w || gid.y >= p.h) { return; }
  let i = gid.y * p.w + gid.x;
  let g = g2[i];
  if (pure(i)) {
    dst[i] = px(vec4f(clean_colour(i), 1.0));
    return;
  }
  var a = vec3f(0.0);
  var wa = 0.0;
  var b = vec3f(0.0);
  var wb = 0.0;
  for (var dy = -3; dy <= 3; dy++) {
    for (var dx = -3; dx <= 3; dx++) {
      let x = i32(gid.x) + dx;
      let y = i32(gid.y) + dy;
      if (!inside(x, y)) { continue; }
      let j = index(x, y);
      if (!pure(j)) { continue; }
      let w = exp(-f32(dx * dx + dy * dy) / 2.0);
      let id = g2[j].x;
      if (id == g.x) {
        a += clean_colour(j) * w;
        wa += w;
      } else if (id == g.y) {
        b += clean_colour(j) * w;
        wb += w;
      }
    }
  }
  let raw = col[i].rgb;
  let s = g.z;
  let filtered = clean_colour(i);
  // The rebuild holds only where two surfaces explain the samples: more surfaces, as out of focus, miss the raw mean
  // by more than its noise and take the filtered colour instead.
  let n = f32(max(p.samples, 1u));
  let lr = luma(raw);
  let sd = sqrt(max(col[i].w - lr * lr, 0.0) / n);
  if (wa > 0.0 && wb > 0.0) {
    let r = s * a / wa + (1.0 - s) * b / wb;
    if (abs(luma(r) - lr) <= 3.0 * sd + 0.02 * max(lr, luma(r))) {
      dst[i] = px(vec4f(r, 1.0));
      return;
    }
  }
  dst[i] = px(vec4f(filtered, 1.0));
}
