// The material graph's built patterns: tiles, checker, dots, wood, marble, cells, flakes and the random numbers, in both
// renderers and the node previews. Sizes are in mm. A pattern smaller than the sample it is seen through (g_foot)
// goes over into its mean.

// How much of a feature `size` mm across still shows, 1 all and 0 its mean only.
fn g_shown(size: f32) -> f32 {
  return 1.0 - smoothstep(0.4, 1.0, g_foot / max(size, 1e-4));
}
struct GTile { edge: f32, id: vec2f, area: f32 }
// How far inside a box of half size `h` rounded by `r` the point is.
fn g_inside(p: vec2f, h: vec2f, r: f32) -> f32 {
  let q = abs(p) - h + r;
  return r - length(max(q, vec2f(0.0))) - min(max(q.x, q.y), 0.0);
}
// The tile at `p`: how far it lies inside the tile's edge, the tile's number and the share of the face tiles cover.
// Shapes: 0 rows set off by `off`, 1 hexagons `w` across, 2 herringbone, 3 checker, 4 dots `h` across.
fn g_tile(p: vec2f, shape: u32, w: f32, h: f32, j: f32, off: f32, r: f32) -> GTile {
  var o: GTile;
  switch shape {
    case 1u: {
      let s = w + j;
      let step = vec2f(1.0, 1.7320508) * s;
      let a = p - step * floor(p / step + 0.5);
      let q = p - 0.5 * step;
      let b = q - step * floor(q / step + 0.5);
      let c = select(b, a, dot(a, a) < dot(b, b));
      let m = abs(c);
      o.edge = 0.5 * w - max(m.x, dot(m, vec2f(0.5, 0.8660254)));
      o.id = round((p - c) / (0.5 * step));
      o.area = w * w / (s * s);
    }
    case 2u: {
      let u = h + j;
      let n = max(round((w + j) / u), 1.0);
      let c = floor(p / u);
      let k = (c.x - c.y) - 2.0 * n * floor((c.x - c.y + 0.5) / (2.0 * n));
      let long = vec2f(n * u, u);
      if (k < n) {
        o.id = vec2f(c.x - k, c.y);
        o.edge = g_inside(p - o.id * u - 0.5 * long, 0.5 * (long - j), min(r, 0.5 * h));
      } else {
        o.id = vec2f(c.x, c.y - (2.0 * n - 1.0 - k));
        o.edge = g_inside(p - o.id * u - 0.5 * long.yx, 0.5 * (long.yx - j), min(r, 0.5 * h));
        o.id += vec2f(0.0, 4096.0);
      }
      o.area = (long.x - j) * (long.y - j) / (long.x * long.y);
    }
    case 4u: {
      let row = floor(p.y / w);
      let x = p.x / w - fract(row * off);
      o.id = vec2f(floor(x), row);
      o.edge = 0.5 * h - length((vec2f(fract(x), fract(p.y / w)) - 0.5) * w);
      o.area = min(0.785398 * h * h / (w * w), 1.0);
    }
    default: {
      let s = vec2f(w, h) + j;
      let row = floor(p.y / s.y);
      let x = p.x / s.x - fract(row * off);
      o.id = vec2f(floor(x), row);
      o.edge = g_inside((vec2f(fract(x), fract(p.y / s.y)) - 0.5) * s, 0.5 * vec2f(w, h), min(r, 0.5 * min(w, h)));
      o.area = w * h / (s.x * s.y);
    }
  }
  return o;
}
// The tiles on one plane: the rounded height, a random number for the tile and the joint. `k` is (width, height, joint,
// turn) and `s` (shape, rounded edge, side blend, offset of the rows).
fn g_laid(at: vec2f, k: vec4f, s: vec4f) -> vec3f {
  let d = g_dir(k.w);
  let p = vec2f(dot(at, d), at.y * d.x - at.x * d.y);
  let shape = u32(s.x);
  let w = max(k.x, 0.01);
  let foot = max(g_foot, 1e-4);
  if (shape == 3u) {
    // The part of the sample on either color along each axis, the sample held narrower than a square.
    let f = min(foot / w, 1.0);
    let q = p / w;
    let a = 2.0 * (abs(fract(0.5 * (q - 0.5 * f)) - 0.5) - abs(fract(0.5 * (q + 0.5 * f)) - 0.5)) / f;
    let v = 0.5 - 0.5 * a.x * a.y;
    return vec3f(mix(0.5, v, g_shown(w)), 0.5, 0.0);
  }
  let h = max(select(k.y, w, shape == 1u), 0.01);
  let j = max(k.z, 0.0);
  let t = g_tile(p, shape, w, h, j, s.w, max(s.y, 0.0));
  let shown = g_shown(min(w, h) + j);
  // A joint thinner than the sample never fills it. Dots have open ground between them instead of a joint.
  let most = select(min(j / foot, 1.0), 1.0, shape == 4u);
  let gap = min(clamp(0.5 - t.edge / foot, 0.0, 1.0), most);
  let rise = smoothstep(0.0, 1.0, clamp(t.edge / max(s.y, 1e-4), 0.0, 1.0));
  let high = select(1.0, mix(0.35, 1.0, rise), s.y > 1e-3) * (1.0 - gap);
  return vec3f(mix(t.area, high, shown), mix(0.5, g_rand(vec3f(t.id, 11.0)).x, shown), mix(1.0 - t.area, gap, shown));
}
// One side of the box the tiles are laid on from. Note: FXC fails on a loop over the sides ("no storage type for block
// output"), so g_tiles names all three.
fn g_tiles_side(p: vec3f, n: vec3f, i: u32, weight: f32, k: vec4f, s: vec4f) -> vec3f {
  if (weight <= 0.0) {
    return vec3f(0.0);
  }
  var at = vec2f(p.x, p.y / g_tilt());
  if (!g_flat) {
    at = g_side(p, i, dot(n, g_unit(i)) < 0.0).at;
  }
  return weight * g_laid(at, k, s);
}
// The tiles on from six sides, blended as the Picture node's box is.
fn g_tiles(p: vec3f, n: vec3f, k: vec4f, s: vec4f) -> vec4f {
  var w = abs(n) * vec3f(1.0, 1.0002, 1.0004);
  w = max(w - max(w.x, max(w.y, w.z)) + max(s.z, 1e-5), vec3f(0.0));
  if (g_flat) {
    w = vec3f(1.0, 0.0, 0.0);
  }
  w /= w.x + w.y + w.z;
  let sum = g_tiles_side(p, n, 0u, w.x, k, s) + g_tiles_side(p, n, 1u, w.y, k, s) + g_tiles_side(p, n, 2u, w.z, k, s);
  return vec4f(sum, 1.0);
}
// The random number of the nearest cell, or with `round` set how far its edge is, the corners rounded.
fn g_cell_more(p: vec3f, metric: u32, round: bool, shown: f32) -> f32 {
  let i = floor(p);
  var near = vec3f(0.0);
  var own = vec3f(0.0);
  var d1 = 8.0;
  var soft = 0.0;
  let passes = select(1u, 2u, round);
  for (var pass_no = 0u; pass_no < passes; pass_no++) {
    for (var c = 0u; c < 27u; c++) {
      let cell = i + vec3f(f32(c % 3u), f32((c / 3u) % 3u), f32(c / 9u)) - 1.0;
      let to = cell + g_rand(cell) - p;
      if (pass_no == 0u) {
        let e = abs(to);
        var d = length(to);
        if (metric == 1u) {
          d = e.x + e.y + e.z;
        } else if (metric == 2u) {
          d = max(e.x, max(e.y, e.z));
        }
        if (d < d1) {
          d1 = d;
          near = to;
          own = cell;
        }
      } else if (any(cell != own)) {
        let apart = to - near;
        soft += exp(-24.0 * dot(0.5 * (to + near), apart / max(length(apart), 1e-4)));
      }
    }
  }
  if (round) {
    return mix(0.23, clamp(-log(max(soft, 1e-30)) / 12.0, 0.0, 1.0), shown);
  }
  return mix(0.5, g_rand(own + 57.0).x, shown);
}
// Flat chips of uneven size lying over each other, each turned its own way. `k` is (size, share of the ground they
// cover, how far they turn, how uneven the sizes are + 2 to get a direction): the uppermost chip's own number, 0 between
// them, or the direction the surface faces there. Every layer is its own grid, turned against the others.
fn g_flakes(p: vec3f, n: vec3f, k: vec4f) -> vec4f {
  let size = max(k.x, 0.01);
  let facing = k.w > 1.5;
  let uneven = clamp(k.w - select(0.0, 2.0, facing), 0.0, 1.0);
  let cover = clamp(k.y, 0.0, 1.0);
  let there = min((1.0 - pow(1.0 - min(cover, 0.995), 0.125)) / 0.4, 1.0);
  let foot = max(g_foot / size, 1e-3);
  var open = 1.0;
  var number = 0.0;
  var tip = vec3f(0.0);
  for (var l = 0u; l < 8u && open > 0.01; l++) {
    let f = f32(l);
    let turn = vec4f(sin(f * 2.4) * 0.6, cos(f * 1.7) * 0.5, sin(f * 0.9 + 1.0) * 0.4, 1.0);
    let small = mix(1.0, 1.0 - f / 11.0, uneven);
    let q = g_spun(normalize(turn), p / size) / (1.6 * small) + f * 17.3;
    let cell = floor(q);
    let r = g_rand(cell + 91.0 + 7.0 * f);
    let s = g_rand(cell + 23.0 + 5.0 * f);
    let half = 0.5 * mix(1.0, 0.62 + 0.38 * s.z, uneven);
    let e = q - cell - 0.5 - (r - 0.5) * (1.0 - 2.0 * half);
    let across = normalize(s * 2.0 - 1.0 + 1e-3);
    let along = normalize(cross(across, vec3f(0.36, 0.48, 0.8)) + 1e-4);
    let edge = half - max(length(e), max(1.5 * abs(dot(e, across)), 1.2 * abs(dot(e, along))));
    let on = clamp(0.5 + edge * 1.6 * small / foot, 0.0, 1.0) * step(fract(r.x * 61.7), there);
    number += open * on * (0.05 + 0.95 * r.y);
    tip += open * on * (g_rand(cell + 41.0 + 3.0 * f) * 2.0 - 1.0);
    open *= 1.0 - on;
  }
  let shown = g_shown(size);
  if (!facing) {
    return vec4f(mix(0.5 * cover, number, shown));
  }
  tip *= k.z * shown;
  return vec4f(normalize(n + tip - n * min(dot(n, tip), 0.0)), 1.0);
}
// Wood rings around a line beside the part, `k` being (ring width, how far the rings wander, the fibers' strength,
// axis), and marble, whose veins are the lines a warped wave crosses, `k` being (scale, how far they wander, the veins'
// width, axis + 4). Real 3D, so a cut shows the grain go on. One noise call in the loop, see g_noise_d.
fn g_grown(p: vec3f, k: vec4f) -> f32 {
  let marble = k.w > 3.5;
  let axis = min(u32(k.w) % 4u, 2u);
  let size = max(k.x, 0.01);
  let up = dot(p, g_unit(axis)) / size;
  let q = select(p.yzx, select(p.zxy, p, axis == 2u), axis >= 1u) / size;
  let foot = g_foot / size;
  var sum = 0.0;
  var fiber = 0.0;
  let steps = select(4u, 6u, marble);
  for (var i = 0u; i < steps; i++) {
    let last = !marble && i == 3u;
    let f = exp2(f32(i));
    var at = vec3f(q.xy * 0.22, up * 0.03) * f;
    var fine = 1.0;
    if (marble) {
      at = p / size * f;
      fine = 1.0 - smoothstep(0.4, 1.0, foot * f);
    } else if (last) {
      at = vec3f(q.xy * 9.0, up * 0.35);
      fine = 1.0 - smoothstep(0.4, 1.0, foot * 9.0);
    }
    let v = g_noise(at + 7.7) * fine;
    if (last) {
      fiber = v;
    } else {
      sum += select(v, abs(v), marble) / f;
    }
  }
  if (marble) {
    let way = dot(p, vec3f(0.58, 0.31, 0.75)) / size * 0.5;
    let e = 1.0 / clamp(k.z, 0.02, 1.0);
    let line = pow(max(1.0 - abs(sin(3.1415927 * (way + k.y * sum))), 0.0), e);
    return clamp(mix(0.72 / (e + 1.0), line, g_shown(size * 0.5)), 0.0, 1.0);
  }
  let r = length(q.xy + vec2f(13.0, 9.0)) + k.y * sum;
  let ring = floor(r);
  let f = r - ring;
  // Pale early wood darkens slowly to the end of the ring, where the next one starts.
  let edge = clamp(1.5 * foot, 0.06, 0.5);
  let grown = pow(f, 2.5) * (1.0 - smoothstep(1.0 - edge, 1.0, f)) * (0.65 + 0.35 * g_rand(vec3f(ring, 5.0, 3.0)).x);
  let v = mix(0.2, grown, g_shown(size));
  return clamp(v + clamp(k.z, 0.0, 1.0) * 0.35 * fiber, 0.0, 1.0);
}
// From 0 to 1 over a length in mm. `k` is (axis + 4 * way, length, start): along the axis, out from the middle, or out
// from the line the axis is.
fn g_fade(p: vec3f, k: vec4f) -> f32 {
  let code = u32(k.x);
  let a = g_unit(min(code & 3u, 2u));
  var d = dot(p, a);
  if (code >= 8u) {
    d = length(p - a * d);
  } else if (code >= 4u) {
    d = length(p);
  }
  let long = max(abs(k.y), 1e-3);
  return clamp((d - k.z) / long, 0.0, 1.0);
}
// Half the body's size and its own number, past the steps.
fn g_body() -> vec4f {
  return graph_op(1u + 2u * u32(graph_op(0u).x));
}
fn g_pattern(op: u32, p: vec3f, n: vec3f, c: vec3f, k: vec4f, a: vec4f) -> vec4f {
  let way = g_turned(n);
  switch op {
    case 60u: { return g_tiles(g_at, way, k, a); }
    case 61u: {
      let size = max(k.x, 0.01);
      return vec4f(g_cell_more(g_at / size, u32(k.y), k.z > 0.5, g_shown(size)));
    }
    // k.y 1 takes the cell from a, which is no place on the surface, so nothing fades it.
    case 62u: {
      if (k.y > 0.5) { return vec4f(g_rand(floor(clamp(a.xyz, vec3f(-1e9), vec3f(1e9)) + 0.001)), 1.0); }
      return vec4f(mix(vec3f(0.5), g_rand(floor(g_at / max(k.x, 0.01) + 0.37)), g_shown(k.x)), 1.0);
    }
    case 63u: {
      if (k.w > 3.5) { return vec4f(1.0 - g_shown(max(k.x, 0.01))); }
      let f = g_flakes(g_at, way, k);
      return select(f, vec4f(g_unturned(f.xyz), 1.0), k.w > 1.5);
    }
    // The body's own number, its middle and its size.
    case 64u: {
      let own = g_body();
      if (k.x < 0.5) { return vec4f(own.w); }
      return vec4f(select(2.0 * own.xyz, c, k.x < 1.5), 1.0);
    }
    case 65u: { return vec4f(g_grown(g_at, k)); }
    case 66u: { return vec4f(g_fade(a.xyz, k)); }
    case 67u: { return g_from(p + g_below, c, g_body().xyz, u32(k.x)); }
    case 68u: { return g_projected(p + g_below, n, c, g_body().xyz, k); }
    case 69u: { return g_close(p, c, k); }
    default: { return a; }
  }
}
