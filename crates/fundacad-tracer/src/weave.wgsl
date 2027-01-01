// Threads woven into a cloth and chips of them pressed into a sheet, both to lie under a clear coat. Sizes are in mm.

// The face of the box around the part that the threads lie on, and the place on it.
fn g_sheet(p: vec3f, n: vec3f) -> GFace {
  if (g_flat) {
    return GFace(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), vec2f(p.x, p.y / g_tilt()));
  }
  let w = abs(n) * vec3f(1.0, 1.0002, 1.0004);
  let i = select(select(2u, 1u, w.y >= w.z), 0u, w.x >= max(w.y, w.z));
  return g_side(p, i, dot(n, g_unit(i)) < 0.0);
}
// The turn in degrees that stretches a highlight along `d`, counted as lobes.wgsl's stretch_way does.
fn g_turn(d: vec3f, n: vec3f) -> f32 {
  let up = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9999);
  let t = normalize(up - n * dot(up, n));
  let turn = degrees(atan2(dot(d, cross(n, t)), dot(d, t)));
  return turn - 180.0 * floor(turn / 180.0);
}
// What a pattern of threads gives: its height, a number of the thread, what `kind` counts and how bright it is, or with
// `what` 1 the direction it faces, or with 2 the turn of its highlight and how much of it is too small to see.
struct GThread { look: vec4f, across: vec3f, along: vec3f, lean: vec2f }
fn g_threaded(t: GThread, way: vec3f, n: vec3f, what: u32, shown: f32) -> vec4f {
  if (what == 0u) {
    return t.look;
  }
  if (what == 1u) {
    let x = t.across - way * dot(t.across, way);
    let y = t.along - way * dot(t.along, way);
    return vec4f(normalize(g_unturned(way + shown * (x * t.lean.x + y * t.lean.y))), 1.0);
  }
  return vec4f(g_turn(g_unturned(t.across), n), 1.0 - shown, 0.0, 1.0);
}
// A cloth. `k` is (thread width, open share between threads, weave + 4 * what, turn) and `a` (strands in a thread, how
// round the threads are). Weaves: 0 twill, 1 plain, 2 satin, 3 all threads one way. look.z is 1 on the warp.
fn g_weave(p: vec3f, way: vec3f, n: vec3f, k: vec4f, a: vec4f) -> vec4f {
  let f = g_sheet(p, way);
  let d = g_dir(k.w);
  let size = max(k.x, 0.01);
  let code = u32(k.z);
  let kind = code % 4u;
  let q = vec2f(dot(f.at, d), f.at.y * d.x - f.at.x * d.y) / size;
  let cell = floor(q);
  // How many threads a weave repeats after, how many of them the warp runs over and the step to the next thread.
  var w = vec3f(4.0, 2.0, 1.0);
  if (kind == 1u) {
    w = vec3f(2.0, 1.0, 1.0);
  } else if (kind == 2u) {
    w = vec3f(5.0, 4.0, 2.0);
  }
  let row = q.y + cell.x * w.z;
  let m = row - w.x * floor(row / w.x);
  let warp = m < w.y || kind == 3u;
  // Where the point lies on the stretch of thread that shows, -1 to 1 along it and across.
  var s = m / (0.5 * w.y) - 1.0;
  if (!warp) {
    let col = q.x + cell.y;
    s = select((col - w.x * floor(col / w.x) - w.y) / (0.5 * (w.x - w.y)) - 1.0, 2.0 * fract(q.x) - 1.0, kind == 2u);
  }
  if (kind == 3u) {
    s = 0.0;
  }
  let u = select(q.yx, q, warp);
  let c = 2.0 * fract(u.x) - 1.0;
  let own = g_rand(vec3f(floor(u.x), select(7.0, 3.0, warp), 41.0));
  let shown = g_shown(size);
  let count = max(a.x, 0.0);
  var hair = 0.0;
  if (count > 0.0) {
    let at = vec2f(u.y / 3.0, 9.0 * own.x + 31.0 * floor(u.x));
    hair = 0.6 * g_noise(vec3f(0.5 * c * count, at)) * g_shown(size / count)
      + 0.65 * g_noise(vec3f(0.2 * c * count, at + 17.0)) * g_shown(2.5 * size / count);
  }
  let round = clamp(a.y, 0.0, 1.0);
  let fall = abs(s) * s * s;
  let edge = 1.0 - abs(c);
  let fine = max(2.0 * g_foot / size, 1e-3);
  // A thread is widest where it lies on top and narrows where it goes under, so the cloth opens only at the crossings.
  let gap = clamp(k.y * (0.5 + 2.5 * fall * fall), 0.0, 0.9);
  let open = clamp((gap - edge) / fine + 0.5, 0.0, 1.0) * f32(gap > 0.0);
  let dive = 1.0 - 0.5 * round * smoothstep(0.3, 1.0, fall);
  let rim = mix(1.0 - 0.3 * round, 1.0, smoothstep(0.0, 0.22, edge - gap));
  let line = g_shown(0.3 * size);
  let bright = mix(0.86, dive * rim * (1.0 - 0.9 * open), line) * clamp(0.9 + 0.5 * hair + 0.08 * (own.y - 0.5), 0.0, 1.0);
  var t: GThread;
  let high = (1.0 - 0.45 * fall - 0.45 * c * c + 0.08 * hair) * (1.0 - open);
  let mean = select(w.y / w.x, 1.0, kind == 3u);
  t.look = mix(vec4f(0.6, 0.5, mean, 0.78), vec4f(high, own.z, f32(warp), bright), shown);
  let x = f.u * d.x + f.v * d.y;
  let y = f.v * d.x - f.u * d.y;
  t.across = select(y, x, warp);
  t.along = select(x, y, warp);
  t.lean = vec2f(round * 0.22 * c * abs(c) + 0.16 * hair + 0.03 * (own.x - 0.5), round * 0.32 * sign(s) * fall);
  return g_threaded(t, way, n, code / 4u, shown);
}
// Chips of straight threads lying over each other in four layers. `k` is (length, width, depth of the layers, what) and
// `a` (strands in a chip, how far the chips lean, how uneven they are). look.z is 1 on a chip and 0 between them.
fn g_chips(p: vec3f, way: vec3f, n: vec3f, k: vec4f, a: vec4f) -> vec4f {
  let f = g_sheet(p, way);
  let long = max(k.x, 0.05);
  let wide = clamp(k.y, 0.01 * long, long);
  let what = u32(k.w);
  let uneven = clamp(a.z, 0.0, 1.0);
  let shown = g_shown(wide);
  let fine = 0.7 * max(g_foot, 1e-4);
  let step = 0.5 * long;
  var under = vec2f(0.0);
  if (!g_flat && !g_on_face) {
    let e = g_spun(g_spin, g_slant());
    under = vec2f(dot(e, f.u), dot(e, f.v)) * max(k.z, 0.0);
  }
  // The chip that shows: where it lies, its layer, its half size, the place on it and its random numbers.
  var on = vec3f(0.0, 0.0, -1.0);
  var half = vec2f(1.0);
  var e = vec2f(0.0);
  var d = vec2f(1.0, 0.0);
  var pick = 0.0;
  // The threads bend a little where the resin flowed.
  let u = f.at / long;
  let flow = 0.035 * long * vec2f(g_noise(vec3f(1.3 * u, 5.0)), g_noise(vec3f(1.3 * u, 57.0)));
  for (var l = 0u; l < 4u && on.z < 0.0; l++) {
    let f_l = f32(l);
    let at = f.at + flow + under * f_l / 3.0 + vec2f(0.37, 0.71) * long * f_l;
    let cell = floor(at / step);
    var top = -1.0;
    for (var c = 0u; c < 9u; c++) {
      let here = cell + vec2f(f32(c % 3u), f32(c / 3u)) - 1.0;
      let r = g_rand(vec3f(here, 11.0 + f_l));
      let s = g_rand(vec3f(here, 61.0 + f_l));
      let way_c = g_dir(3.1415927 * r.z);
      let to = at - (here + r.xy) * step;
      let e_c = vec2f(dot(to, way_c), to.y * way_c.x - to.x * way_c.y);
      let half_c = 0.5 * vec2f(long * mix(1.0, 0.7 + 0.3 * s.y, uneven), wide * mix(1.0, 0.45 + 0.75 * s.z, uneven));
      // The ends are cut at a slant and fray, strand by strand.
      let hair = g_rand(vec3f(floor(e_c.y / half_c.y * 40.0), floor(s.x * 4096.0), 5.0)).x;
      let end = abs(e_c.x + (s.y - 0.5) * uneven * e_c.y) + 0.1 * uneven * hair * hair * half_c.y;
      let there = abs(e_c.y) < half_c.y && end < half_c.x;
      if (there && s.x > top) {
        top = s.x;
        on = vec3f(here, f_l);
        half = half_c;
        e = e_c;
        d = way_c;
        pick = s.x;
      }
    }
  }
  var t: GThread;
  t.look = vec4f(0.0);
  t.across = f.v * d.x - f.u * d.y;
  t.along = f.u * d.x + f.v * d.y;
  if (on.z >= 0.0) {
    let deep = on.z / 3.0;
    let x = e.y / half.y;
    var fiber = 0.0;
    if (a.x > 0.0) {
      fiber = g_noise(vec3f(0.5 * x * a.x, e.x / long * 1.3, 977.0 * pick + 13.0 * on.z)) * g_shown(wide / a.x);
    }
    let rim = mix(0.55, 1.0, smoothstep(0.0, 0.1 * wide + fine, min(half.x - abs(e.x), half.y - abs(e.y))));
    let own = fract(pick * 91.7);
    let bright = rim * (1.0 - 0.3 * deep) * clamp(0.84 + 0.3 * fiber + 0.2 * (own - 0.5), 0.0, 1.0);
    t.look = vec4f(1.0 - 0.8 * deep + 0.05 * fiber, own, 1.0, bright);
    let tip = g_rand(vec3f(on.xy, 83.0 + on.z)).xy * 2.0 - 1.0;
    t.lean = tip * clamp(a.y, 0.0, 1.0) + vec2f(0.11 * fiber + 0.06 * x * abs(x), 0.0);
  }
  t.look = mix(vec4f(0.6, 0.5, 0.95, 0.68), t.look, shown);
  return g_threaded(t, way, n, what, shown);
}
fn g_woven(op: u32, n: vec3f, k: vec4f, a: vec4f) -> vec4f {
  let way = g_turned(n);
  switch op {
    case 70u: { return g_weave(g_at, way, n, k, a); }
    case 71u: { return g_chips(g_at, way, n, k, a); }
    default: { return a; }
  }
}
