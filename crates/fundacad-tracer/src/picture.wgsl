// The material graph's Picture op, in both renderers and the node previews. pictures.rs packs every picture of the
// document into the layers of graph_pictures, which the host binds, with a table of where each lies in the first rows.
// A body rarely carries texture coordinates, so a picture is projected on from the body's own box center, in mm, unless
// its node asks for the coordinates an imported mesh kept.

// How many mm of surface the shaded sample covers, set by the host before graph_run; picks the smaller copies.
var<private> g_foot: f32 = 0.0;
// The node preview's flat square, every projection laid out on it.
var<private> g_flat: bool = false;
// The coordinates the body carries here, v down, past G_BARE where it has none, and the way u and v grow along the
// surface per mm, set by the host before graph_run.
const G_BARE: f32 = 1e20;
var<private> g_uv: vec2f = vec2f(1e30);
var<private> g_uv_x: vec3f = vec3f(0.0);
var<private> g_uv_y: vec3f = vec3f(0.0);
// How far graph_surface's bump stepped off that place.
var<private> g_step: vec3f = vec3f(0.0);

const G_REGS: u32 = 24u;

struct GPic { base: vec2i, size: vec2i, tail: vec2i, layer: vec2i, levels: i32 }
struct GFace { u: vec3f, v: vec3f, at: vec2f }

fn g_pair(at: vec2i) -> vec2i {
  let b = vec4i(round(textureLoad(graph_pictures, at, 0, 0) * 255.0));
  return vec2i(b.x + 256 * b.y, b.z + 256 * b.w);
}
fn g_pic(id: i32) -> GPic {
  var o: GPic;
  if (id < 1 || id > g_pair(vec2i(0)).x) {
    return o;
  }
  let wide = i32(textureDimensions(graph_pictures).x);
  let at = vec2i((id * 4) % wide, (id * 4) / wide);
  o.base = g_pair(at);
  o.size = g_pair(at + vec2i(1, 0));
  o.tail = g_pair(at + vec2i(2, 0));
  let last = g_pair(at + vec2i(3, 0));
  o.layer = vec2i(last.x % 256, last.x / 256);
  o.levels = last.y;
  return o;
}
fn g_linear(c: vec3f) -> vec3f {
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
// The picture at uv, a picture a unit with v down. A color picture comes back premultiplied and linear, data as
// stored. Outside a picture shown once the alpha is 0.
fn g_sample(pic: GPic, uv: vec2f, lod: f32, repeat: u32, sharp: bool, data: bool) -> vec4f {
  let first = i32(floor(lod));
  let between = fract(lod) > 0.0;
  let taps = select(select(4, 8, between), 1, sharp && first == 0 && !between);
  var sum = vec4f(0.0);
  // Note: a loop count only known at run time, FXC unrolls the others and takes minutes over it.
  for (var k = 0; k < taps; k++) {
    let level = min(first + (k >> 2u), pic.levels - 1);
    let part = select(1.0 - fract(lod), fract(lod), k >= 4);
    let size = max(pic.size >> vec2u(u32(level)), vec2i(1));
    let nearest = sharp && level == 0;
    let x = uv * vec2f(size) - select(0.5, 0.0, nearest);
    let f = select(fract(x), vec2f(0.0), nearest);
    let c = vec2i(k & 1, (k >> 1u) & 1);
    let w = part * abs(1.0 - f32(c.x) - f.x) * abs(1.0 - f32(c.y) - f.y);
    if (w <= 0.0) {
      continue;
    }
    // In floats, exact this small, as whole number remainders are slow on the GPU and to compile.
    let i = floor(x) + vec2f(c);
    let s0 = vec2f(size);
    let own = clamp(i, vec2f(0.0), s0 - 1.0);
    var q = own;
    if (repeat < 2u) {
      let cycle = s0 * f32(1u + repeat);
      q = i - cycle * floor((i + 0.5) / cycle);
      q = min(q, 2.0 * s0 - 1.0 - q);
    }
    let t = vec2i(q);
    var at = pic.base + t;
    if (level > 0) {
      let two = max(pic.size >> vec2u(2u), vec2i(1));
      at = pic.tail + t;
      if (level > 1) {
        at.y += max(pic.size.y >> 1u, 1);
      }
      if (level > 2) {
        at += vec2i(two.x, two.y - (two.y >> u32(level - 3)) + level - 3);
      }
    }
    var s = textureLoad(graph_pictures, at, select(pic.layer.x, pic.layer.y, level > 0), 0);
    if (repeat == 2u && any(i != own)) {
      s.a = 0.0;
    }
    if (!data) {
      s = vec4f(g_linear(s.rgb) * s.a, s.a);
    }
    sum += w * s;
  }
  return sum;
}
fn g_unit(axis: u32) -> vec3f {
  return vec3f(f32(axis == 0u), f32(axis == 1u), f32(axis == 2u));
}
// The side of the box a surface facing `n` along `axis` shows, u to the right and v up as seen from outside.
fn g_side(p: vec3f, axis: u32, back: bool) -> GFace {
  var u = vec3f(select(1.0, -1.0, back), 0.0, 0.0);
  var v = vec3f(0.0, 0.0, 1.0);
  if (axis == 0u) {
    u = vec3f(0.0, select(1.0, -1.0, back), 0.0);
  } else if (axis == 1u) {
    u = vec3f(select(-1.0, 1.0, back), 0.0, 0.0);
  } else {
    v = vec3f(0.0, 1.0, 0.0);
  }
  return GFace(u, v, vec2f(dot(p, u), dot(p, v)));
}
// Around `axis`, the middle of the picture to the front (the top for y). A repeated picture is stretched to a whole
// number of turns so it meets itself.
fn g_round(p: vec3f, axis: u32, half: vec3f, width: f32, repeat: u32, ball: bool) -> GFace {
  let a = g_unit(axis);
  let front = select(vec3f(0.0, -1.0, 0.0), vec3f(0.0, 0.0, 1.0), axis == 1u);
  let side = cross(a, front);
  let up = dot(p, a);
  let out = p - a * up;
  let angle = atan2(dot(out, side), dot(out, front));
  let wide = half * (1.0 - a);
  var r = max(max(wide.x, max(wide.y, wide.z)), 1e-3);
  let u = normalize(-front * sin(angle) + side * cos(angle));
  var v = a;
  var y = up;
  if (ball) {
    r = max(r, dot(half, a));
    let l = max(length(p), 1e-6);
    y = r * asin(clamp(up / l, -1.0, 1.0));
    v = cross(p / l, u);
  }
  var x = angle * r;
  if (repeat < 2u) {
    let step = 1.0 + f32(repeat);
    let turns = max(step * round(G_TAU * r / (width * step)), step);
    x = angle / G_TAU * turns * width;
  }
  return GFace(u, v, vec2f(x, y));
}
// The picture by the body's own coordinates, `k` and `s` as g_picture has them. The turn goes as glTF turns a texture.
fn g_carried(n: vec3f, pic: GPic, k: vec4f, s: vec4f, repeat: u32, sharp: bool, data: bool, bends: bool) -> vec4f {
  let turn = g_dir(k.y);
  let size = vec2f(s.w, s.y);
  let at = (g_uv + vec2f(dot(g_step, g_uv_x), dot(g_step, g_uv_y))) * size;
  let uv = vec2f(turn.x * at.x + turn.y * at.y, turn.x * at.y - turn.y * at.x) + k.zw;
  if (pic.levels == 0) {
    if (bends) { return vec4f(g_unturned(n), 1.0); }
    let c = vec2i(floor(uv * 8.0));
    return vec4f(vec3f(select(0.18, 0.42, ((c.x + c.y) & 1) == 0)), 1.0);
  }
  let x = g_uv_x * size.x;
  let y = g_uv_y * size.y;
  let along = turn.x * x + turn.y * y;
  let down = turn.x * y - turn.y * x;
  let texels = g_foot * max(length(along) * f32(pic.size.x), length(down) * f32(pic.size.y));
  let lod = clamp(log2(max(texels, 1e-6)), 0.0, f32(max(pic.levels - 1, 0)));
  let t = g_sample(pic, uv, lod, repeat, sharp, data);
  if (!bends) {
    return vec4f(select(t.rgb / max(t.a, 1e-5), t.rgb, data), t.a);
  }
  var slope = (t.xy * 2.0 - 1.0) / max(t.z * 2.0 - 1.0, 0.1) * s.z * t.a;
  if (repeat == 1u) {
    slope *= select(vec2f(1.0), vec2f(-1.0), (vec2i(floor(uv)) & vec2i(1)) == vec2i(1));
  }
  // The way the picture's right goes on the surface, and its up, which a mirrored half has on the other side.
  var right = cross(down, n);
  right *= sign(dot(right, along));
  var up = cross(n, right);
  up *= -sign(dot(up, down));
  let l = length(right);
  let bend = select(vec3f(0.0), (right * slope.x + up * slope.y) / max(l, 1e-20), l > 1e-20);
  return vec4f(g_unturned(normalize(n + bend)), 1.0);
}
// `k` is (width, turn, offset x, offset y) and `s` (settings, blend, normal strength), the settings packed as
// shader_program.rs picture_settings does. A width below 0 stands for the body's own coordinates: `k` then ends in
// the shift along u and v, and `s` holds how often the picture repeats along v and u in y and w. Gives the color with
// its alpha, or the bent normal of a normal map.
fn g_picture(p0: vec3f, n: vec3f, k: vec4f, id: i32, s: vec4f, center: vec3f, half: vec3f) -> vec4f {
  let bits = u32(s.x);
  let carried = k.x < 0.0;
  let way = bits & 3u;
  let axis = min((bits >> 2u) & 3u, 2u);
  let repeat = (bits >> 4u) & 3u;
  let sharp = (bits & 64u) != 0u;
  let data = (bits & 128u) != 0u;
  let bends = (bits & 256u) != 0u;
  let width = max(abs(k.x), 0.01);
  let pic = g_pic(id);
  if (carried && !g_flat && abs(g_uv.x) < G_BARE) {
    return g_carried(n, pic, k, s, repeat, sharp, data, bends);
  }
  let shift = select(k.zw, vec2f(0.0), carried);
  let blend = select(s.y, 0.2, carried);
  let tall = width * f32(max(pic.size.y, 1)) / f32(max(pic.size.x, 1));
  let p = p0 - center;
  // How squarely the surface faces each side, cut off past the blend. A cylinder has its wall and its ends.
  let a = g_unit(axis);
  let side = (bits >> 9u) & 3u;
  let facing = dot(n, a);
  if (!g_flat && side != 0u && select(facing, -facing, side == 2u) <= 0.0001) {
    if (bends) { return vec4f(g_unturned(n), 1.0); }
    return vec4f(0.0);
  }
  let cap = abs(facing);
  var w = abs(n);
  if (way == 2u) {
    w = vec3f(sqrt(max(1.0 - cap * cap, 0.0)), cap, 0.0);
  }
  w = max(w - max(w.x, max(w.y, w.z)) + max(blend, 2e-3), vec3f(0.0));
  if ((way & 1u) == 1u || g_flat) {
    w = vec3f(1.0, 0.0, 0.0);
  }
  w /= w.x + w.y + w.z;
  let turn = g_dir(k.y);
  let sides = select(select(3u, 2u, way == 2u), 1u, w.x >= 1.0);
  let lod = clamp(log2(max(g_foot * f32(pic.size.x) / width, 1e-6)), 0.0, f32(max(pic.levels - 1, 0)));
  var sum = vec4f(0.0);
  var bend = vec3f(0.0);
  for (var j = 0u; j < sides; j++) {
    let part = w[j];
    if (part <= 0.0) {
      continue;
    }
    var f: GFace;
    if (g_flat) {
      f = GFace(vec3f(1.0, 0.0, 0.0), vec3f(0.0, G_SQUARE), vec2f(p.x, p.y / g_tilt()));
    } else if (way >= 2u && j == 0u) {
      f = g_round(p, axis, half, width, repeat, way == 3u);
    } else {
      let along = select(j, axis, way > 0u);
      f = g_side(p, along, dot(n, g_unit(along)) < 0.0);
    }
    let q = f.at - shift;
    let uv = vec2f(dot(q, turn) / width + 0.5, 0.5 - (q.y * turn.x - q.x * turn.y) / tall);
    if (pic.levels == 0) {
      if (side != 0u && any(abs(uv - vec2f(0.5)) > vec2f(0.5))) { continue; }
      let c = vec2i(floor(uv * 8.0));
      sum += part * vec4f(vec3f(select(0.18, 0.42, ((c.x + c.y) & 1) == 0)), 1.0);
      continue;
    }
    let t = g_sample(pic, uv, lod, repeat, sharp, data);
    sum += part * t;
    if (bends) {
      var slope = (t.xy * 2.0 - 1.0) / max(t.z * 2.0 - 1.0, 0.1) * s.z * t.a;
      if (repeat == 1u) {
        slope *= select(vec2f(1.0), vec2f(-1.0), (vec2i(floor(uv)) & vec2i(1)) == vec2i(1));
      }
      let along = (f.u * turn.x + f.v * turn.y) * slope.x + (f.v * turn.x - f.u * turn.y) * slope.y;
      bend += part * (along - n * dot(n, along));
    }
  }
  if (bends) {
    return vec4f(g_unturned(normalize(n + bend)), 1.0);
  }
  if (data) {
    return sum;
  }
  return vec4f(sum.rgb / max(sum.a, 1e-5), sum.a);
}

// The outputs with `normal` the one to shade with: a normal map's, or `n`, tilted by the bump from the height a step
// to either side along the surface. One call site in a loop of a length only known at run time, see g_sample.
fn graph_surface(p: vec3f, n: vec3f, v: vec3f) -> GraphOut {
  let t1 = normalize(select(cross(n, vec3f(0.0, 0.0, 1.0)), cross(n, vec3f(0.0, 1.0, 0.0)), abs(n.z) > 0.9));
  let t2 = cross(n, t1);
  let e = 0.01;
  var o: GraphOut;
  var g = vec3f(0.0);
  // The same for the height of the coat, in slot 17, which bends the coat's own normal in slot 16.
  var coat = vec3f(0.0);
  var raised = false;
  var top = 0.0;
  var steps = 1u;
  g_driven = 0u;
  for (var i = 0u; i < steps; i++) {
    g_step = select(vec3f(0.0), select(t2, t1, i == 1u), i > 0u) * e;
    let s = graph_run(p + g_step, n, v);
    if (i > 0u) {
      g += (s.height.x - o.height.x) / e * select(t2, t1, i == 1u);
      coat += (g_drive[17].x - top) / e * select(t2, t1, i == 1u);
      continue;
    }
    o = s;
    if (o.normal.w <= 0.0) {
      o.normal = vec4f(n, 1.0);
    }
    raised = graph_drives(17u);
    top = g_drive[17].x;
    steps = select(1u, 3u, o.height.y > 0.0 || raised);
  }
  g_step = vec3f(0.0);
  if (o.height.y > 0.0) {
    o.normal = vec4f(normalize(o.normal.xyz - o.height.y * g), 1.0);
  }
  if (raised) {
    g_drive[16] = vec4f(normalize(select(n, g_drive[16].xyz, graph_drives(16u)) - coat), 1.0);
    g_driven |= 1u << 16u;
  }
  return o;
}

// What the last graph_surface gave the Material node's other inputs, a bit of g_driven for each slot set, the slots
// as shader_program.rs PARAMS lists them.
var<private> g_drive: array<vec4f, 18>;
var<private> g_driven: u32;
fn graph_param(slot: u32, value: vec4f) {
  let i = min(slot, 17u);
  // A step off the place for a bump asks for heights only.
  if (i != 17u && any(g_step != vec3f(0.0))) { return; }
  g_drive[i] = value;
  g_driven |= 1u << i;
}
fn graph_drives(slot: u32) -> bool {
  return (g_driven & (1u << slot)) != 0u;
}
fn graph_or(slot: u32, own: f32) -> f32 {
  return select(own, g_drive[slot].x, graph_drives(slot));
}
fn graph_or3(slot: u32, own: vec3f) -> vec3f {
  return select(own, g_drive[slot].rgb, graph_drives(slot));
}
// The way the coat faces where the graph gives it its own, else `n`, the one of the surface under it.
fn graph_coat(n: vec3f) -> vec3f {
  return graph_or3(16u, n);
}
// The light a surface of color `base` gives off: a value drives its strength, a color the light itself.
fn graph_glow(base: vec3f, own: vec3f) -> vec3f {
  return graph_or3(9u, select(own, base * g_drive[7].x, graph_drives(7u)));
}
