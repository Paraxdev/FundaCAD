// Appended to shader.wgsl: the Render workspace's lit bodies and the shadow catcher floor (studio_look.rs).

struct Studio {
  key_view_proj: mat4x4<f32>,
  contact_view_proj: mat4x4<f32>,
  sh: array<vec4<f32>, 9>,
  key: vec4<f32>,
  fill: vec4<f32>,
  floor: vec4<f32>,
  params: vec4<f32>,
  catcher: vec4<f32>,
  back: vec4<f32>,
  lamp_count: vec4<f32>,
  lamps: array<vec4<f32>, 192>,
}

@group(2) @binding(0) var<uniform> studio: Studio;
@group(2) @binding(1) var key_map: texture_depth_2d;
@group(2) @binding(2) var key_cmp: sampler_comparison;
@group(2) @binding(3) var contact_map: texture_2d<f32>;
@group(2) @binding(4) var contact_smp: sampler;
@group(2) @binding(5) var env_map: texture_2d<f32>;
@group(2) @binding(6) var env_smp: sampler;
@group(2) @binding(7) var ao_map: texture_2d<f32>;
// shadow.wgsl fs_sky: the share of the sky the model hides from each floor point, over the contact map's square.
@group(2) @binding(8) var sky_map: texture_2d<f32>;
@group(2) @binding(9) var glass_map: texture_depth_2d;

// lamp_shadows.rs LampShadowUniforms.
struct LampShadows {
  view_proj: array<mat4x4<f32>, 12>,
  slot: array<vec4<f32>, 64>,
  fit: array<vec4<f32>, 64>,
  info: vec4<f32>,
}

@group(2) @binding(10) var<uniform> lamp_shadow: LampShadows;
@group(2) @binding(11) var lamp_maps: texture_depth_2d_array;
// reflect.rs: what this pixel's reflected ray met, pre gain, and how far to trust it in w.
@group(2) @binding(12) var ssr_map: texture_2d<f32>;
// reflect.rs: the model seen through the catcher floor, as the target holds it.
@group(2) @binding(13) var mirror_map: texture_2d<f32>;
// bounce.rs: the light the surfaces near this pixel send it, pre gain.
@group(2) @binding(16) var bounce_map: texture_2d<f32>;
// bounce.rs: the probes' L1 SH, a column each, rows red, green, blue and the room's visibility.
@group(2) @binding(17) var probe_map: texture_2d<f32>;

// bounce.rs GridUniform.
struct ProbeGrid {
  lo: vec4<f32>,
  step: vec4<f32>,
  dims: vec4<f32>,
}

@group(2) @binding(18) var<uniform> probe_grid: ProbeGrid;

// The share of the key clear glass holds back.
const GLASS_SHADOW: f32 = 0.25;

const PI: f32 = 3.14159265;
// studio_env.rs MIPS - 1: the env map's last mip holds roughness 1.
const ENV_LOD: f32 = 6.0;

// The room as studio_env.rs bakes it, sharp at roughness 0 and blurred by GGX toward 1.
fn env_light(d: vec3<f32>, rough: f32) -> vec3<f32> {
  // The room still bakes off the UI thread: the SH room stands in for a few frames, as FC1's reflections land late.
  if (studio.lamp_count.y < 0.5) {
    return sh_light(d);
  }
  let uv = vec2<f32>(atan2(d.y, d.x) / (2.0 * PI) + 0.5 + studio.lamp_count.z, acos(clamp(d.z, -1.0, 1.0)) / PI);
  return textureSampleLevel(env_map, env_smp, uv, rough * ENV_LOD).rgb;
}

// The room in a stretched highlight: the lobe is cut along its stretch into five equal shares of its facets, each
// read as a round one that reaches to the next.
fn env_stretched(n: vec3<f32>, v: vec3<f32>, way: vec3<f32>, ab: vec2<f32>) -> vec3<f32> {
  let rough = sqrt(max(ab.y, 0.4 * ab.x));
  var sum = vec4<f32>(0.0);
  for (var i = 0u; i < 5u; i++) {
    let share = 0.4 * f32(i) - 0.8;
    let h = normalize(n + way * (ab.x * share / sqrt(1.0 - share * share)));
    let l = reflect(-v, h);
    let nl = max(dot(n, l), 0.0);
    sum += vec4<f32>(env_light(l, rough), 1.0) * nl;
  }
  return sum.rgb / max(sum.w, 1e-4);
}

// rooms.rs hemi_at by the height in FundaCAD 1's up axis.
const HEMI_GROUND: vec3<f32> = vec3<f32>(0.002759, 0.003369, 0.004053);
const HEMI_SKY: vec3<f32> = vec3<f32>(0.099503, 0.125740, 0.190986);

// The room as it stands behind the model, with the hemisphere the reflections leave out.
fn shown_room(d: vec3<f32>, rough: f32) -> vec3<f32> {
  let light = env_light(d, rough);
  if (studio.lamp_count.w < 1.5 || studio.lamp_count.y < 0.5) {
    return light;
  }
  let turn = 2.0 * PI * studio.lamp_count.z;
  return light + mix(HEMI_GROUND, HEMI_SKY, 0.5 + 0.5 * (d.y * cos(turn) + d.x * sin(turn)));
}

// What shows behind the model at a point on the screen. An orthographic view has one ray direction, so it looks
// through the lens env_backdrop.rs gives it.
fn behind_pixel(world: vec3<f32>) -> vec3<f32> {
  if (studio.lamp_count.w < 0.5) {
    return studio.back.rgb;
  }
  var d = -to_eye(world);
  if (u.view_axis.w > 0.5) {
    let m = transpose(u.view_proj);
    let c = u.view_proj * vec4<f32>(world, 1.0);
    let across = length(m[1].xyz) / length(m[0].xyz);
    d += studio.back.w * (c.x * across * normalize(m[0].xyz) + c.y * normalize(m[1].xyz));
  }
  return neutral(shown_room(normalize(d), 0.0) * u.light.x);
}

// three's DFGApprox (Karis), MeshPhysicalMaterial's scale and bias of f0 for the environment's reflection.
fn env_brdf(f0: vec3<f32>, nv: f32, rough: f32) -> vec3<f32> {
  let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
  let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
  let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
  return f0 * ab.x + vec3<f32>(ab.y);
}

fn sh_light(d: vec3<f32>) -> vec3<f32> {
  let x = d.x;
  let y = d.y;
  let z = d.z;
  var c = studio.sh[0].rgb * 0.282095;
  c += studio.sh[1].rgb * (0.488603 * y);
  c += studio.sh[2].rgb * (0.488603 * z);
  c += studio.sh[3].rgb * (0.488603 * x);
  c += studio.sh[4].rgb * (1.092548 * x * y);
  c += studio.sh[5].rgb * (1.092548 * y * z);
  c += studio.sh[6].rgb * (0.315392 * (3.0 * z * z - 1.0));
  c += studio.sh[7].rgb * (1.092548 * x * z);
  c += studio.sh[8].rgb * (0.546274 * (x * x - y * y));
  return max(c, vec3<f32>(0.0));
}

// How much of the key reaches `world`, 3x3 compared taps for a soft edge as scene.ts key.shadow.radius gives.
// params.x is 0 with no key map, 1 with one for the catcher alone and 2 when the bodies cast shadows on each other too.
fn key_lit(world: vec3<f32>, n: vec3<f32>, need: f32) -> f32 {
  return key_past(world, n, need, GLASS_SHADOW);
}

// The catcher keeps the whole shadow of the glass as the tracer's does, its bodies' shares would leave clear glass
// floating.
// Its edge softens with the height of what casts it, as under a soft box, so a tall part leaves no second outline.
fn floor_key_lit(world: vec3<f32>, spin: f32) -> f32 {
  if (studio.params.x < 0.5 || studio.key.w <= 0.0 || studio.key.z <= 0.0) {
    return 1.0;
  }
  let m = studio.key_view_proj;
  let p = m * vec4<f32>(world + vec3<f32>(0.0, 0.0, studio.params.y * 1.5), 1.0);
  let uv = p.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (p.z <= 0.0006 || p.z > 1.0) {
    return 1.0;
  }
  let per_mm = 0.5 * vec2<f32>(length(vec3<f32>(m[0].x, m[1].x, m[2].x)), length(vec3<f32>(m[0].y, m[1].y, m[2].y)));
  let depth = length(vec3<f32>(m[0].z, m[1].z, m[2].z));
  let size = vec2<f32>(textureDimensions(key_map));
  let search = studio.floor.w * KEY_SEARCH * per_mm;
  var above = 0.0;
  var found = 0.0;
  for (var i = 0; i < KEY_BLOCKERS; i++) {
    let t = clamp(uv + select(lamp_tap(i, KEY_BLOCKERS, spin), vec2<f32>(0.0), i == 0) * search, vec2<f32>(0.0), vec2<f32>(0.9999));
    let at = (floor(t * size) + 0.5) / size;
    if (key_open(at, p.z - 0.0006) < 0.5) {
      // Bisected as lamp_lit does it, by the logarithm so the shadow stays sharp where the model touches the floor.
      var lo = log2(0.0006);
      var hi = log2(p.z);
      for (var b = 0; b < KEY_BISECT; b++) {
        let mid = 0.5 * (lo + hi);
        if (key_open(at, p.z - exp2(mid)) < 0.5) {
          lo = mid;
        } else {
          hi = mid;
        }
      }
      above += exp2(0.5 * (lo + hi));
      found += 1.0;
    }
  }
  if (found < 0.5) {
    return 1.0;
  }
  let wide = max(min(above / found / depth * KEY_SPREAD, studio.floor.w * KEY_SEARCH), studio.params.y * 1.5) * per_mm;
  var lit = 0.0;
  for (var i = 0; i < KEY_TAPS; i++) {
    let at = uv + lamp_tap(i, KEY_TAPS, spin) * wide;
    if (any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0))) {
      lit += 1.0;
    } else {
      lit += key_open(at, p.z - 0.0006);
    }
  }
  return lit / f32(KEY_TAPS);
}

// The key's soft box: how much its shadow widens over a distance, how far it is looked for in floor half sides.
const KEY_SPREAD: f32 = 0.2;
const KEY_SEARCH: f32 = 0.12;
const KEY_BLOCKERS: i32 = 12;
const KEY_BISECT: i32 = 4;
const KEY_TAPS: i32 = 20;

fn key_open(at: vec2<f32>, z: f32) -> f32 {
  return textureSampleCompareLevel(key_map, key_cmp, at, z) * textureSampleCompareLevel(glass_map, key_cmp, at, z);
}

fn key_past(world: vec3<f32>, n: vec3<f32>, need: f32, glass: f32) -> f32 {
  if (studio.params.x < need) {
    return 1.0;
  }
  // scene.ts normalBias: flat CAD faces need a world space nudge off themselves.
  let p = studio.key_view_proj * vec4<f32>(world + n * studio.params.y * 1.5, 1.0);
  let ndc = p.xyz / p.w;
  let uv = ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z > 1.0) {
    return 1.0;
  }
  let texel = 1.0 / vec2<f32>(textureDimensions(key_map));
  var lit = 0.0;
  var clear = 0.0;
  for (var i = -1; i <= 1; i++) {
    for (var j = -1; j <= 1; j++) {
      let o = vec2<f32>(f32(i), f32(j)) * texel * 1.5;
      lit += textureSampleCompareLevel(key_map, key_cmp, uv + o, ndc.z - 0.0006);
      clear += textureSampleCompareLevel(glass_map, key_cmp, uv + o, ndc.z - 0.0006);
    }
  }
  return lit / 9.0 * (1.0 - glass * (1.0 - clear / 9.0));
}

fn ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, f0: vec3<f32>, rough: f32) -> vec3<f32> {
  let h = normalize(l + v);
  let nl = max(dot(n, l), 0.0);
  let nv = max(dot(n, v), 1e-3);
  let nh = max(dot(n, h), 0.0);
  let a = rough * rough;
  let a2 = a * a;
  let dn = nh * nh * (a2 - 1.0) + 1.0;
  let d = a2 / (PI * dn * dn);
  let g = 0.5 / max(nl * sqrt(a2 + (1.0 - a2) * nv * nv) + nv * sqrt(a2 + (1.0 - a2) * nl * nl), 1e-6);
  let f = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
  return d * g * f;
}

const SHEEN_OF_BASE = 4u;
// The lobes of the surface being lit beyond ggx and Lambert, which studio_lit sets: the highlight's way and its
// roughness along and across it, 0 for round, its strength, the sheen's color and exponent, and the chalk with the
// color it is of.
struct Lobes { way: vec3<f32>, ab: vec2<f32>, gloss: f32, sheen: vec3<f32>, se: f32, color: vec3<f32>, chalk: f32 }
var<private> lobes: Lobes;

fn highlight(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, f0: vec3<f32>, rough: f32) -> vec3<f32> {
  if (lobes.ab.x <= 0.0) {
    return ggx(n, v, l, f0, rough) * lobes.gloss;
  }
  let nl = dot(n, l);
  if (nl <= 0.0) {
    return vec3<f32>(0.0);
  }
  let nv = max(dot(n, v), 1e-3);
  let h = normalize(l + v);
  let side = cross(n, lobes.way);
  let ab = lobes.ab;
  let q = vec2<f32>(dot(h, lobes.way), dot(h, side)) / ab;
  let nh = dot(n, h);
  let k = dot(q, q) + nh * nh;
  let gv = vec2<f32>(dot(v, lobes.way), dot(v, side)) * ab;
  let gl = vec2<f32>(dot(l, lobes.way), dot(l, side)) * ab;
  let g = 1.0 / ((nv + sqrt(nv * nv + dot(gv, gv))) * (nl + sqrt(nl * nl + dot(gl, gl))));
  let f = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
  return f * (g * lobes.gloss / (PI * ab.x * ab.y * k * k));
}

// `diffuse` as light from l finds it, the sheen over it.
fn soft(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, diffuse: vec3<f32>) -> vec3<f32> {
  var c = diffuse;
  if (lobes.chalk <= 0.0 && lobes.se <= 0.0) {
    return c;
  }
  let nl = max(dot(n, l), 0.0);
  let nv = max(dot(n, v), 1e-3);
  if (lobes.chalk > 0.0) {
    c *= chalk(lobes.color, lobes.chalk, nl, nv, dot(l, v));
  }
  if (lobes.se > 0.0) {
    let s = cross(n, normalize(l + v));
    c += PI * lobes.sheen * sheen_lobe(dot(s, s), nl, nv, lobes.se);
  }
  return c;
}

// What a face adds of its own, the material's colour times its Emission as bodyFinish.ts sets three's emissive.
fn emission() -> vec3<f32> {
  if (!worn()) {
    return vec3<f32>(0.0);
  }
  return body.paint.rgb * body.finish.z;
}

struct LampIn {
  l: vec3<f32>,
  e: vec3<f32>,
}

// studio_lamps.rs `pack` adds 4 to the kind of a lamp no reflection shows.
fn lamp_kind(a: vec4<f32>) -> f32 {
  return select(a.w, a.w - 4.0, a.w > 3.5);
}

// W/sr over mm squared turned to metres squared, a sun as its W/m².
fn lamp_in(i: i32, world: vec3<f32>) -> LampIn {
  let a = studio.lamps[i * 3];
  let b = studio.lamps[i * 3 + 1];
  let aim = studio.lamps[i * 3 + 2];
  var l = a.xyz;
  var e = b.rgb;
  let kind = lamp_kind(a);
  if (kind < 2.5) {
    let to = a.xyz - world;
    let d = max(length(to) * 0.001, 0.001);
    l = to / max(length(to), 1e-4);
    e = e / (d * d);
    if (kind > 0.5 && kind < 1.5) {
      e = e * smoothstep(b.w, max(aim.w, b.w + 1e-4), dot(-l, aim.xyz));
    } else if (kind > 1.5) {
      e = e * max(dot(-l, aim.xyz), 0.0);
    }
  }
  return LampIn(l, e);
}

// Tap k of n on a golden angle spiral over the unit disc, turned by `spin`. An array of taps indexed in a loop
// fails to compile under FXC on DX12.
fn lamp_tap(k: i32, n: i32, spin: f32) -> vec2<f32> {
  let a = f32(k) * 2.39996 + spin;
  return vec2<f32>(cos(a), sin(a)) * sqrt((f32(k) + 0.5) / f32(n));
}

const LAMP_SEARCH: i32 = 6;
const LAMP_BISECT: i32 = 5;
const LAMP_TAPS: i32 = 12;
// Caps how far a huge lamp's taps spread, as a share of the way to the lamp.
const LAMP_REACH: f32 = 0.5;

// u.light.w is the still frame index, so the accumulation averages the tap noise away.
fn lamp_spin(frag: vec2<f32>) -> f32 {
  let ign = fract(52.9829189 * fract(dot(floor(frag), vec2<f32>(0.06711056, 0.00583715))));
  return 6.2831853 * fract(ign + u.light.w * 0.618034);
}

// A map depth as mm from the lamp, from a sun's near plane.
fn lamp_depth(z: f32, fit: vec4<f32>, ortho: bool) -> f32 {
  if (ortho) {
    return z * fit.y;
  }
  return fit.x * fit.y / (fit.y - z * (fit.y - fit.x));
}

fn lamp_ndc(d: f32, fit: vec4<f32>, ortho: bool) -> f32 {
  if (ortho) {
    return d / fit.y;
  }
  return fit.y * (d - fit.x) / ((fit.y - fit.x) * max(d, 1e-6));
}

// Faces in lamp_shadows.rs CUBE_AXES order.
fn cube_face(d: vec3<f32>) -> i32 {
  let a = abs(d);
  if (a.x >= a.y && a.x >= a.z) {
    return select(1, 0, d.x > 0.0);
  }
  if (a.y >= a.z) {
    return select(3, 2, d.y > 0.0);
  }
  return select(5, 4, d.z > 0.0);
}

// One tap of a lamp's shadow. Blockers are told by their share of the way from the lamp to the receiver.
struct LampTap {
  uv: vec2<f32>,
  layer: i32,
  // The map depth in mm of the whole way, and the share at which the way meets the receiver's own plane.
  depth: f32,
  plane: f32,
}

fn lamp_layer(slot: vec4<f32>, d: vec3<f32>) -> i32 {
  return i32(slot.x) + select(0, cube_face(d), slot.y > 1.5);
}

// The way `v` from lamp i to the receiver `q`, moved by `off` at the receiver. Each tap picks its own cube face, so
// a soft shadow runs on over the edge between two.
fn lamp_tap_at(i: i32, q: vec3<f32>, v: vec3<f32>, off: vec3<f32>, n: vec3<f32>, dr: f32) -> LampTap {
  let slot = lamp_shadow.slot[i];
  let ortho = slot.w > 0.5;
  let layer = lamp_layer(slot, v + off);
  let p = lamp_shadow.view_proj[layer] * vec4<f32>(q + off, 1.0);
  let uv = p.xy / max(p.w, 1e-6) * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  let facing = dot(v, n);
  let met = dot(v + off, n);
  var plane = 1.0;
  if (ortho) {
    plane = 1.0 - dot(off, n) / select(min(facing, -1e-4), max(facing, 1e-4), facing > 0.0);
  } else if (facing * met > 0.0) {
    plane = facing / met;
  }
  return LampTap(uv, layer, select(p.w, dr, ortho), plane);
}

// lamp_shadow.info.x means what key_lit's params.x does.
fn lamp_lit(i: i32, world: vec3<f32>, n: vec3<f32>, need: f32, spin: f32) -> f32 {
  let slot = lamp_shadow.slot[i];
  if (lamp_shadow.info.x < need || slot.x < 0.0) {
    return 1.0;
  }
  let fit = lamp_shadow.fit[i];
  let ortho = slot.w > 0.5;
  let lamp = studio.lamps[i * 3].xyz;
  let m = lamp_shadow.view_proj[lamp_layer(slot, world - lamp)];
  let texel = fit.w * select((m * vec4<f32>(world, 1.0)).w, 1.0, ortho);
  let q = world + n * texel * 1.5;
  let p = m * vec4<f32>(q, 1.0);
  if (p.w <= 0.0) {
    return 1.0;
  }
  let ndc = p.xyz / p.w;
  let uv = ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z > 1.0 || ndc.z < 0.0) {
    return 1.0;
  }
  let dr = lamp_depth(ndc.z, fit, ortho);
  let v = select(q - lamp, -lamp * dr, ortho);
  let way = max(length(v), 1e-4);
  let axis = v / way;
  let across = normalize(cross(axis, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(axis.z) > 0.9)));
  let down = cross(axis, across);
  let front = 1.0 - texel / max(dr, 1e-4);
  let size = slot.z;
  let fine = texel * 1.5;
  var radius = fine;
  if (size > 0.0) {
    var search = size * dr;
    if (!ortho) {
      search = size * (dr - fit.x) / max(fit.x, 1e-6);
    }
    search = clamp(search, texel * 2.0, max(way * LAMP_REACH, texel * 2.0));
    let side = f32(textureDimensions(lamp_maps).x);
    var sum = 0.0;
    var count = 0.0;
    for (var k = 0; k < LAMP_SEARCH; k++) {
      // Denser towards the middle, so both a near blocker and a far one are found.
      let share = (f32(k) + 0.5) / f32(LAMP_SEARCH);
      let t = lamp_tap(k, LAMP_SEARCH, spin) * sqrt(share) * search;
      let tap = lamp_tap_at(i, q, v, across * t.x + down * t.y, n, dr);
      // GLSL can neither load a depth texture nor give it a second sampler, so the blocker depth is bisected with
      // compares at the texel centre.
      let st = (floor(clamp(tap.uv, vec2<f32>(0.0), vec2<f32>(0.99999)) * side) + 0.5) / side;
      var hi = min(tap.plane, 1.0) * front;
      let zref = lamp_ndc(hi * tap.depth, fit, ortho);
      if (textureSampleCompareLevel(lamp_maps, key_cmp, st, tap.layer, zref) < 0.5) {
        var lo = 0.0;
        for (var b = 0; b < LAMP_BISECT; b++) {
          let mid = 0.5 * (lo + hi);
          let z = lamp_ndc(mid * tap.depth, fit, ortho);
          if (textureSampleCompareLevel(lamp_maps, key_cmp, st, tap.layer, z) < 0.5) {
            hi = mid;
          } else {
            lo = mid;
          }
        }
        let at = 0.5 * (lo + hi);
        // A blocker the lamp is too small to be hidden by counts little.
        let w = clamp(lamp_spread(at, size, dr, ortho) / max(length(t), 1e-6), 1e-3, 1.0);
        sum += at * w;
        count += w;
      }
    }
    if (count == 0.0) {
      return 1.0;
    }
    radius = clamp(lamp_spread(sum / count, size, dr, ortho), fine, max(way * LAMP_REACH, fine));
  }
  var lit = 0.0;
  for (var k = 0; k < LAMP_TAPS; k++) {
    let t = lamp_tap(k, LAMP_TAPS, spin) * radius;
    let tap = lamp_tap_at(i, q, v, across * t.x + down * t.y, n, dr);
    // Only what lies on a way from the receiver to the lamp's own disc hides it, so no slanted face shades itself.
    let wide = max(length(t) - fine, 0.0);
    var cone = 1.0 - wide / max(size * dr, 1e-6);
    if (!ortho) {
      cone = size / max(size + wide, 1e-6);
      if (size <= 0.0) {
        cone = 1.0;
      }
    }
    let ref_depth = min(min(tap.plane, 1.0) * front, cone) * tap.depth;
    lit += textureSampleCompareLevel(lamp_maps, key_cmp, tap.uv, tap.layer, lamp_ndc(ref_depth, fit, ortho));
  }
  return lit / f32(LAMP_TAPS);
}

// How far round the way to the lamp a blocker at the share `at` of it still hides a part of the lamp, in mm.
fn lamp_spread(at: f32, size: f32, dr: f32, ortho: bool) -> f32 {
  if (ortho) {
    return size * dr * (1.0 - at);
  }
  return size * (1.0 - at) / max(at, 1e-4);
}

// A sharper finish would show the corners of a glowing body's box, so what no march saw reflects no sharper than this.
const BOX_ROUGH: f32 = 0.3;

// The share of a finish's reflection reflect.wgsl marches, by reflect.rs ROUGH_FULL, ROUGH_NONE and MOVING_ROUGH.
fn marched(rough: f32) -> f32 {
  let r = select(vec2<f32>(0.1, 0.2), vec2<f32>(0.25, 0.5), u.light.w > 0.5);
  return 1.0 - smoothstep(r.x, r.y, rough);
}

fn lamp_light(
  n: vec3<f32>,
  v: vec3<f32>,
  world: vec3<f32>,
  geo: vec3<f32>,
  diffuse: vec3<f32>,
  f0: vec3<f32>,
  rough: f32,
  spin: f32,
  ssr: vec4<f32>,
) -> vec3<f32> {
  var c = vec3<f32>(0.0);
  let shaded = body.selected.z < 0.5;
  var lt = ltc_setup(n, v, rough, f0);
  lt.f *= lobes.gloss;
  let f = lt.f;
  for (var i = 0; i < i32(studio.lamp_count.x); i++) {
    let li = lamp_in(i, world);
    let mirrored = select(1.0, 0.0, studio.lamps[i * 3].w > 3.5);
    let under = soft(n, v, li.l, diffuse);
    lt.f = f * mirrored;
    let sized = area_lamp(i, world, lt, under);
    if (sized.w > 0.5) {
      if (shaded && max(sized.r, max(sized.g, sized.b)) > 0.0) {
        c += sized.rgb * lamp_lit(i, world, geo, 1.5, spin);
      } else {
        c += sized.rgb;
      }
      continue;
    }
    let nl = max(dot(n, li.l), 0.0);
    if (nl <= 0.0 || max(li.e.r, max(li.e.g, li.e.b)) <= 0.0) {
      continue;
    }
    var lit = 1.0;
    if (shaded) {
      lit = lamp_lit(i, world, geo, 1.5, spin);
    }
    c += (highlight(n, v, li.l, f0, rough) * mirrored + under / PI) * li.e * nl * lit;
  }
  lt.f = f;
  if (emitters_on() && rough < BOX_ROUGH) {
    lt = ltc_setup(n, v, BOX_ROUGH, f0);
    lt.f *= lobes.gloss;
  }
  return c + emitters_light(world, lt, soft(n, v, n, diffuse), ssr, 1.0 - marched(rough));
}

// ao.rs: how open the solid surface at this pixel is to the room, converged over the still frames.
fn ao_at(frag: vec2<f32>) -> f32 {
  // ao.rs caps the buffers' size, so a large frame reads them stretched.
  let size = vec2<i32>(textureDimensions(ao_map));
  let at = vec2<i32>(frag * vec2<f32>(size) / u.line.zw);
  return textureLoad(ao_map, clamp(at, vec2<i32>(0), size - 1), 0).r;
}

fn ssr_at(frag: vec2<f32>) -> vec4<f32> {
  let size = vec2<i32>(textureDimensions(ssr_map));
  let at = vec2<i32>(frag * vec2<f32>(size) / u.line.zw);
  return textureLoad(ssr_map, clamp(at, vec2<i32>(0), size - 1), 0);
}

fn bounce_at(frag: vec2<f32>) -> vec3<f32> {
  let size = vec2<i32>(textureDimensions(bounce_map));
  let at = vec2<i32>(frag * vec2<f32>(size) / u.line.zw);
  return textureLoad(bounce_map, clamp(at, vec2<i32>(0), size - 1), 0).rgb;
}

fn probe_sh(c: vec4<f32>, n: vec3<f32>) -> f32 {
  return 0.282095 * c.x + 0.325735 * (c.y * n.y + c.z * n.z + c.w * n.x);
}

// bounce.rs `sample`: the probes' light round `n` at `p`, irradiance over pi, the room's visibility in w.
fn volume_light(p: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
  if (probe_grid.lo.w < 0.5) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let dims = vec3<i32>(probe_grid.dims.xyz);
  let at = (p + n * probe_grid.step.w - probe_grid.lo.xyz) / probe_grid.step.xyz;
  let base = clamp(vec3<i32>(floor(at)), vec3<i32>(0), dims - 2);
  let f = clamp(at - vec3<f32>(base), vec3<f32>(0.0), vec3<f32>(1.0));
  var sum = vec4<f32>(0.0);
  var weights = 0.0;
  for (var k = 0u; k < 8u; k++) {
    let o = vec3<i32>(vec3<u32>(k & 1u, (k >> 1u) & 1u, (k >> 2u) & 1u));
    let c = base + o;
    let i = c.x + dims.x * (c.y + dims.y * c.z);
    let vis = textureLoad(probe_map, vec2<i32>(i, 3), 0);
    if (vis.x < 0.0) {
      continue;
    }
    let t = select(vec3<f32>(1.0) - f, f, o == vec3<i32>(1));
    let to = probe_grid.lo.xyz + vec3<f32>(c) * probe_grid.step.xyz - p;
    var facing = 1.0;
    if (length(to) > 1e-6) {
      facing = (dot(normalize(to), n) + 1.0) * 0.5;
    }
    let w = max(t.x * t.y * t.z, 1e-3) * (facing * facing + 0.05);
    let light = vec4<f32>(
      probe_sh(textureLoad(probe_map, vec2<i32>(i, 0), 0), n),
      probe_sh(textureLoad(probe_map, vec2<i32>(i, 1), 0), n),
      probe_sh(textureLoad(probe_map, vec2<i32>(i, 2), 0), n),
      probe_sh(vis, n),
    );
    sum += light * w;
    weights += w;
  }
  if (weights <= 1e-5) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let s = sum / weights;
  return vec4<f32>(max(s.rgb, vec3<f32>(0.0)), clamp(s.w, 0.0, 1.0));
}

// bounce.rs sets it on for the probes' own capture, which sees no hover and no probes.
override BOUNCE_CAPTURE: bool = false;

// Lagarde's specular occlusion: a rough lobe is shadowed like the diffuse, a sharp one only at grazing occlusion.
fn spec_occlusion(nv: f32, ao: f32, rough: f32) -> f32 {
  return clamp(pow(nv + ao, exp2(-16.0 * rough - 1.0)) - 1.0 + ao, 0.0, 1.0);
}

// f0 with the body's thin film on it, as seen at the cosine nv.
fn filmed(f0: vec3<f32>, nv: f32) -> vec3<f32> {
  if (body.film.x <= 0.0) {
    return f0;
  }
  return film_f0(film(nv, body.film.x, body.film.y, f0), nv);
}

@group(2) @binding(19) var graph_pictures: texture_2d_array<f32>;

// The mm a pixel covers, taken at the top of the entry point like print_foot.
fn graph_foot(world: vec3<f32>) -> f32 {
  return max(length(dpdx(world)), length(dpdy(world)));
}

// How far a Displacement moved the point, which the graph reads where the surface was.
var<private> g_lift: vec3<f32>;

// How the body's own coordinates grow along the surface in the world, graph_at hands them on in the graph's space.
var<private> world_uv_x: vec3<f32>;
var<private> world_uv_y: vec3<f32>;

fn graph_carried(world: vec3<f32>, normal: vec3<f32>, uv: vec2<f32>) {
  let n = normalize(normal);
  let px = dpdx(world);
  let py = dpdy(world);
  let ux = dpdx(uv);
  let uy = dpdy(uv);
  let rx = cross(py, n);
  let ry = cross(n, px);
  let det = dot(px, rx);
  g_uv = uv;
  let k = select(0.0, 1.0 / det, abs(det) > 1e-20 && abs(uv.x) < G_BARE);
  world_uv_x = (ux.x * rx + uy.x * ry) * k;
  world_uv_y = (ux.y * rx + uy.y * ry) * k;
}

// Readies the graph for the point, first in each entry point. A moved surface can turn a side to the eye that its own
// normal turns away, so there the normal leans until both agree.
fn drawn(given: Varying) -> Varying {
  g_foot = graph_foot(given.world);
  g_lift = given.lift;
  graph_carried(given.world, given.normal, given.uv);
  let g = cross(dpdx(given.world), dpdy(given.world));
  if (body.fade.w < 0.5) {
    return given;
  }
  var in = given;
  let n = normalize(given.normal);
  let v = to_eye(given.world);
  let front = dot(n, g) * dot(g, v) >= 0.0;
  let seen = dot(n, v);
  let least = select(-0.02, 0.02, front);
  if (select(seen > least, seen < least, front)) {
    in.normal = normalize(n + v * (least - seen));
  }
  return in;
}

// Every body's graph program one after the other.
@group(1) @binding(2) var<storage, read> graph_rows: array<vec4<f32>>;

fn graph_op(i: u32) -> vec4<f32> {
  return graph_rows[u32(body.graph.y) + i];
}

// edge_rows.rs's texture.
@group(1) @binding(1) var edge_map: texture_2d<f32>;

fn graph_edge(i: u32) -> vec4<f32> {
  return textureLoad(edge_map, vec2<u32>(i % 2048u, i / 2048u), 0);
}

// The surface as the material graph sees it. A body that wears is seen in its own place, so the wear goes along with
// a Move drag; `back` is the inverse of the matrix that carries the body, by columns.
struct GraphAt {
  p: vec3<f32>,
  n: vec3<f32>,
  v: vec3<f32>,
  back: mat3x3<f32>,
}

fn graph_at(place: vec3<f32>, n: vec3<f32>, v: vec3<f32>, edges: bool) -> GraphAt {
  let world = place - g_lift;
  var at = GraphAt(world, n, v, mat3x3<f32>(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0));
  // None near, also while the body's edges are still read.
  g_outer_a.w = -1.0;
  g_inner_a.w = -1.0;
  g_uv_x = world_uv_x;
  g_uv_y = world_uv_y;
  if (body.wear.y + body.wear.z > 0.0) {
    let a = body.place[0].xyz;
    let b = body.place[1].xyz;
    let c = body.place[2].xyz;
    at.back = mat3x3<f32>(cross(b, c), cross(c, a), cross(a, b)) * (1.0 / dot(a, cross(b, c)));
    at.p = at.back * (world - vec3<f32>(body.place[0].w, body.place[1].w, body.place[2].w));
    at.n = normalize(a * n.x + b * n.y + c * n.z);
    at.v = normalize(at.back * v);
    g_uv_x = a * world_uv_x.x + b * world_uv_x.y + c * world_uv_x.z;
    g_uv_y = a * world_uv_y.x + b * world_uv_y.y + c * world_uv_y.z;
    if (edges) {
      graph_wear(at.p, at.n, u32(body.wear.x), body.wear.yz);
    }
  }
  return at;
}

// The view for coords.wgsl, in the space graph_at gives the surface in.
fn graph_camera() -> GCam {
  let m = transpose(u.view_proj);
  let ortho = u.view_axis.w;
  let size = 1.0 / vec2<f32>(length(m[0].xyz), length(m[1].xyz));
  var cam = GCam(u.eye.xyz, ortho, m[0].xyz * size.x, m[1].xyz * size.y, -u.view_axis.xyz, size);
  if (ortho < 0.5) {
    cam.fwd = normalize(m[3].xyz);
  }
  if (body.wear.y + body.wear.z > 0.0) {
    let a = body.place[0];
    let b = body.place[1];
    let c = body.place[2];
    let turn = mat3x3<f32>(a.xyz, b.xyz, c.xyz);
    let back = mat3x3<f32>(cross(b.xyz, c.xyz), cross(c.xyz, a.xyz), cross(a.xyz, b.xyz)) * (1.0 / dot(a.xyz, cross(b.xyz, c.xyz)));
    cam.eye = back * (cam.eye - vec3<f32>(a.w, b.w, c.w));
    cam.right = turn * cam.right;
    cam.up = turn * cam.up;
    cam.fwd = turn * cam.fwd;
  }
  return cam;
}

// The material as studio_light last drew it, with what its graph drives, for the glass passes round it.
struct Shown { paint: vec3<f32>, rough: f32, trans: f32, ior: f32, sss: f32, absorb: vec4<f32>, scatter: vec3<f32>, glow: vec3<f32>, sheen: f32, stretch: vec2<f32>, chalk: f32, coat_rough: f32, dye: vec3<f32> }
var<private> shown: Shown;

fn show_own() {
  let own = Shown(body.paint.rgb, body.finish.y, body.optics.x, body.optics.y, body.optics.z, body.absorb, body.scatter.rgb, emission(),
    body.lobes.x, body.lobes.yz, body.film.w, body.film.z, body.dye.rgb);
  shown = own;
}

fn show_driven(metal: f32) {
  if (g_driven == 0u) {
    return;
  }
  if (graph_drives(0u)) {
    shown.trans = g_drive[0].x * (1.0 - metal);
  }
  shown.ior = graph_or(1u, shown.ior);
  shown.absorb = vec4<f32>(graph_or3(3u, shown.absorb.rgb), graph_or(4u, shown.absorb.w));
  shown.sss = graph_or(5u, shown.sss);
  if (graph_drives(6u)) {
    let c = g_drive[6].rgb;
    shown.scatter = c / max(max(c.r, max(c.g, c.b)), 1e-4);
  }
  shown.glow = graph_glow(shown.paint, shown.glow);
  shown.sheen = graph_or(10u, shown.sheen);
  shown.stretch = vec2<f32>(graph_or(11u, shown.stretch.x), graph_or(12u, shown.stretch.y));
  shown.chalk = graph_or(13u, shown.chalk);
  shown.coat_rough = graph_or(14u, shown.coat_rough);
  shown.dye = graph_or3(15u, shown.dye);
}

// What a point of a body is made of: its material with the graph's changes, an analysis color or the Printed look.
struct Surface {
  base: vec3<f32>,
  metal: f32,
  rough: f32,
  coat: f32,
  // how much a print line's groove darkens the color
  cavity: f32,
  // turned to the eye, the surface's own and its coat's
  n: vec3<f32>,
  over: vec3<f32>,
}

// Every body's light reads this, also the glass layers glass_walk.wgsl bends rays through. `raw` points out.
fn surface_at(world: vec3<f32>, raw: vec3<f32>, v: vec3<f32>, foot: vec3<f32>) -> Surface {
  let inside = dot(raw, v) < 0.0;
  let n = select(raw, -raw, inside);
  let gray = tone(raw, world) / vec3<f32>(0.62, 0.66, 0.72) * vec3<f32>(0.3239, 0.3864, 0.4564);
  var s = Surface(gray, 0.1, 0.55, 0.0, 1.0, n, n);
  show_own();
  if (worn()) {
    s.base = body.paint.rgb;
    s.metal = body.finish.x;
    s.rough = body.finish.y;
    s.coat = body.finish.w;
    if (g_wear_kept) {
      s = wear_worn(s);
      shown.paint = s.base;
      shown.rough = s.rough;
    } else if (body.graph.x > 0.0) {
      let at = graph_at(world, n, v, true);
      let go = graph_surface(at.p, at.n, at.v);
      s.base = mix(s.base, go.base.rgb, go.base.w);
      s.rough = mix(s.rough, go.rough.x, go.rough.y);
      s.metal = mix(s.metal, go.metal.x, go.metal.y);
      let turned = body.wear.y + body.wear.z > 0.0;
      s.n = select(go.normal.xyz, normalize(go.normal.xyz * at.back), turned);
      s.over = graph_coat(go.normal.xyz);
      s.over = select(s.over, normalize(s.over * at.back), turned);
      shown.paint = s.base;
      shown.rough = s.rough;
      show_driven(s.metal);
      s.coat = graph_or(8u, s.coat);
    }
  }
  // The Printed look keeps a picked material's finish, else the body reads as PLA.
  if (print_on()) {
    let p = printed(u.print.xyz, world, raw, foot);
    s.n = select(p.n, -p.n, inside);
    s.over = s.n;
    s.cavity = p.cavity;
    if (!worn()) {
      s.metal = 0.0;
      s.rough = p.rough;
    }
  }
  return s;
}

// materials.ts FINISH, metalness 0.1 and roughness 0.55, or the body's material, lit by lightRig.ts's key and fill
// and the room's diffuse light, then three's NeutralToneMapping as FundaCAD 1's canvas has it.
fn studio_light(in: Varying, foot: vec3<f32>, ao_in: f32, ssr: vec4<f32>, bounce: vec3<f32>) -> vec3<f32> {
  let l = studio_lit(in, foot, ao_in, ssr, bounce);
  return l.room + l.own;
}

// `own` is the lamps' light and the glow, which clear glass shows as much as a solid does.
struct Lit {
  room: vec3<f32>,
  own: vec3<f32>,
}

fn studio_lit(in: Varying, foot: vec3<f32>, ao_in: f32, ssr: vec4<f32>, bounce: vec3<f32>) -> Lit {
  let raw = normalize(in.normal);
  let v = to_eye(in.world);
  let geo = select(raw, -raw, dot(raw, v) < 0.0);
  var paint = vec4<f32>(0.0);
  if (!BOUNCE_CAPTURE) {
    paint = painted(in.face, in.selected);
  }
  let print = print_on();
  let s = surface_at(in.world, raw, v, foot);
  let n = s.n;
  let metal = s.metal;
  var coat = s.coat;
  // three's roughness floor, so a mirror finish keeps a highlight of a pixel or more.
  let rough = max(s.rough, 0.0525);
  let albedo = mix(s.base * s.cavity, paint.rgb, paint.a);
  var sss = 0.0;
  var diffuse = albedo * (1.0 - metal);
  if (worn()) {
    diffuse *= 1.0 - shown.trans;
    sss = shown.sss * (1.0 - metal);
  }
  // A dielectric reflects by its IOR, so a diamond outshines a glass.
  var spec = 0.04;
  if (worn()) {
    let k = (max(shown.ior, 1.0) - 1.0) / (max(shown.ior, 1.0) + 1.0);
    spec = k * k;
  }
  var gloss = vec3<f32>(spec);
  let nv = max(dot(n, v), 0.0);
  lobes = Lobes(vec3<f32>(0.0), vec2<f32>(0.0), 1.0, vec3<f32>(0.0), 0.0, albedo, shown.chalk);
  var fuzz = vec3<f32>(0.0);
  if (worn()) {
    // Glass keeps its own reflection, as the tracer's does.
    gloss = min(spec * mix(body.gloss.rgb, vec3<f32>(1.0), shown.trans), vec3<f32>(1.0));
    lobes.gloss = mix(body.gloss.w, 1.0, max(metal, shown.trans));
    // The tracer's glass keeps a round highlight.
    shown.stretch.x *= 1.0 - shown.trans;
    if (shown.stretch.x > 0.0) {
      let up = normalize(vec3<f32>(body.place[0].z, body.place[1].z, body.place[2].z));
      let side = normalize(vec3<f32>(body.place[0].x, body.place[1].x, body.place[2].x));
      lobes.way = stretch_way(geo, n, up, side, shown.stretch.y);
      lobes.ab = stretch_ab(rough * rough, shown.stretch.x);
    }
    if (shown.sheen > 0.0) {
      let e = sheen_albedo(nv, body.sheen.w);
      let dyed = select(body.sheen.rgb, 0.5 * (s.base + 1.0), (u32(body.scatter.w) & SHEEN_OF_BASE) != 0u);
      let c = shown.sheen * (1.0 - shown.trans) * dyed;
      lobes.sheen = c / max(e, 1.0);
      lobes.se = sheen_exp(body.sheen.w);
      fuzz = c * min(e, 1.0);
      let keep = 1.0 - max(fuzz.r, max(fuzz.g, fuzz.b));
      diffuse *= keep;
      lobes.gloss *= keep;
      coat *= keep;
    }
  }
  var f0 = mix(gloss, albedo, metal);
  if (worn()) {
    f0 = filmed(f0, nv);
  }
  // bounce.rs `ambient`: the room through the closer of the occlusion and the probes, the gather and the probes'
  // light in the share they hide.
  var far = vec4<f32>(0.0, 0.0, 0.0, 1.0);
  if (!BOUNCE_CAPTURE && !print) {
    far = volume_light(in.world, geo);
  }
  let ao = min(ao_in, far.w);
  let rest = clamp((ao_in - ao) / max(1.0 - far.w, 1e-3), 0.0, 1.0);
  let near = select(bounce, vec3<f32>(0.0), print) + far.rgb * rest;
  let key = studio.key.xyz;
  let fill = studio.fill.xyz;
  let lit = select(key_lit(in.world, geo, 1.5), 1.0, body.selected.z > 0.5);
  let key_in = max(dot(n, key), 0.0) * studio.key.w * lit;
  // The fill stands in for the room's soft light, so the room's occlusion dims it too.
  let fill_in = max(dot(n, fill), 0.0) * studio.fill.w * ao;
  var c = highlight(n, v, key, f0, rough) * key_in + highlight(n, v, fill, f0, rough) * fill_in;
  if (print || sss > 0.0) {
    // Light travels a little way under the surface: wrapped diffuse, tinted past the terminator by the scatter colour.
    let wrap = max(select(0.0, 0.35, print), 0.7 * sss);
    let wk = clamp((dot(n, key) + wrap) / (1.0 + wrap), 0.0, 1.0);
    let wf = clamp((dot(n, fill) + wrap) / (1.0 + wrap), 0.0, 1.0);
    let deep = select(diffuse * diffuse, diffuse * shown.scatter, sss > 0.0);
    let carried = diffuse + deep * 0.5 * (1.0 - wk);
    c += carried / PI * (wk * studio.key.w * mix(1.0, lit, wk) + wf * studio.fill.w);
    let over = vec3<f32>(0.0);
    c += (soft(n, v, key, over) * key_in + soft(n, v, fill, over) * fill_in) / PI;
    if (!print && body.glow.z > 0.5 && body.lobes.w > 0.0) {
      // Light that comes in at the far side of a thin body.
      let deepest = exp(-body.glow.w / max(body.lobes.w * shown.scatter, vec3<f32>(1e-4)));
      let behind_in = max(-dot(n, key), 0.0) * studio.key.w + max(-dot(n, fill), 0.0) * studio.fill.w * ao;
      c += diffuse * sss * deepest / PI * behind_in;
    }
  } else {
    c += (soft(n, v, key, diffuse) * key_in + soft(n, v, fill, diffuse) * fill_in) / PI;
  }
  // Scene lamps stay outside the brightness gain, as the tracer and FundaCAD 1 keep them.
  let reflected = select(ssr, vec4<f32>(0.0), print);
  let cr = max(shown.coat_rough, 0.0525);
  let cc = vec3<f32>(coat_f0(body.dye.w));
  let m = s.over;
  var lamps = vec3<f32>(0.0);
  var coat_lamps = vec3<f32>(0.0);
  // The coat mirrors the lamps too. A loop, as a second call would have drivers compile all of the lamps' code twice.
  let base = lobes;
  for (var k = select(0, 1, coat > 0.0); k >= 0; k--) {
    var under = diffuse;
    var mirror = vec4<f32>(f0, rough);
    var seen = reflected;
    var faces = n;
    lobes = base;
    if (k == 1) {
      under = vec3<f32>(0.0);
      mirror = vec4<f32>(cc, cr);
      seen = vec4<f32>(0.0);
      faces = m;
      lobes = Lobes(vec3<f32>(0.0), vec2<f32>(0.0), 1.0, vec3<f32>(0.0), 0.0, albedo, 0.0);
    }
    let got = lamp_light(faces, v, in.world, geo, under, mirror.rgb, mirror.a, lamp_spin(in.clip.xy), seen);
    coat_lamps = lamps;
    lamps = got;
  }
  c += (diffuse * (vec3<f32>(1.0) - env_brdf(gloss, nv, rough) * lobes.gloss) + fuzz) * sh_light(n) * ao;
  c += (diffuse + fuzz) * near;
  let r = reflect(-v, n);
  var room = vec3<f32>(0.0);
  if (lobes.ab.x > 0.0) {
    room = env_stretched(n, v, lobes.way, lobes.ab);
  } else {
    room = env_light(r, rough);
  }
  room *= spec_occlusion(nv, ao, rough);
  c += mix(room, reflected.rgb, reflected.a) * env_brdf(f0, nv, rough) * lobes.gloss;
  if (coat > 0.0) {
    // MeshPhysicalMaterial's clearcoat: a dielectric layer over the base.
    let mv = max(dot(m, v), 0.0);
    let fc = cc.x + (1.0 - cc.x) * pow(1.0 - mv, 5.0);
    // On its way in light crosses the coat about 1.12 times as long as straight, whichever way it comes from.
    let dye = mix(vec3<f32>(1.0), coat_dye(shown.dye, coat_long(mv, body.dye.w) + 1.12), coat);
    let key_on = max(dot(m, key), 0.0) * studio.key.w * lit;
    let fill_on = max(dot(m, fill), 0.0) * studio.fill.w * ao;
    let top = ggx(m, v, key, cc, cr) * key_on + ggx(m, v, fill, cc, cr) * fill_on
      + env_light(reflect(-v, m), cr) * env_brdf(cc, mv, cr);
    c = c * (1.0 - coat * fc) * dye + top * coat;
    lamps = lamps * (1.0 - coat * fc) * dye + coat_lamps * coat;
  }
  return Lit(c * u.light.x, lamps + shown.glow);
}

fn studio_colour(in: Varying, foot: vec3<f32>) -> vec4<f32> {
  if (body.selected.w > 0.5) {
    return vec4<f32>(encode(behind_pixel(in.world)), 1.0);
  }
  return vec4<f32>(encode(neutral(studio_light(in, foot, ao_at(in.clip.xy), ssr_at(in.clip.xy), bounce_at(in.clip.xy)))), 1.0);
}

// A part under the floor would show in its mirror as a copy standing above.
fn under_floor(world: vec3<f32>) -> bool {
  return world.z < studio.floor.z - 1e-4 * studio.floor.w;
}

// reflect.rs: the floor's mirror.
@fragment
fn fs_mirror(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  if (under_floor(in.world) || (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world))) {
    discard;
  }
  return studio_colour(in, foot);
}

@fragment
fn fs_studio(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  return studio_colour(in, foot);
}

// The brightest luminance a captured texel keeps, pre gain, so a hot spot or a NaN does not spread through the volume.
const CAPTURE_CAP: f32 = 32.0;

fn capture_cap(c: vec3<f32>) -> vec3<f32> {
  let f = max(finite(c), vec3<f32>(0.0));
  let l = dot(f, vec3<f32>(0.2126, 0.7152, 0.0722));
  return f * min(1.0, CAPTURE_CAP / max(l, 1e-6));
}

struct Capture {
  @location(0) lit: vec4<f32>,
  @location(1) room: vec4<f32>,
}

// bounce.rs's probe capture: the light a solid surface sends a probe, pre gain, without the room's in `lit` and the
// room's own share in `room`, which probes.wgsl darkens by how much of the room the probe sees. w 1 for a front face
// and 2 for the back of one, which marks a probe inside a body.
@fragment
fn fs_bounce_capture(given: Varying) -> Capture {
  let in = drawn(given);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    discard;
  }
  let back = dot(in.normal, to_eye(in.world)) < 0.0;
  let gain = max(u.light.x, 1e-3);
  let foot = print_foot(in.world);
  // A loop, as drivers compile the whole surface again for each call.
  var open = vec3<f32>(0.0);
  var shut = vec3<f32>(0.0);
  for (var k = 0; k < 2; k++) {
    open = shut;
    shut = capture_cap(studio_light(in, foot, f32(1 - k), vec4<f32>(0.0), vec3<f32>(0.0)) / gain);
  }
  shut = min(shut, open);
  return Capture(vec4<f32>(shut, select(1.0, 2.0, back)), vec4<f32>(open - shut, 1.0));
}

// ao.rs's prepass: the solid surface's world position, w marking it, and its normal turned to the eye with the
// roughness reflect.rs marches by in w.
struct AoPrepass {
  @location(0) position: vec4<f32>,
  @location(1) normal: vec4<f32>,
}

// ao.rs sets it off when reflect.rs is, so the prepass skips the material graph nothing would read.
override REFLECT_ROUGH: bool = true;

@fragment
fn fs_ao_prepass(given: Varying) -> AoPrepass {
  let in = drawn(given);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  let raw = normalize(in.normal);
  let v = to_eye(in.world);
  let n = select(raw, -raw, dot(raw, v) < 0.0);
  var rough = 1.0;
  if (REFLECT_ROUGH && worn() && body.selected.w < 0.5) {
    rough = body.finish.y;
    if (body.graph.x > 0.0) {
      // Edges cost too much to look for twice, so reflections take the roughness without wear.
      let at = graph_at(in.world, n, v, false);
      let go = graph_run(at.p, at.n, at.v);
      rough = mix(rough, go.rough.x, go.rough.y);
    }
    rough = max(rough, 0.0525);
  }
  return AoPrepass(vec4<f32>(in.world, 1.0), vec4<f32>(n, rough));
}

// Glass has no refraction here: the tint pass multiplies what lies behind by the share let through, Fresnel and
// frosting taken out, then the light pass adds the surface. The target holds encoded values, which multiply
// like light under a plain power, near enough to the sRGB curve; the add is the display space approximation.
fn glass_normal(in: Varying) -> vec3<f32> {
  let n = normalize(in.normal);
  return select(n, -n, dot(n, to_eye(in.world)) < 0.0);
}

@fragment
fn fs_studio_glass_tint(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let n = glass_normal(in);
  show_own();
  if (body.graph.x > 0.0) {
    let at = graph_at(in.world, n, to_eye(in.world), true);
    let go = graph_run(at.p, at.n, at.v);
    shown.paint = mix(shown.paint, go.base.rgb, go.base.w);
    shown.rough = mix(shown.rough, go.rough.x, go.rough.y);
    show_driven(mix(body.finish.x, go.metal.x, go.metal.y));
  }
  let nv = max(dot(n, to_eye(in.world)), 0.0);
  let k = (max(shown.ior, 1.0) - 1.0) / (max(shown.ior, 1.0) + 1.0);
  let fr = k * k + (1.0 - k * k) * pow(1.0 - nv, 5.0);
  let a = body.optics.w;
  // A ray crosses a closed body's front and back face: like the tracer it takes the paint and haze once, on entry,
  // and Fresnel at both. An open sheet tints on every face.
  let exit = body.glow.z > 0.5 && dot(normalize(in.normal), to_eye(in.world)) < 0.0;
  let haze = select(0.6 * shown.rough, 0.0, exit);
  let paint = select(shown.paint, vec3<f32>(1.0), exit);
  let through = vec3<f32>(1.0 - a) + a * shown.trans * (1.0 - fr) * (1.0 - haze) * paint;
  return vec4<f32>(select(through, pow(through, vec3<f32>(1.0 / 2.2)), u.encode_srgb.x > 0.5), 1.0);
}

@fragment
fn fs_studio_glass_light(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(encode(behind_pixel(in.world)), 1.0);
  }
  let own = studio_light(in, foot, 1.0, vec4<f32>(0.0), vec3<f32>(0.0));
  let lit = own + shown.paint * sh_light(glass_normal(in)) * 0.6 * shown.rough * shown.trans * u.light.x;
  return vec4<f32>(encode(neutral(body.optics.w * lit)), 1.0);
}

// refract.rs: the solid scene behind the glass with a mip chain.
@group(3) @binding(0) var behind: texture_2d<f32>;
@group(3) @binding(1) var behind_smp: sampler;

fn screen_uv(p: vec3<f32>) -> vec2<f32> {
  let c = u.view_proj * vec4<f32>(p, 1.0);
  // Behind the eye, as with the camera inside a body, w is not positive and the point is off screen.
  if (c.w <= 1e-6) {
    return vec2<f32>(-1.0);
  }
  return c.xy / c.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
}

fn oct_sign(p: vec2<f32>) -> vec2<f32> {
  return select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
}

fn oct(n: vec3<f32>) -> vec2<f32> {
  let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
  return select(p, (vec2<f32>(1.0) - abs(p.yx)) * oct_sign(p), n.z < 0.0);
}

fn unoct(e: vec2<f32>) -> vec3<f32> {
  var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
  let t = max(-n.z, 0.0);
  n.x += select(t, -t, n.x >= 0.0);
  n.y += select(t, -t, n.y >= 0.0);
  return normalize(n);
}

fn bent_solid() -> bool {
  return body.glow.z > 0.5 && dot(u.clip.xyz, u.clip.xyz) <= 0.0;
}

// The cut away part, and a closed body's far side.
fn bent_hidden(in: Varying) -> bool {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    return true;
  }
  return body.selected.w <= 0.5 && bent_solid() && dot(normalize(in.normal), to_eye(in.world)) < 0.0;
}

// glassThickness.ts on MeshPhysicalMaterial transmission: one bend over the body's mean thickness into the solid
// scene, blurred by roughness. Performance mode, open bodies and section cuts take it, the rest glass_walk.wgsl.
// `own` is studio_light's, which also leaves the material the graph gives this point in `shown`.
fn bent_glass(in: Varying, own: vec3<f32>) -> vec4<f32> {
  let raw = normalize(in.normal);
  let v = to_eye(in.world);
  let solid = bent_solid();
  let n = select(raw, -raw, dot(raw, v) < 0.0);
  let ior = max(shown.ior, 1.0);
  let here = screen_uv(in.world);
  var at = here;
  var travel = 0.0;
  var out_dir = -v;
  if (solid && shown.trans > 0.0) {
    travel = body.glow.w;
    out_dir = normalize(refract(-v, n, 1.0 / ior));
    let p = in.world + out_dir * travel;
    at = screen_uv(p);
  }
  let rough = shown.rough;
  let levels = f32(textureNumLevels(behind));
  // At least one level down, a sharp grid line bent per pixel by the back normals sparkles.
  let bend = clamp(ior * 2.0 - 2.0, 0.0, 1.0);
  let lod = min(max(log2(f32(textureDimensions(behind).x)) * rough * bend, bend), levels - 1.0);
  let room = neutral(shown_room(out_dir, rough) * u.light.x);
  // The viewport background is the world behind the glass, the full room would turn clear glass milky over it.
  let backed = studio.lamp_count.w > 0.5;
  let empty = select(studio.back.rgb + 0.15 * room, room, backed);
  var seen = empty;
  if (all(at >= vec2<f32>(0.0)) && all(at <= vec2<f32>(1.0))) {
    let s = textureSampleLevel(behind, behind_smp, at, lod);
    seen = s.rgb + (1.0 - s.a) * empty;
  }
  let s0 = textureSampleLevel(behind, behind_smp, here, 0.0);
  let straight = s0.rgb + (1.0 - s0.a) * studio.back.rgb;
  let k = (ior - 1.0) / (ior + 1.0);
  let nv = max(dot(n, v), 0.0);
  let fr = env_brdf(filmed(vec3<f32>(k * k), nv), nv, max(rough, 0.0525));
  var absorbed = vec3<f32>(1.0);
  if (shown.absorb.w > 0.0) {
    absorbed = pow(max(shown.absorb.rgb, vec3<f32>(1e-4)), vec3<f32>(travel / shown.absorb.w));
  }
  let through = (vec3<f32>(1.0) - fr) * shown.paint * absorbed * seen;
  let a = body.optics.w;
  // studio_light holds the room's reflection at full alpha, the rest of it comes back here so clear glass reflects.
  let mirror = (1.0 - a) * fr * env_light(reflect(-v, n), rough) * u.light.x;
  let c = neutral(a * own + mirror) + a * shown.trans * through + (1.0 - a) * straight;
  return vec4<f32>(encode(c), 1.0);
}

@fragment
fn fs_studio_glass(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  if (bent_hidden(in)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(encode(behind_pixel(in.world)), 1.0);
  }
  return bent_glass(in, studio_light(in, foot, 1.0, vec4<f32>(0.0), vec3<f32>(0.0)));
}

// The bloom's source (bloom.rs): the same light before the tone map, through UnrealBloomPass's high pass at the
// threshold in catcher.z, masked to the glowing bodies.
@fragment
fn fs_studio_bright(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  // Glass in front of a glow lets it through.
  let clear = body.optics.x > 0.0 || body.optics.w < 1.0;
  if (clear && worn() && body.finish.z <= 0.0) {
    discard;
  }
  // Through a cut the inside faces sit under the section cap, which is not lit, so they hold depth but do not glow.
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && dot(in.normal, to_eye(in.world)) < 0.0) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  // realtimePipeline.ts GlowMask: only a face with Emission reaches the high pass, a lit white face as bright as
  // a glowing one stays out.
  if (body.finish.z <= 0.0 || !worn()) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let c = studio_light(in, foot, 1.0, vec4<f32>(0.0), vec3<f32>(0.0));
  if (all(shown.glow <= vec3<f32>(0.0))) {
    if (shown.trans > 0.0 || body.optics.w < 1.0) {
      discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let l = dot(c, vec3<f32>(0.2126729, 0.7151522, 0.0721750));
  return vec4<f32>(c * smoothstep(studio.catcher.z, studio.catcher.z + 0.01, l), 1.0);
}

struct Floor {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
}

@vertex
fn vs_floor(@builtin(vertex_index) i: u32) -> Floor {
  let corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
  );
  let world = vec3<f32>(studio.floor.xy + corners[i] * studio.floor.w, studio.floor.z);
  return Floor(u.view_proj * vec4<f32>(world, 1.0), world);
}

const FLOOR_F0: f32 = 0.04;
const FLOOR_TAPS: i32 = 6;
const FLOOR_BLUR: f32 = 0.003;

// x: the share of its light the key and the room lose at a floor point, y: the light they bring an open floor.
fn floor_missing(at: vec3<f32>, spin: f32) -> vec2<f32> {
  let up = vec3<f32>(0.0, 0.0, 1.0);
  let lum = vec3<f32>(0.2126, 0.7152, 0.0722);
  let key = max(studio.key.z, 0.0) * studio.key.w / PI * u.light.x;
  let room = (max(studio.fill.z, 0.0) * studio.fill.w / PI + dot(sh_light(up), lum)) * u.light.x;
  let p = studio.contact_view_proj * vec4<f32>(at, 1.0);
  let sky = textureSampleLevel(sky_map, contact_smp, p.xy / p.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5), 0.0).r;
  let gone = key * (1.0 - floor_key_lit(at, spin)) + room * sky;
  return vec2<f32>(select(sky, gone / (key + room), key + room > 1e-6), key + room);
}

// The tracer dims the backdrop's light by what the floor misses, before the tone map: this is the share of the shown
// color that takes, in linear light.
fn floor_shade(at: vec3<f32>, missing: f32) -> f32 {
  let bare = behind_pixel(at);
  let lum = vec3<f32>(0.2126, 0.7152, 0.0722);
  let open = dot(bare, lum);
  return select(missing, 1.0 - dot(neutral(unneutral(bare) * (1.0 - missing)), lum) / open, open > 1e-4);
}

// How much black over the shown backdrop takes the share `shade` of its light, on a target that may hold encoded values.
fn floor_dim(at: vec3<f32>, shade: f32) -> f32 {
  let bare = behind_pixel(at);
  let lum = vec3<f32>(0.2126, 0.7152, 0.0722);
  let open = dot(encode(bare), lum);
  return select(shade, 1.0 - dot(encode(bare * (1.0 - shade)), lum) / open, open > 1e-4);
}

// contactShadow.ts: the catcher shows only the light it does not get, black over whatever is behind.
@fragment
fn fs_floor(in: Floor) -> @location(0) vec4<f32> {
  if (to_eye(in.world).z <= 0.0) {
    discard;
  }
  let p = studio.contact_view_proj * vec4<f32>(in.world, 1.0);
  let uv = p.xy / p.w * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  var contact = textureSampleLevel(contact_map, contact_smp, uv, 0.0).r;
  // A golden angle spiral of bilinear taps stands in for FundaCAD 1's two blur passes.
  for (var i = 1; i < 16; i++) {
    let r = sqrt(f32(i) / 15.0) * studio.params.z;
    let a = f32(i) * 2.39996;
    contact += textureSampleLevel(contact_map, contact_smp, uv + vec2<f32>(cos(a), sin(a)) * r, 0.0).r;
  }
  contact = contact / 16.0 * studio.catcher.x;
  // As the tracer's catcher: each light's share of what reaches the open floor goes missing where the model hides it,
  // the key and the lamps behind their cast shadows and the room's sky and fill behind the bodies over the floor.
  let up = vec3<f32>(0.0, 0.0, 1.0);
  let lum = vec3<f32>(0.2126, 0.7152, 0.0722);
  let spin = lamp_spin(in.clip.xy);
  let own = floor_missing(in.world, spin);
  var total = own.y;
  var gone = own.x * own.y;
  for (var i = 0; i < i32(studio.lamp_count.x); i++) {
    let li = lamp_in(i, in.world);
    let w = dot(li.e, lum) * max(li.l.z, 0.0) / PI;
    if (w > 0.0) {
      total += w;
      gone += w * (1.0 - lamp_lit(i, in.world, up, 0.5, spin));
    }
  }
  let missing = floor_dim(in.world, floor_shade(in.world, select(own.x, gone / total, total > 1e-6)));
  let edge = max(abs(in.world.x - studio.floor.x), abs(in.world.y - studio.floor.y)) / studio.floor.w;
  let keep = 1.0 - smoothstep(0.85, 1.0, edge);
  // Both hold the room's light the model takes, so the darker one stands for the two.
  let a = max(contact, missing) * keep;
  // A glossy dielectric floor: the mirror's colour by its Fresnel share over the shadowed backdrop, a few turning
  // taps for its blur. The mirror holds premultiplied coverage, transparent where no body is.
  var m = vec4<f32>(0.0);
  for (var i = 0; i < FLOOR_TAPS; i++) {
    let o = lamp_tap(i, FLOOR_TAPS, spin) * FLOOR_BLUR;
    m += textureSampleLevel(mirror_map, contact_smp, in.clip.xy / u.line.zw + o, 0.0);
  }
  m = m / f32(FLOOR_TAPS);
  let fr = select((FLOOR_F0 + (1.0 - FLOOR_F0) * pow(1.0 - max(to_eye(in.world).z, 0.0), 5.0)) * keep, 0.0, print_on());
  let cover = 1.0 - (1.0 - a) * (1.0 - fr * m.a);
  if (cover <= 0.002) {
    discard;
  }
  return vec4<f32>(fr * m.rgb / cover, cover);
}
