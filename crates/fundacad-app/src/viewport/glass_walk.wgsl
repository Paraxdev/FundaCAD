// Realtime glass as the tracer sees it: every glass surface under a pixel is peeled into layers (refract.rs), and the
// eye ray bends from surface to surface through them, takes the glass's color over the way it really goes and reads
// the solid scene, the floor's shadow or the backdrop where it leaves.

struct Medium {
  // paint, w: IOR
  paint: vec4<f32>,
  // linear absorption color, w: the distance it takes, 0 for none
  absorb: vec4<f32>,
  // x: roughness, y: the opacity of a half opaque body, 0 for glass; its color is absorb and paint what it lets by
  finish: vec4<f32>,
}

struct Walk {
  // the glass bodies' box, lo.w: 1 when solids are drawn, hi.w: 1 when the layers hold skins
  lo: vec4<f32>,
  hi: vec4<f32>,
  solid_lo: vec4<f32>,
  solid_hi: vec4<f32>,
  // depth along the view over the glass box, 0 to 1
  plane: vec4<f32>,
  media: array<Medium, 128>,
}

// Array layers 0 and 1: eight depths near to far, the low bit 1 for a back face. Layer 2: the solids' depth, its high
// and low 16 bits. Layers 3 and 4 are there with hi.w alone: the nearest surface's skin and its normal, then the
// skins of the next two.
@group(3) @binding(2) var layers: texture_2d_array<u32>;
// Octahedral normal in 12 bits each, medium in the top 8.
@group(3) @binding(3) var layer_normals: texture_2d_array<u32>;
@group(3) @binding(4) var<uniform> walk: Walk;
// fs_glass_ray's picture, w: the nearest surface's depth over the glass box, negative for a back face, 0 for none.
@group(3) @binding(5) var walked: texture_2d<f32>;
// The layer before, and the walk again beside it, for the peels.
@group(3) @binding(30) var peeled: texture_depth_2d;
@group(3) @binding(31) var<uniform> peel_walk: Walk;
@group(3) @binding(32) var peel_cmp: sampler_comparison;

const NO_LAYER: u32 = 65535u;
const GLASS_EVENTS: i32 = 6;
const GLASS_STEPS: f32 = 16.0;
const SOLID_STEPS: i32 = 14;
const GLASS_BISECT: i32 = 5;
// rooms.rs keeps the tracer's key and fill to a disc of this angular radius.
const DISC: f32 = 0.01745;

struct LayerIn {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(2) @interpolate(flat) medium: u32,
  @location(3) lift: vec3<f32>,
  @location(4) uv: vec2<f32>,
}

@vertex
fn vs_glass_layer(
  @location(0) position: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(3) mask: f32,
  @location(5) lift: f32,
  @location(6) uv: vec2<f32>,
  @builtin(instance_index) medium: u32,
) -> LayerIn {
  let world = placed(position + body.offset.xyz * mask);
  let n = vec3<f32>(dot(body.place[0].xyz, normal), dot(body.place[1].xyz, normal), dot(body.place[2].xyz, normal));
  return LayerIn(u.view_proj * vec4<f32>(world, 1.0), world, n, medium, n * lift, uv);
}

struct LayerOut {
  @location(0) depth: vec4<u32>,
  @location(1) normal: vec4<u32>,
  @builtin(frag_depth) z: f32,
}

fn layer_depth(s: f32) -> u32 {
  return u32(clamp(s, 0.0, 1.0) * 32766.0) * 2u;
}

fn glass_layer(in: LayerIn, front: bool) -> LayerOut {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  let q = layer_depth(dot(peel_walk.plane, vec4<f32>(in.world, 1.0))) + select(1u, 0u, front);
  let z = f32(q + 1u) / 65536.0;
  let size = textureDimensions(peeled);
  // GLSL cannot load a depth texture, so it is compared, half a step early as the depths are whole steps.
  let before = textureSampleCompareLevel(peeled, peel_cmp, in.clip.xy / vec2<f32>(size), z - 0.5 / 65536.0);
  if (size.x > 1u && before > 0.5) {
    discard;
  }
  let e = vec2<u32>(round((oct(normalize(in.normal)) * 0.5 + 0.5) * 4095.0));
  let packed = e.x | (e.y << 12u) | (min(in.medium, 127u) << 24u);
  return LayerOut(vec4<u32>(q), vec4<u32>(packed), z);
}

@fragment
fn fs_glass_layer(in: LayerIn, @builtin(front_facing) front: bool) -> LayerOut {
  return glass_layer(in, front);
}

struct SkinOut {
  @location(0) depth: vec4<u32>,
  @location(1) normal: vec4<u32>,
  @location(2) skin: vec4<u32>,
  @builtin(frag_depth) z: f32,
}

// A layer with its own color, roughness and, on the nearest, normal, where those are not one for the whole body.
@fragment
fn fs_glass_skin(in: LayerIn, @builtin(front_facing) front: bool) -> SkinOut {
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
  g_lift = in.lift;
  graph_carried(in.world, in.normal, in.uv);
  let l = glass_layer(in, front);
  let s = surface_at(in.world, normalize(in.normal), to_eye(in.world), foot);
  let c = vec3<u32>(round(sqrt(clamp(s.base * s.cavity, vec3<f32>(0.0), vec3<f32>(1.0))) * 255.0));
  let rough = u32(round(clamp(select(body.finish.y, s.rough, worn()), 0.0, 1.0) * 255.0));
  let skin = vec2<u32>(c.r | (c.g << 8u), c.b | (rough << 8u));
  let n = vec2<u32>(round((oct(normalize(s.n)) * 0.5 + 0.5) * 65535.0));
  let nearest = textureDimensions(peeled).x <= 1u;
  return SkinOut(l.depth, l.normal, vec4<u32>(skin, select(skin, n, nearest)), l.z);
}

// `m` where a surface has a skin of its own.
fn skinned(medium: Medium, skin: vec2<u32>, there: bool) -> Medium {
  var m = medium;
  if (there) {
    let c = vec3<f32>(vec3<u32>(skin.x & 255u, skin.x >> 8u, skin.y & 255u)) / 255.0;
    // A half opaque body keeps its color in absorb.
    if (m.finish.y > 0.0) {
      m.absorb = vec4<f32>(c * c, m.absorb.w);
    } else {
      m.paint = vec4<f32>(c * c, m.paint.w);
      m.finish.x = f32(skin.y >> 8u) / 255.0;
    }
  }
  return m;
}

// The medium of the surface kept at `layer` of a texel. Past the third the skin is taken from the nearest surface when
// that is the same body's.
fn layer_medium(texel: vec2<i32>, layer: i32, packed: u32) -> Medium {
  let m = walk.media[packed >> 24u];
  if (walk.hi.w < 0.5) {
    return m;
  }
  if (layer == 1 || layer == 2) {
    let s = textureLoad(layers, texel, 4, 0);
    return skinned(m, select(s.xy, s.zw, layer == 2), true);
  }
  let own = layer == 0 || (textureLoad(layer_normals, texel, 0, 0).x >> 24u) == (packed >> 24u);
  return skinned(m, textureLoad(layers, texel, 3, 0).xy, own);
}

@fragment
fn fs_glass_solid(in: Varying) -> @location(0) vec4<u32> {
  let b = bitcast<u32>(in.clip.z);
  return vec4<u32>(b >> 16u, b & 65535u, 0u, 0u);
}

// The eye ray's bend at a surface, exact for a dielectric. eta is the IOR it leaves over the one it enters.
fn glass_fresnel(ci: f32, eta: f32) -> f32 {
  let s2 = eta * eta * (1.0 - ci * ci);
  if (s2 >= 1.0) {
    return 1.0;
  }
  let ct = sqrt(1.0 - s2);
  let rs = (eta * ci - ct) / (eta * ci + ct);
  let rp = (ci - eta * ct) / (ci + eta * ct);
  return 0.5 * (rs * rs + rp * rp);
}

fn box_span(p: vec3<f32>, d: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec2<f32> {
  let inv = 1.0 / select(d, vec3<f32>(1e-7), abs(d) < vec3<f32>(1e-7));
  let a = (lo - p) * inv;
  let b = (hi - p) * inv;
  let near = min(a, b);
  let far = max(a, b);
  return vec2<f32>(max(max(near.x, near.y), max(near.z, 0.0)), min(far.x, min(far.y, far.z)));
}

// A ray in clip space, so a step costs no matrix.
struct ScreenRay {
  c0: vec4<f32>,
  c1: vec4<f32>,
  s0: f32,
  s1: f32,
  size: vec2<f32>,
}

fn screen_ray(p: vec3<f32>, d: vec3<f32>) -> ScreenRay {
  return ScreenRay(
    u.view_proj * vec4<f32>(p, 1.0),
    u.view_proj * vec4<f32>(d, 0.0),
    dot(walk.plane, vec4<f32>(p, 1.0)),
    dot(walk.plane.xyz, d),
    vec2<f32>(textureDimensions(layers)),
  );
}

fn ray_ndc(r: ScreenRay, t: f32) -> vec3<f32> {
  let c = r.c0 + r.c1 * t;
  return c.xyz / max(c.w, 1e-6);
}

fn ray_texel(r: ScreenRay, ndc: vec3<f32>) -> vec2<i32> {
  return vec2<i32>(floor((ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * r.size));
}

// x: how many glass bodies the ray is inside at t, y: how many surfaces lie before it.
fn glass_at(r: ScreenRay, t: f32) -> vec2<i32> {
  let at = ray_texel(r, ray_ndc(r, t));
  let s = r.s0 + r.s1 * t;
  if (s <= 0.0 || any(at < vec2<i32>(0)) || any(at >= vec2<i32>(r.size))) {
    return vec2<i32>(0);
  }
  let q = vec4<u32>(layer_depth(s));
  let a = textureLoad(layers, at, 0, 0);
  var before = select(vec4<i32>(0), vec4<i32>(1), a < q);
  var n = vec2<i32>(dot(before, vec4<i32>(1) - 2 * vec4<i32>(a & vec4<u32>(1u))), dot(before, vec4<i32>(1)));
  if (n.y == 4) {
    let b = textureLoad(layers, at, 1, 0);
    before = select(vec4<i32>(0), vec4<i32>(1), b < q);
    n += vec2<i32>(dot(before, vec4<i32>(1) - 2 * vec4<i32>(b & vec4<u32>(1u))), dot(before, vec4<i32>(1)));
  }
  return n;
}

struct GlassHit {
  t: f32,
  normal: vec3<f32>,
  medium: Medium,
  hit: bool,
}

fn layer_normal(packed: u32) -> vec3<f32> {
  return unoct(vec2<f32>(f32(packed & 4095u), f32((packed >> 12u) & 4095u)) / 4095.0 * 2.0 - 1.0);
}

// The surface the ray crosses near t, from the four texels round it: each holds a point and a normal, and the ray
// meets the planes through them. One texel alone would bend a round wall in steps. A ray inside leaves by a face
// turned along it, whichever side of that the eye sees.
fn surface_near(r: ScreenRay, p: vec3<f32>, d: vec3<f32>, t: f32, slack: f32, inside: bool) -> GlassHit {
  let ndc = ray_ndc(r, t);
  let at = (ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * r.size - vec2<f32>(0.5);
  let base = floor(at);
  let part = at - base;
  let s = r.s0 + r.s1 * t;
  let q = f32(layer_depth(s));
  var depths: array<f32, 4>;
  var packed: array<u32, 4>;
  var at_layer: array<i32, 4>;
  var best = 1e9;
  var chosen = -1;
  for (var c = 0; c < 4; c++) {
    let texel = vec2<i32>(base) + vec2<i32>(c & 1, c >> 1u);
    var near = 1e9;
    for (var k = 0; k < 2; k++) {
      let layer = textureLoad(layers, texel, k, 0);
      if (layer.x == NO_LAYER || all(layer == vec4<u32>(0u))) {
        break;
      }
      let normals = textureLoad(layer_normals, texel, k, 0);
      for (var i = 0; i < 4 && layer[i] != NO_LAYER; i++) {
        let far = abs(f32(layer[i]) - q) + select(4000.0, 0.0, (dot(layer_normal(normals[i]), d) > 0.0) == inside);
        if (far < near) {
          near = far;
          depths[c] = f32(layer[i] >> 1u) / 32766.0;
          packed[c] = normals[i];
          at_layer[c] = 4 * k + i;
        }
      }
      if (layer.w == NO_LAYER) {
        break;
      }
    }
    if (near < best) {
      best = near;
      chosen = c;
    }
  }
  if (chosen < 0) {
    return GlassHit(t, -d, walk.media[0], false);
  }
  let row_x = vec3<f32>(u.view_proj[0].x, u.view_proj[1].x, u.view_proj[2].x);
  let row_y = vec3<f32>(u.view_proj[0].y, u.view_proj[1].y, u.view_proj[2].y);
  let w = max(r.c0.w + r.c1.w * t, 1e-6);
  let across = row_x * (2.0 * w / (r.size.x * dot(row_x, row_x)));
  let down = row_y * (-2.0 * w / (r.size.y * dot(row_y, row_y)));
  let deep = walk.plane.xyz / dot(walk.plane.xyz, walk.plane.xyz);
  let lead = layer_normal(packed[chosen]);
  var n = lead * 1e-4;
  var sum = 0.0;
  var shift = 0.0;
  for (var c = 0; c < 4; c++) {
    let nc = layer_normal(packed[c]);
    // Another face or another body beyond an edge stays out.
    if (dot(nc, lead) < 0.85 || (packed[c] >> 24u) != (packed[chosen] >> 24u) || abs(dot(nc, d)) < 1e-3) {
      continue;
    }
    let corner = vec2<f32>(f32(c & 1), f32(c >> 1u));
    let weight = mix(1.0 - part.x, part.x, corner.x) * mix(1.0 - part.y, part.y, corner.y);
    let to = across * (corner.x - part.x) + down * (corner.y - part.y) + deep * (depths[c] - s);
    n += nc * weight;
    shift += weight * dot(to, nc) / dot(d, nc);
    sum += weight;
  }
  let medium = layer_medium(vec2<i32>(base) + vec2<i32>(chosen & 1, chosen >> 1u), at_layer[chosen], packed[chosen]);
  let moved = clamp(shift / max(sum, 1e-4), -slack, slack);
  return GlassHit(max(t + moved, 0.0), normalize(n), medium, true);
}

// The next surface along the ray: out of the glass it is in, or into the next one.
fn glass_next(p: vec3<f32>, d: vec3<f32>, inside: bool) -> GlassHit {
  // Wide of the box, a flat side on it would end the ray before or past its surface by chance.
  let pad = vec3<f32>(length(walk.hi.xyz - walk.lo.xyz) * 0.01);
  let span = box_span(p, d, walk.lo.xyz - pad, walk.hi.xyz + pad);
  var miss = GlassHit(max(box_span(p, d, walk.lo.xyz, walk.hi.xyz).y, 0.0), -d, walk.media[0], false);
  if (span.y <= span.x) {
    return miss;
  }
  let r = screen_ray(p, d);
  let reach = span.y - span.x;
  // Clear of the surface just left, whose own depth the ray still shares.
  let clear = span.x + length(walk.hi.xyz - walk.lo.xyz) * 4e-4;
  var t0 = clear;
  var n0 = glass_at(r, t0);
  // At a grazing bend the ray still reads as on the side it came from, until it does not there is nothing to meet.
  var settled = (n0.x > 0) == inside;
  // A texel's layers hold every surface over it, so a ray needs steps only for the pixels it moves across.
  let across = length((ray_ndc(r, span.y).xy - ray_ndc(r, clear).xy) * 0.5 * r.size);
  let steps = i32(clamp(across / r.size.y * 60.0, 8.0, GLASS_STEPS));
  for (var i = 1; i <= steps; i++) {
    let k = f32(i) / f32(steps);
    let t1 = clear + reach * k * sqrt(k);
    let n1 = glass_at(r, t1);
    let turned = (n1.x > 0) != inside;
    if (settled && (turned || n1.y != n0.y)) {
      var a = t0;
      var b = t1;
      var nb = n1;
      for (var j = 0; j < GLASS_BISECT; j++) {
        let m = 0.5 * (a + b);
        let nm = glass_at(r, m);
        if ((nm.x > 0) != inside || (!turned && nm.y != n0.y)) {
          b = m;
          nb = nm;
        } else {
          a = m;
        }
      }
      if ((nb.x > 0) != inside) {
        let h = surface_near(r, p, d, 0.5 * (a + b), reach * 0.02, inside);
        // One the ray moves away from is the surface just left, read a texel off.
        if ((dot(h.normal, d) > 0.0) == inside) {
          return h;
        }
        settled = false;
      }
    }
    settled = settled || !turned;
    t0 = t1;
    n0 = n1;
  }
  return miss;
}

fn solid_z(at: vec2<i32>) -> f32 {
  let s = textureLoad(layers, at, 2, 0).xy;
  if (s.x == NO_LAYER) {
    return 2.0;
  }
  return bitcast<f32>((s.x << 16u) | s.y);
}

// Where the ray meets a solid face the eye sees. One that leaves for good and passes behind a solid has the last seen
// spot before it, what it meets there is hidden.
fn solid_hit(p: vec3<f32>, d: vec3<f32>, most: f32) -> f32 {
  if (walk.lo.w < 0.5) {
    return -1.0;
  }
  // Wide of the box, a face on its side would be met at the first step or missed by rounding.
  let pad = (walk.solid_hi.xyz - walk.solid_lo.xyz) * 0.01 + vec3<f32>(1e-4);
  let span = box_span(p, d, walk.solid_lo.xyz - pad, walk.solid_hi.xyz + pad);
  let end = min(span.y, most);
  if (end <= span.x) {
    return -1.0;
  }
  let r = screen_ray(p, d);
  let row_z = vec3<f32>(u.view_proj[0].z, u.view_proj[1].z, u.view_proj[2].z);
  let row_w = vec3<f32>(u.view_proj[0].w, u.view_proj[1].w, u.view_proj[2].w);
  var t0 = span.x;
  // On a face the texel's own depth lies to either side by chance, and a start far under one fails the jump test below.
  var over = true;
  var last = -1.0;
  for (var i = 1; i <= SOLID_STEPS; i++) {
    let t1 = mix(span.x, end, f32(i) / f32(SOLID_STEPS));
    let c = ray_ndc(r, t1);
    let under = c.z > solid_z(ray_texel(r, c));
    if (over && under) {
      var a = t0;
      var b = t1;
      for (var j = 0; j < GLASS_BISECT; j++) {
        let m = 0.5 * (a + b);
        let cm = ray_ndc(r, m);
        if (cm.z > solid_z(ray_texel(r, cm))) {
          b = m;
        } else {
          a = m;
        }
      }
      // Passing behind a silhouette jumps in depth, a face met does not.
      let cb = ray_ndc(r, b);
      let deep = length(row_z - row_w * cb.z) / max(r.c0.w + r.c1.w * b, 1e-6);
      if (cb.z - solid_z(ray_texel(r, cb)) < deep * (length(walk.solid_hi.xyz - walk.solid_lo.xyz) * 0.01 + (t1 - t0) * 0.1)) {
        return b;
      }
      let ca = ray_ndc(r, a);
      if (last < 0.0 && most > 1e8 && solid_z(ray_texel(r, ca)) < 2.0) {
        // A pixel short of the silhouette, so the picture there holds none of it.
        last = max(a - (b - a) / max(length((cb.xy - ca.xy) * 0.5 * r.size), 0.1), 1e-4);
      }
    }
    over = !under;
    t0 = t1;
  }
  return last;
}

// The tone mapped scene copy as light again, `spread` the width of a rough glass's cone there.
fn behind_at(p: vec3<f32>, spread: f32) -> vec4<f32> {
  let c = u.view_proj * vec4<f32>(p, 1.0);
  let uv = c.xy / max(c.w, 1e-6) * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  let across = length(vec3<f32>(u.view_proj[0].x, u.view_proj[1].x, u.view_proj[2].x)) / max(c.w, 1e-6);
  let px = spread * across * 0.5 * f32(textureDimensions(behind).x);
  return textureSampleLevel(behind, behind_smp, uv, clamp(log2(max(px, 1.0)), 0.0, f32(textureNumLevels(behind)) - 1.0));
}

// The lens an orthographic view gives the room, fixed by the pixel the ray began at as the tracer has it.
var<private> fan: vec3<f32>;

fn lens_fan(ndc: vec2<f32>) -> vec3<f32> {
  if (u.view_axis.w < 0.5) {
    return vec3<f32>(0.0);
  }
  let m = transpose(u.view_proj);
  let across = length(m[1].xyz) / length(m[0].xyz);
  return studio.back.w * (ndc.x * across * normalize(m[0].xyz) + ndc.y * normalize(m[1].xyz));
}

fn backdrop_light(d: vec3<f32>, rough: f32) -> vec3<f32> {
  if (studio.lamp_count.w < 0.5) {
    return unneutral(studio.back.rgb);
  }
  return shown_room(normalize(d + fan), rough) * u.light.x;
}

// What a ray that left the glass for good comes to.
fn open_light(p: vec3<f32>, d: vec3<f32>, rough: f32, gone: f32) -> vec3<f32> {
  let t = solid_hit(p, d, 1e9);
  let wide = rough * rough;
  if (t > 0.0) {
    let s = behind_at(p + d * t, wide * (gone + t));
    return unneutral(s.rgb + (1.0 - s.a) * studio.back.rgb);
  }
  let sky = backdrop_light(d, rough);
  // A body standing on the floor leaves its rays on it, a hair to either side.
  let above = p.z - studio.floor.z + length(walk.hi.xyz - walk.lo.xyz) * 2e-3;
  if (d.z > -1e-3 || above < 0.0) {
    return sky;
  }
  let drop = max((studio.floor.z - p.z) / d.z, 0.0);
  let q = p + d * drop;
  let c = u.view_proj * vec4<f32>(q, 1.0);
  let ndc = c.xyz / max(c.w, 1e-6);
  var lit = 1.0;
  if (all(abs(ndc.xy) < vec2<f32>(1.0))) {
    let at = vec2<i32>((ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * vec2<f32>(textureDimensions(layers)));
    if (solid_z(at) > ndc.z) {
      let s = behind_at(q, wide * (gone + drop));
      let l = vec3<f32>(0.2126, 0.7152, 0.0722);
      let bare = behind_pixel(q);
      lit = min(dot(s.rgb + (1.0 - s.a) * bare, l) / max(dot(bare, l), 1e-4), 1.0);
    } else {
      lit = 1.0 - floor_shade(q, floor_missing(q, lamp_spin(vec2<f32>(at))).x);
    }
  }
  return unneutral(neutral(sky) * lit);
}

// The key and fill as discs the glass mirrors or lets through, no narrower than the pixel sees, so none sparkles.
fn disc_light(d: vec3<f32>, foot: vec3<f32>, rough: f32) -> vec3<f32> {
  let wide = max(DISC, max(length(foot), rough * rough));
  // Where the bend turns too fast to hold a light, the smear would outshine the glass.
  let kept = 1.0 - smoothstep(0.05, 0.15, length(foot));
  let sum = studio.key.w * lobe(d, studio.key.xyz, wide) + studio.fill.w * lobe(d, studio.fill.xyz, wide);
  return vec3<f32>(sum * kept * u.light.x);
}

fn lobe(d: vec3<f32>, l: vec3<f32>, wide: f32) -> f32 {
  let off = length(d - l) / wide;
  return (1.0 - smoothstep(0.7, 1.3, off)) / (PI * wide * wide);
}

struct Walked {
  light: vec3<f32>,
  // what is left of the ray that leaves, and where it goes
  rest: vec3<f32>,
  dir: vec3<f32>,
}

// A half opaque body behind the nearest surface, lit without shadows.
fn pane_light(color: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
  let lit = max(dot(n, studio.key.xyz), 0.0) * studio.key.w + max(dot(n, studio.fill.xyz), 0.0) * studio.fill.w;
  return color * (vec3<f32>(lit / PI) + sh_light(n)) * u.light.x;
}

fn absorbed(m: Medium, t: f32) -> vec3<f32> {
  if (m.absorb.w <= 0.0) {
    return vec3<f32>(1.0);
  }
  return pow(max(m.absorb.rgb, vec3<f32>(1e-4)), vec3<f32>(t / m.absorb.w));
}

// A rough surface's facet for this pixel and frame, as the tracer draws one a sample. The still view's accumulation
// and the moving view's filter average them.
fn facet(n: vec3<f32>, d: vec3<f32>, rough: f32, px: vec2<f32>, k: i32) -> vec3<f32> {
  if (rough < 0.05) {
    return n;
  }
  let seq = u.light.w + f32(k) * 7.0;
  let ign = fract(52.9829189 * fract(dot(px + f32(k) * 5.588, vec2<f32>(0.06711056, 0.00583715))));
  let other = fract(52.9829189 * fract(dot(px.yx + 31.7 + f32(k) * 3.21, vec2<f32>(0.06711056, 0.00583715))));
  let turn = 2.0 * PI * fract(ign + seq * 0.7548777);
  let pick = fract(other + seq * 0.5698403) * 0.97;
  let a = rough * rough;
  let slope = a * sqrt(pick / (1.0 - pick));
  let side = normalize(cross(n, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.7)));
  let h = normalize(n + slope * (cos(turn) * side + sin(turn) * cross(n, side)));
  return select(n, h, dot(h, d) < -0.02);
}

fn glass_walk(start: vec3<f32>, d0: vec3<f32>, n0: vec3<f32>, medium: Medium, px: vec2<f32>) -> Walked {
  var m = medium;
  var p = start;
  var rough = m.finish.x;
  let h0 = facet(n0, d0, rough, px, 0);
  // The pixel's own pane is mixed in by fs_glass_walk.
  let tint = select(m.paint.rgb, vec3<f32>(1.0), m.finish.y > 0.0);
  var out = Walked(vec3<f32>(0.0), tint * (1.0 - glass_fresnel(max(-dot(d0, h0), 0.0), 1.0 / m.paint.w)), d0);
  var d = normalize(refract(d0, h0, 1.0 / m.paint.w));
  var inside = true;
  var gone = 0.0;
  for (var i = 0; i < GLASS_EVENTS; i++) {
    let h = glass_next(p, d, inside);
    if (!inside && !h.hit) {
      break;
    }
    let solid = solid_hit(p, d, select(0.0, h.t, h.hit || inside));
    if (solid > 0.0) {
      let s = behind_at(p + d * solid, rough * rough * (gone + solid) * 0.5);
      if (inside) {
        out.rest *= absorbed(m, solid);
      }
      out.light += out.rest * unneutral(s.rgb + (1.0 - s.a) * studio.back.rgb);
      out.rest = vec3<f32>(0.0);
      return out;
    }
    if (inside) {
      out.rest *= absorbed(m, h.t);
    }
    if (max(out.rest.r, max(out.rest.g, out.rest.b)) < 0.004) {
      return out;
    }
    p += d * h.t;
    gone += h.t;
    var n = select(h.normal, -h.normal, dot(h.normal, d) > 0.0);
    if (inside) {
      n = facet(n, d, select(m.finish.x, h.medium.finish.x, h.hit), px, i + 1);
      let r = refract(d, n, m.paint.w);
      if (dot(r, r) < 1e-6) {
        d = reflect(d, n);
        continue;
      }
      let f = glass_fresnel(-dot(d, n), m.paint.w);
      // What the inside mirrors has more surfaces to pass, a lamp's whole light there would outshine the glass.
      out.light += out.rest * f * absorbed(m, h.t) * min(backdrop_light(reflect(d, n), rough), vec3<f32>(1.0));
      out.rest *= 1.0 - f;
      d = normalize(r);
      inside = false;
      if (!h.hit) {
        break;
      }
    } else {
      m = h.medium;
      rough = max(rough, m.finish.x);
      n = facet(n, d, m.finish.x, px, i + 1);
      let f = glass_fresnel(-dot(d, n), 1.0 / m.paint.w);
      out.light += out.rest * f * backdrop_light(reflect(d, n), rough);
      if (m.finish.y > 0.0) {
        out.light += out.rest * m.finish.y * pane_light(m.absorb.rgb, n);
      }
      out.rest *= m.paint.rgb * (1.0 - f);
      d = normalize(refract(d, n, 1.0 / m.paint.w));
      inside = true;
    }
  }
  out.dir = d;
  out.light += out.rest * open_light(p, d, rough, gone);
  return out;
}

// The world point under a pixel at a depth over the glass box.
fn layer_point(ndc: vec2<f32>, s: f32) -> vec3<f32> {
  let mid = 0.5 * (walk.lo.xyz + walk.hi.xyz);
  let at = mid + walk.plane.xyz * ((s - dot(walk.plane, vec4<f32>(mid, 1.0))) / dot(walk.plane.xyz, walk.plane.xyz));
  let c = u.view_proj * vec4<f32>(at, 1.0);
  let row_x = vec3<f32>(u.view_proj[0].x, u.view_proj[1].x, u.view_proj[2].x);
  let row_y = vec3<f32>(u.view_proj[0].y, u.view_proj[1].y, u.view_proj[2].y);
  let by = ndc * c.w - c.xy;
  return at + row_x * (by.x / dot(row_x, row_x)) + row_y * (by.y / dot(row_y, row_y));
}

@vertex
fn vs_glass_ray(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

// Whether any surface under a pixel is glass and not a half opaque body.
fn any_glass(at: vec2<i32>) -> bool {
  for (var k = 0; k < 2; k++) {
    let l = textureLoad(layers, at, k, 0);
    let n = textureLoad(layer_normals, at, k, 0);
    for (var i = 0; i < 4 && l[i] != NO_LAYER; i++) {
      if (walk.media[n[i] >> 24u].finish.y <= 0.0) {
        return true;
      }
    }
    if (l.w == NO_LAYER) {
      break;
    }
  }
  return false;
}

// The walk once a pixel, a dense mesh would repeat it in every triangle's quads.
@fragment
fn fs_glass_ray(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  let nearest = textureLoad(layers, vec2<i32>(at.xy), 0, 0).x;
  let packed = textureLoad(layer_normals, vec2<i32>(at.xy), 0, 0).x;
  // A back face first is an eye inside the glass, or a hole.
  let front = nearest != NO_LAYER && (nearest & 1u) == 0u;
  // Half opaque bodies with no glass under them blend over the scene as they are, red -1 says so.
  let bare = front && walk.media[packed >> 24u].finish.y > 0.0 && !any_glass(vec2<i32>(at.xy));
  let there = front && !bare;
  var c = vec3<f32>(0.0);
  var mirrored = vec3<f32>(0.0);
  var last = vec3<f32>(0.0);
  var f = 0.0;
  var rest = vec3<f32>(0.0);
  var rough = 0.0;
  let s = f32(nearest >> 1u) / 32766.0;
  if (there) {
    let ndc = at.xy / vec2<f32>(textureDimensions(layers)) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    fan = lens_fan(ndc);
    let world = layer_point(ndc, s);
    let v = to_eye(world);
    var flat_n = layer_normal(packed);
    if (walk.hi.w > 0.5) {
      flat_n = unoct(vec2<f32>(textureLoad(layers, vec2<i32>(at.xy), 3, 0).zw) / 65535.0 * 2.0 - 1.0);
    }
    let n = normalize(flat_n + v * max(0.02 - dot(flat_n, v), 0.0));
    let m = layer_medium(vec2<i32>(at.xy), 0, packed);
    rough = m.finish.x;
    let w = glass_walk(world, -v, n, m, at.xy);
    let h = facet(n, -v, rough, at.xy, 0);
    f = glass_fresnel(max(dot(h, v), 0.0), 1.0 / m.paint.w);
    c = w.light + f * open_light(world, reflect(-v, h), rough, 0.0);
    mirrored = reflect(-v, select(h, n, rough < 0.05));
    last = w.dir;
    // The floor takes the ray before it reaches a light.
    rest = select(w.rest, vec3<f32>(0.0), w.dir.z < 0.0);
  }
  // Scattered rays carry their own width.
  let own = select(1.0, 0.0, rough >= 0.05);
  let turn = fwidth(last) * own;
  c += f * disc_light(mirrored, fwidth(mirrored) * own, rough) + rest * disc_light(last, turn, rough);
  if (bare) {
    return vec4<f32>(-1.0, -1.0, -1.0, max(s, 1e-3));
  }
  if (!there) {
    return vec4<f32>(0.0, 0.0, 0.0, select(-max(s, 1e-3), 0.0, nearest == NO_LAYER));
  }
  return vec4<f32>(neutral(c), max(s, 1e-3));
}

@fragment
fn fs_glass_walk(given: Varying) -> @location(0) vec4<f32> {
  let foot = print_foot(given.world);
  let in = drawn(given);
  let at = vec2<i32>(in.clip.xy);
  var w = textureLoad(walked, at, 0);
  // A triangle's rim covers samples of a pixel whose middle it misses.
  for (var k = 0; k < 4 && w.a == 0.0; k++) {
    w = textureLoad(walked, at + vec2<i32>(select(-1, 1, k == 1) * i32(k < 2), select(-1, 1, k == 3) * i32(k > 1)), 0);
  }
  let s = dot(walk.plane, vec4<f32>(in.world, 1.0));
  let clipping = dot(u.clip.xyz, u.clip.xyz) > 0.0;
  // A cut body shows its inside, but not its farther folds over the nearest.
  if (clipping && w.a != 0.0 && body.glow.z >= 0.5 && s > abs(w.a) + 0.004) {
    discard;
  }
  let bent = w.a <= 0.0 || body.glow.z < 0.5 || body.selected.w > 0.5 || clipping || w.r < 0.0;
  if (bent && bent_hidden(in)) {
    discard;
  }
  // Glass writes no depth, so edges stay visible through it, and the walk from the nearest face covers the rest.
  if (!bent && (dot(in.normal, to_eye(in.world)) <= 0.0 || s > w.a + 0.004)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(encode(behind_pixel(in.world)), 1.0);
  }
  // One call for every way on, as drivers compile the whole surface again for each.
  let own = body.optics.x < 1.0 || body.graph.x > 0.0 || studio.lamp_count.x > 0.5 || emitters_on() || body.finish.z > 0.0;
  var lit = Lit(vec3<f32>(0.0), vec3<f32>(0.0));
  if (bent || own) {
    lit = studio_lit(in, foot, 1.0, vec4<f32>(0.0), vec3<f32>(0.0));
  }
  if (bent) {
    return bent_glass(in, lit.room + lit.own);
  }
  if (body.optics.x <= 0.0) {
    let n = glass_normal(in);
    let v = to_eye(in.world);
    let rough = max(body.finish.y, 0.0525);
    let k = (max(body.optics.y, 1.0) - 1.0) / (max(body.optics.y, 1.0) + 1.0);
    let mirror = env_brdf(vec3<f32>(k * k), max(dot(n, v), 0.0), rough) * env_light(reflect(-v, n), rough) * u.light.x;
    let a = body.optics.w;
    return vec4<f32>(encode(neutral(a * (lit.room + lit.own) + (1.0 - a) * mirror) + (1.0 - a) * w.rgb), 1.0);
  }
  var seen = w.rgb;
  if (own) {
    seen = neutral(mix(lit.room, unneutral(seen), shown.trans) + lit.own);
  }
  if (body.optics.w < 1.0) {
    let b = textureLoad(behind, at, 0);
    seen = mix(b.rgb + (1.0 - b.a) * studio.back.rgb, seen, body.optics.w);
  }
  return vec4<f32>(encode(seen), 1.0);
}
