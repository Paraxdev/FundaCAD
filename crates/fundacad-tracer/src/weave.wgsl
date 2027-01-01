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
// One bundle of fibers cut from a tow: how far along and across it a point lies, how it bends there and how close the
// tuft of fibers at the point is to its own end. `end` is below 0 beside the bundle and past the end of the tuft.
struct GChip { at: vec2f, slope: f32, end: f32 }
fn g_chip(e: vec2f, half: vec2f, uneven: f32, q: vec3f, s: vec3f) -> GChip {
  let x = e.x / half.x;
  let bend = uneven * (q.z - 0.5) * 0.42 * half.x;
  let kink = uneven * (s.y - 0.5) * 0.2 * half.x;
  let y = e.y - bend * (x * x - 0.33) - kink * sin(2.6 * x + 20.0 * q.y);
  let fan = 1.0 + uneven * (0.45 * (s.z - 0.5) * x + 0.14 * sin(3.1 * x + 40.0 * q.x));
  let v = y / (half.y * fan) + uneven * 0.05 * sin(7.0 * x + 60.0 * s.x);
  // Tufts end one before the other and thin out toward their tips.
  let count = 13.0;
  let tuft = floor((v * 0.5 + 0.5) * count);
  let w = abs(2.0 * fract((v * 0.5 + 0.5) * count) - 1.0);
  let r = g_rand(vec3f(tuft, floor(s.x * 4096.0), select(5.0, 9.0, x > 0.0)));
  let ragged = uneven * select(0.75, 0.38, (x > 0.0) == (q.y > 0.5));
  let far = 1.0 - ragged * (r.x * r.x + 0.55 * v * v * abs(v)) - 0.05 * r.y;
  let left = (far - abs(x)) / 0.3;
  let end = select(left - 0.5 * uneven * w * w * r.z, -1.0, abs(v) > 1.0 || abs(x) > 1.0);
  return GChip(vec2f(x, v), (2.0 * bend * x + 2.6 * kink * cos(2.6 * x + 20.0 * q.y)) / half.x, end);
}
// Chopped bundles of fibers pressed over each other in five layers of their own sizes. `k` is (length, width, depth of
// the layers, what) and `a` (strands in a bundle, how far they lean, how uneven they are). look.z is 1 on a bundle and
// 0 between them.
fn g_chips(p: vec3f, way: vec3f, n: vec3f, k: vec4f, a: vec4f) -> vec4f {
  let f = g_sheet(p, way);
  let long = max(k.x, 0.05);
  let wide = clamp(k.y, 0.01 * long, long);
  let what = u32(k.w);
  let uneven = clamp(a.z, 0.0, 1.0);
  let shown = g_shown(wide);
  var under = vec2f(0.0);
  if (!g_flat && !g_on_face) {
    let e = g_spun(g_spin, g_slant());
    under = vec2f(dot(e, f.u), dot(e, f.v)) * max(k.z, 0.0);
  }
  // Where the resin flowed it dragged the bundles along.
  let u = f.at / long;
  let drift = vec2f(g_noise(vec3f(0.55 * u, 5.0)), g_noise(vec3f(0.55 * u, 57.0)));
  let stream = 2.6 * g_noise(vec3f(0.3 * u, 91.0)) + 0.5;
  var on: GChip;
  on.end = -1.0;
  var layer = 0.0;
  var d = vec2f(1.0, 0.0);
  var pick = vec3f(0.0);
  for (var l = 0u; l < 5u && on.end < 0.0; l++) {
    let f_l = f32(l);
    // A few wisps on top, then long sweeps, then ever more bundles below.
    let size = 1.0 - uneven * select(select(select(0.0, 0.3, l == 2u), 0.15, l == 3u), 0.55, l == 0u || l == 4u);
    let share = mix(1.0, 0.4 + 0.15 * f_l, uneven);
    let step = 0.52 * long * size;
    let at = f.at + 0.12 * long * uneven * drift + under * f_l / 4.0 + vec2f(0.37, 0.71) * long * f_l;
    let cell = floor(at / step);
    var top = -1.0;
    for (var c = 0u; c < 9u; c++) {
      let here = cell + vec2f(f32(c % 3u), f32(c / 3u)) - 1.0;
      let r = g_rand(vec3f(here, 11.0 + f_l));
      let s = g_rand(vec3f(here, 61.0 + f_l));
      let q = g_rand(vec3f(here, 131.0 + f_l));
      if (q.x > share || s.x < top) {
        continue;
      }
      let angle = select(3.1415927 * r.z, stream + 1.1 * (r.z - 0.5), q.y < 0.45 * uneven);
      let way_c = g_dir(angle);
      let to = at - (here + r.xy) * step;
      let e = vec2f(dot(to, way_c), to.y * way_c.x - to.x * way_c.y);
      let half = vec2f(step * 0.95, 0.5 * wide * size) * mix(vec2f(1.0), vec2f(0.5 + 0.5 * s.y, 0.2 + 1.0 * s.z * s.z), uneven);
      let chip = g_chip(e, half, uneven, q, s);
      if (chip.end > 0.0) {
        top = s.x;
        on = chip;
        d = normalize(way_c + vec2f(-way_c.y, way_c.x) * chip.slope);
        pick = vec3f(s.x, fract(s.x * 91.7), fract(s.x * 377.3));
        layer = f_l;
      }
    }
  }
  var t: GThread;
  t.look = vec4f(0.0);
  t.across = f.v * d.x - f.u * d.y;
  t.along = f.u * d.x + f.v * d.y;
  if (on.end >= 0.0) {
    let v = on.at.y;
    let count = max(a.x, 0.0);
    var fiber = 0.0;
    if (count > 0.0) {
      let own = 977.0 * pick.x + 13.0 * layer;
      fiber = 0.6 * g_noise(vec3f(0.16 * v * count, 0.9 * on.at.x, own)) * g_shown(6.0 * wide / count)
        + 0.6 * g_noise(vec3f(0.5 * v * count, 1.7 * on.at.x, own + 7.0)) * g_shown(wide / count);
    }
    // Few bundles catch the light, most stay near black.
    let own = mix(1.0, 0.07 + 0.93 * pick.y * pick.y * pick.y, uneven);
    let tip = mix(1.0, smoothstep(0.0, 0.9, on.end), 0.8 * uneven);
    let bright = own * tip * (1.0 - 0.17 * layer * uneven) * clamp(mix(0.9, 0.56, uneven) + mix(0.3, 2.3, uneven) * fiber, 0.03, 1.0);
    t.look = vec4f(1.0 - 0.2 * layer + 0.05 * fiber, pick.y, 1.0, bright);
    let lean = 2.0 * pick.yz - 1.0;
    // A bundle rises and sinks along its way, so a highlight slides over a part of it.
    let roll = sin(2.4 * on.at.x + 40.0 * pick.z);
    t.lean = clamp(a.y, 0.0, 1.0) * vec2f(lean.x + 0.5 * v, lean.y + 1.3 * uneven * roll) + vec2f(0.12 * fiber, 0.0);
  }
  t.look = mix(vec4f(0.6, 0.5, 0.95, mix(0.7, 0.3, uneven)), t.look, shown);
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
