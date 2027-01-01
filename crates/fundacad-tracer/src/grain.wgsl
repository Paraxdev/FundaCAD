// Solid wood, grown in 3D around the heart of a trunk, and strands of it pressed into a board. Sizes are in mm.

// The way a body's parts run: its longest side, or with `thin` its shortest, the first of equal ones.
fn g_side_of(half: vec3f, thin: bool) -> u32 {
  let h = select(half, -half, thin) * vec3f(1.0, 1.0, 1.02);
  return select(select(1u, 2u, h.z > h.y), select(0u, 2u, h.z > h.x), h.x >= h.y);
}
// `v` with `axis` as its z.
fn g_upright(v: vec3f, axis: u32) -> vec3f {
  return select(v.yzx, select(v.zxy, v, axis == 2u), axis >= 1u);
}
// Wood at `p`. `k` is (ring width, share of dark late wood, how far the rings wander, axis + 8 * what), `a` (pores,
// their size, 0 in the early wood only to 1 all over, knots) and `b` (rays, their height, fibers, figure, below 0 curls).
// Gives how late the wood grew, pore, ray and tone, or with `what` 1 the turn a stretched highlight has across the
// fibers in degrees, how far the fibers lie in the surface, knot and figure. One noise call in the loop, see g_noise_d.
fn g_timber(p: vec3f, face: vec3f, way: vec3f, c: vec3f, k: vec4f, a: vec4f, b: vec4f) -> vec4f {
  let body = g_body();
  let code = u32(k.w);
  let given = code % 8u;
  let longest = g_side_of(body.xyz, false);
  let axis = select(select(given, longest, given == 3u), 3u - longest - g_side_of(body.xyz, true), given == 4u);
  let ring = max(k.x, 0.05);
  let q = g_upright(p - c, axis);
  let h = g_upright(body.xyz, axis);
  let own = g_rand(vec3f(floor(body.w * 8191.0), 5.0, 9.0));
  // The heart lies off the part toward its thin side, so a board shows arches on its face and arcs on its ends.
  let to = select(1.5708, 0.0, h.x < 0.98 * h.y) + (own.x - 0.5) * 1.1;
  let far = ring * (13.0 + 16.0 * own.y);
  let z = q.z + 400.0 * own.z;
  var x = q.xy + g_dir(to) * far + vec2f(0.022, 0.034) * q.z;
  let foot = max(g_foot, 1e-4);
  var push = 0.0;
  var fine = 0.0;
  var streak = 0.0;
  for (var i = 0u; i < 6u; i++) {
    var at = vec3f(q.xy * 0.085, z * 0.011) / ring + 31.7 * f32(i);
    var size = 9.0 * ring;
    if (i == 2u || i == 3u) {
      let f = select(0.42, 1.9, i == 3u);
      at = vec3f(x * f, z * select(0.02, 0.026, i == 3u)) / ring + 7.3;
      size = 0.6 * ring / f;
    } else if (i == 4u) {
      at = vec3f(x * 0.35 / ring, z * 0.004) - 3.1;
      size = 2.0 * ring;
    } else if (i == 5u) {
      at = vec3f(x * 3.4, z * 0.026);
      size = 0.2;
    }
    let v = g_noise(at) * g_shown(size);
    if (i < 2u) {
      x += k.z * ring * v * vec2f(1.1, 0.4 + f32(i) * 0.7) * select(vec2f(1.0, 0.0), vec2f(0.0, 1.0), i == 1u);
    } else if (i < 4u) {
      push += k.z * v * select(0.42, 0.1, i == 3u);
      fine += 0.2 * v * f32(i - 2u);
    } else if (i == 4u) {
      streak = v;
    } else {
      fine += 0.7 * v;
    }
  }
  let away = length(x);
  let out = x / max(away, 1e-3);
  var t = away / ring + push;
  // A branch grows out of the heart with rings of its own, and the trunk's rings go around it.
  var knot = 0.0;
  var bark = 0.0;
  var tight = 1.0;
  if (a.w > 0.0) {
    let every = 26.0 * ring / (0.25 + clamp(a.w, 0.0, 1.0));
    let cell = floor(q.z / every + own.z + 0.5);
    let r = g_rand(vec3f(cell, 71.0, floor(own.x * 977.0)));
    let high = (cell - own.z + 0.55 * (r.x - 0.5)) * every;
    let wide = atan2(0.8 * max(h.x, h.y), far);
    let e = g_dir(to + (2.0 * r.y - 1.0) * min(wide, 0.6));
    let side = vec2f(x.x * e.y - x.y * e.x, 0.75 * (q.z - high - 0.15 * dot(x, e)));
    let round = max(away * mix(0.045, 0.1, r.z) * min(0.6 + a.w, 1.0), 0.05);
    let d = length(side) / round * (1.0 + 0.25 * push);
    let there = f32(dot(x, e) > 0.0);
    let grown = t * pow(max(d, 1e-3), 0.62) + 1e3 * (1.0 - there);
    let soft = 0.62 * t;
    let near = max(soft - abs(t - grown), 0.0) / soft;
    knot = there * (1.0 - smoothstep(1.0 - 0.12, 1.0, d));
    bark = there * exp(-30.0 * (d - 0.97) * (d - 0.97));
    t = min(t, grown) - 0.25 * near * near * soft;
    if (d < 1.0) {
      tight = round * 5.0 / (ring * t);
      t *= 0.3;
    }
  }
  // Good years and bad ones.
  t += 0.55 * sin(0.53 * t + 6.0 * own.x) + 0.3 * sin(1.27 * t + 6.0 * own.y);
  var year = floor(t);
  if (t < year + 0.36 * g_rand(vec3f(year, 5.0, 3.0)).x) {
    year -= 1.0;
  }
  let this_one = g_rand(vec3f(year, 5.0, 3.0));
  let begin = year + 0.36 * this_one.x;
  let long = year + 1.0 + 0.36 * g_rand(vec3f(year + 1.0, 5.0, 3.0)).x - begin;
  let f = clamp((t - begin) / long, 0.0, 1.0);
  let across = long * ring * tight;
  let edge = clamp(1.2 * foot / across, 0.035, 0.5);
  let share = clamp(k.y, 0.05, 0.9);
  let strong = mix(0.65, 1.0, this_one.y);
  var late = pow(f, 1.0 / share - 1.0) * (1.0 - smoothstep(1.0 - edge, 1.0, f)) * strong;
  late = mix(0.75 * share, late, g_shown(0.8 * across));
  late = mix(late, 0.45 + 0.5 * late, knot);
  let end = abs(dot(way, g_unit(axis)));
  if (code >= 8u) {
    let flow = select(sin(2.2 * away / ring + 3.0 * streak), sin(z / ring * 2.1 + 9.0 * streak + 3.0 * push), b.w < 0.0);
    let lean = 0.45 * abs(b.w) * flow + 0.12 * push + 0.5 * bark;
    let beside = cross(way, g_unit(axis));
    let run = g_unturned(g_unit(axis) + lean * beside);
    let up = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(face.z) > 0.9999);
    let s = normalize(up - face * dot(up, face));
    let turn = degrees(atan2(dot(cross(face, s), run), dot(s, run))) + 90.0;
    return vec4f(turn - 180.0 * floor(turn / 180.0), (1.0 - end * end) * (1.0 - knot), knot, 0.5 + 0.5 * flow);
  }
  // Pores: long tubes, one in each cell across the grain, that come and go along it.
  var pore = 0.0;
  if (a.x > 0.0) {
    let wide = max(a.y, 0.01);
    let spread = clamp(a.z, 0.0, 1.0);
    let step = wide * mix(1.25, 1.9, spread);
    let at = (x + 0.12 * wide * fine) / step;
    let cell = floor(at);
    let r = g_rand(vec3f(cell, 3.0));
    let row = z / (wide * 45.0) + 9.0 * r.z;
    let s = g_rand(vec3f(cell, 20.0 + floor(row)));
    let tip = 2.0 * fract(row) - 1.0;
    let early = 1.0 - smoothstep(0.1, 0.32, f);
    let gate = clamp(a.x, 0.0, 1.0) * mix(mix(0.12, 1.0, early), 0.75 - 0.5 * f * (1.0 - spread), spread) * (1.0 - knot);
    let size = mix(mix(0.45, 1.0, early), 1.0, spread);
    let round = 0.5 * wide / step * mix(0.55, 1.0, s.y) * size * sqrt(max(1.0 - tip * tip * tip * tip, 0.0));
    let d = length(at - cell - 0.32 - 0.36 * r.xy);
    let soft = max(0.5 * foot / step, 0.35 * round);
    let hole = (1.0 - smoothstep(round - soft, round + soft, d)) * g_chance(s.x, gate);
    let year_through = (1.0 - knot) * clamp(a.x, 0.0, 1.0) * mix(0.2, 0.75, spread * spread);
    let taken = mix(year_through, gate * size * size, g_shown(0.8 * across));
    pore = mix(taken * 0.39 * wide * wide / (step * step), hole, g_shown(1.2 * wide));
  }
  // Rays: thin sheets that run out from the heart, dashes on one face and wide flecks on the next.
  var ray = 0.0;
  if (b.x > 0.0) {
    let tall = max(b.y, 0.05);
    let thin = 0.042 * sqrt(tall);
    let about = exp2(round(log2(max(away, 1.0))));
    let col = atan2(x.y, x.x) * about / (4.0 * thin);
    let r = g_rand(vec3f(floor(col), floor(away / (2.5 * tall) + 0.5), 8.0));
    let row = z / (1.5 * tall) + r.x;
    let s = g_rand(vec3f(floor(col), floor(row), 13.0 + floor(away / (2.0 * tall) + r.y)));
    let e = vec2f((fract(col) - 0.5 - 0.4 * (s.x - 0.5)) * 4.0, (fract(row) - 0.5 - 0.2 * (s.y - 0.5)) * 3.0 / mix(0.55, 1.0, s.z));
    let soft = clamp(0.5 * foot / thin, 0.25, 1.0);
    let on = (1.0 - smoothstep(1.0 - soft, 1.0 + soft, length(e))) * g_chance(fract(s.z * 37.0), 0.8 * clamp(b.x, 0.0, 1.0));
    ray = mix(0.2 * clamp(b.x, 0.0, 1.0), on, g_shown(2.2 * thin)) * (1.0 - knot) * (1.0 - 0.6 * smoothstep(0.5, 0.95, end));
  }
  let shade = 0.5 + clamp(b.z, 0.0, 1.0) * (0.45 * fine * (1.0 - 0.75 * end * end) + 0.3 * streak) - 0.2 * smoothstep(0.55, 0.95, end) - 0.3 * bark - 0.16 * knot;
  return vec4f(late, pore, ray, clamp(shade, 0.0, 1.0));
}
fn g_chance(v: f32, most: f32) -> f32 {
  return f32(v < most);
}
// Three 8 bit numbers in one, as a color.
fn g_unpacked(v: f32) -> vec3f {
  let n = u32(max(v, 0.0));
  let s = vec3f(f32((n >> 16u) & 255u), f32((n >> 8u) & 255u), f32(n & 255u)) / 255.0;
  return select(pow((s + 0.055) / 1.055, vec3f(2.4)), s / 12.92, s <= vec3f(0.04045));
}
// What g_timber gave as a color, `k` holding early and late wood, pore and ray, or with k.x below 0 as a height. The
// tone moves the color as more or less wood on the light's way does, so dark wood stays rich.
fn g_wood_shade(a: vec4f, k: vec4f) -> vec4f {
  if (k.x < 0.0) {
    return vec4f(clamp(0.92 - 0.5 * a.y - 0.06 * a.x + 0.16 * (a.w - 0.5), 0.0, 1.0));
  }
  var c = mix(g_unpacked(k.x), g_unpacked(k.y), a.x);
  c = pow(max(c, vec3f(1e-4)), vec3f(clamp(1.0 + 1.3 * (0.5 - a.w), 0.3, 2.5)));
  c = mix(c, g_unpacked(k.w), 0.7 * a.z);
  return vec4f(mix(c, g_unpacked(k.z), 0.7 * a.y), 1.0);
}
// How far inside a strand of half size `h` the point `m` is. It gets narrower toward its split, slanted ends.
fn g_strand_edge(m: vec2f, h: vec2f, r: vec3f) -> f32 {
  let along = abs(m.x) / h.x;
  let y = m.y - 0.25 * h.y * (r.x - 0.5) * (4.0 * along * along - 1.0);
  let side = h.y * (1.0 - (0.2 + 0.6 * r.y) * along * along + 0.06 * sin(m.x * 1.7 / h.y + 40.0 * r.z) + 0.03 * sin(m.x * 5.3 / h.y + 90.0 * r.x));
  let v = m.y / h.y;
  let split = 0.16 * sin(v * 5.0 + 50.0 * r.x) + 0.1 * sin(v * 13.0 + 70.0 * r.y) + 0.06 * sin(v * 29.0 + 30.0 * r.z);
  return min(side - abs(y), h.x + h.y * (split - 0.3 + (r.z - 0.5) * 1.4 * v) - abs(m.x));
}
// Strands of wood pressed flat over each other. `k` is (length, width, thickness, axis they are stacked along) and `a`
// (how far they turn, fibers, how uneven they are, the grain's turn). Stacked by the part's own shape they lie through
// a board, so its edges show the layers, and on the surface of any other shape. Gives the strand's own number, its
// height, its fibers and how open the board is there.
fn g_strands(p: vec3f, way: vec3f, c: vec3f, k: vec4f, a: vec4f) -> vec4f {
  let body = g_body();
  let given = u32(k.w) % 4u;
  let thin = g_side_of(body.xyz, true);
  let sides = g_upright(body.xyz, thin);
  let around = given == 3u && sides.z > 0.4 * min(sides.x, sides.y);
  let axis = select(given, thin, given == 3u);
  // A part smaller than a few strands gets smaller ones.
  let fit = min(1.0, 0.55 * max(body.x, max(body.y, body.z)) / max(k.x, 0.05));
  let long = max(k.x * fit, 0.05);
  let wide = max(k.y * fit, 0.02);
  let thick = max(k.z * fit, 0.01);
  let foot = max(g_foot, 1e-4);
  let o = p - c;
  let flat_at = g_upright(o, axis);
  let wave = g_noise(vec3f(flat_at.xy / max(0.7 * long, 9.0 * thick), flat_at.z / (6.0 * thick)) + 3.3 + 50.0 * body.w);
  let depth = flat_at.z / thick + 1.3 * wave;
  // A sawn edge cuts the strands across: thin lenses that taper out over each other.
  let cut = !around && abs(g_upright(way, axis).z) < 0.7;
  let first = floor(depth) + select(0.0, 4.0, cut);
  let s = vec2f(1.06 * long, 1.35 * wide);
  let lip = min(0.14 * wide, thick) * select(1.0, 0.4, cut);
  let most = atan(0.35 * wide / long);
  var open = 1.0;
  var number = 0.0;
  var height = 0.0;
  var above = 1e4;
  var grain = vec3f(0.0);
  var sawn = 0.0;
  let layers = select(9u, 24u, around);
  for (var i = 0u; i < layers && open > 0.02; i++) {
    var q = flat_at;
    var layer = first - f32(i);
    var level = f32(i);
    var facing = 1.0;
    if (around) {
      let side = i % 3u;
      let n = g_upright(way, side).z;
      facing = abs(n);
      if (facing < 0.42) {
        continue;
      }
      q = g_upright(o, side);
      layer = f32(i) + select(0.0, 64.0, n < 0.0);
      level = f32(i / 3u);
    }
    let l = g_rand(vec3f(layer, 17.0, floor(body.w * 977.0)));
    // Most layers lie near the grain's turn, a few cross it.
    let t = 2.0 * l.x - 1.0;
    let d = g_dir(a.w + 0.5 * a.x * t * mix(1.0, abs(t), 0.7));
    var at = vec2f(dot(q.xy, d), q.y * d.x - q.x * d.y) / s + 37.0 * l.yz;
    at.x += fract(floor(at.y) * 0.618);
    let cell = floor(at);
    let r = g_rand(vec3f(cell, layer * 3.0));
    let o2 = g_rand(vec3f(cell, layer * 3.0 + 1.0));
    let left_out = !cut && fract(7.31 * r.y + 3.7 * r.x) < select(0.25, 0.12, around);
    if (left_out || facing < 0.42 + 0.3 * r.y) {
      continue;
    }
    let size = 0.5 * vec2f(long, wide) * mix(vec2f(1.0), vec2f(0.45 + 0.55 * o2.x, 0.22 + 0.78 * o2.y), a.z);
    let spare = max(0.5 * s - size, vec2f(0.0));
    let e = (at - cell - 0.5) * s - spare * (2.0 * r.xz - 1.0) * vec2f(1.0, 0.6);
    let u = g_dir((r.y - 0.5) * 2.0 * min(most, a.x));
    let m = vec2f(dot(e, u), e.y * u.x - e.x * u.y);
    var inside = g_strand_edge(m, size, o2);
    if (cut) {
      let swell = 1.8 * sqrt(clamp(inside / (0.6 * wide), 0.0, 1.0));
      inside = min(inside, thick * (swell - abs(depth - layer - 0.2 - 0.6 * r.z)));
    }
    // Pressed so flat that the strand below shows through a little.
    let on = 0.9 * clamp(0.5 + inside / foot, 0.0, 1.0);
    if (on > 0.0) {
      number += open * on * (0.04 + 0.96 * o2.z);
      // The seam opens only here and there along a strand.
      let seam = smoothstep(0.25, 0.95, sin(m.x * 1.1 / size.y + 40.0 * o2.x) * sin(m.x * 0.43 / size.y + 60.0 * r.z + 2.0 * sign(m.y)));
      let bend = mix(mix(0.93, 0.5, seam), 1.0, smoothstep(0.0, lip, inside)) * mix(0.86, 1.0, smoothstep(0.0, lip, above));
      height += open * on * (1.0 - select(0.05, 0.0, cut) * level) * bend;
      if (open > 0.5) {
        grain = vec3f(m.y, m.x, layer + 7.3 * o2.z);
      }
      open *= 1.0 - on;
    }
    above = min(above, max(-inside, 0.0));
  }
  if (cut) {
    // Thin strands seen end on, dull and frayed by the saw, with small pits between them.
    let at = vec3f(flat_at.xy, 0.0) / wide;
    let streak = g_noise(at * 1.7 + vec3f(7.7, 1.3, 1.5 * depth));
    let fray = g_noise(at * 6.0 + vec3f(2.9, 5.1, 3.4 * depth));
    let pit = g_noise(at * 2.8 + vec3f(9.1, 3.3, 1.9 * depth));
    number = mix(number + open * 0.5, clamp(0.5 + 0.7 * streak, 0.0, 1.0), 0.45);
    sawn = 0.8 * fray;
    height = 0.36 + 0.16 * (height + open * 0.6 - 0.6) + 0.17 * streak + 0.2 * fray;
    open = 0.9 * smoothstep(0.34, 0.5, pit);
  } else {
    // More strands lie below, only thin slits stay open.
    let w = vec3f(abs(g_upright(way, 0u).z), abs(g_upright(way, 1u).z), abs(g_upright(way, 2u).z));
    let side = select(select(select(2u, 1u, w.y >= w.z), 0u, w.x >= max(w.y, w.z)), axis, !around);
    let q = g_upright(o, side).xy;
    let d = g_dir(a.w + 0.35);
    let at = vec2f(dot(q, d), q.y * d.x - q.x * d.y);
    let tone = g_noise(vec3f(at.x / (0.9 * long), at.y / (0.45 * wide), 4.7 + 9.0 * f32(side)));
    let slit = g_noise(vec3f(at.x / (0.6 * wide), at.y / (0.09 * wide), 8.3 + 9.0 * f32(side)));
    number += open * clamp(0.42 + 0.7 * tone, 0.0, 1.0);
    // Heights below this belong to a sawn edge, materials color those by it.
    height = max(height + open * (0.78 + 0.1 * tone), 0.66);
    if (open > 0.5) {
      grain = vec3f(at.y, at.x, 90.0);
    }
    open *= 0.9 * smoothstep(0.2, 0.42, slit);
  }
  let size = 0.35;
  let v = g_noise(vec3f(grain.x / size, grain.y / 22.0, grain.z * 5.1)) * g_shown(size);
  let band = g_noise(vec3f(grain.x / 1.3, grain.y / 30.0, grain.z * 3.7 + 11.0)) * g_shown(1.3);
  let shown = g_shown(0.6 * wide);
  let fibers = clamp(0.5 + a.y * select(0.55 * v + 0.4 * band, sawn, cut), 0.0, 1.0);
  return vec4f(mix(0.5, number, shown), mix(select(0.84, 0.42, cut), height, shown), fibers, open * shown);
}
fn g_grain(op: u32, p: vec3f, n: vec3f, c: vec3f, k: vec4f, a: vec4f, b: vec4f) -> vec4f {
  switch op {
    case 80u: { return g_timber(g_at, n, g_turned(n), g_middle(c), k, a, b); }
    case 81u: { return g_wood_shade(a, k); }
    case 82u: { return g_strands(g_at, g_turned(n), g_middle(c), k, a); }
    case 83u: { return vec4f(g_foot * k.x); }
    default: { return a; }
  }
}
