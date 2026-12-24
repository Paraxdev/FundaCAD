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
  lamps: array<vec4<f32>, 24>,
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
  slot: array<vec4<f32>, 8>,
  fit: array<vec4<f32>, 8>,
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
  return neutral(env_light(normalize(d), 0.0) * u.light.x);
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
  return lit / 9.0 * (1.0 - GLASS_SHADOW * (1.0 - clear / 9.0));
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
  let k = a * 0.5;
  let g = nl / (nl * (1.0 - k) + k) * nv / (nv * (1.0 - k) + k);
  let f = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
  return d * g * f / max(4.0 * nl * nv, 1e-4);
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

// W/sr over mm squared turned to metres squared, a sun as its W/m².
fn lamp_in(i: i32, world: vec3<f32>) -> LampIn {
  let a = studio.lamps[i * 3];
  let b = studio.lamps[i * 3 + 1];
  let aim = studio.lamps[i * 3 + 2];
  var l = a.xyz;
  var e = b.rgb;
  if (a.w < 2.5) {
    let to = a.xyz - world;
    let d = max(length(to) * 0.001, 0.001);
    l = to / max(length(to), 1e-4);
    e = e / (d * d);
    if (a.w > 0.5 && a.w < 1.5) {
      e = e * smoothstep(b.w, max(aim.w, b.w + 1e-4), dot(-l, aim.xyz));
    } else if (a.w > 1.5) {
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
// Caps how far a huge lamp's taps spread across a map.
const LAMP_REACH: f32 = 0.08;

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

// lamp_shadow.info.x means what key_lit's params.x does.
fn lamp_lit(i: i32, world: vec3<f32>, n: vec3<f32>, need: f32, spin: f32) -> f32 {
  let slot = lamp_shadow.slot[i];
  if (lamp_shadow.info.x < need || slot.x < 0.0) {
    return 1.0;
  }
  let fit = lamp_shadow.fit[i];
  let ortho = slot.w > 0.5;
  var layer = i32(slot.x);
  if (slot.y > 1.5) {
    layer += cube_face(world - studio.lamps[i * 3].xyz);
  }
  let m = lamp_shadow.view_proj[layer];
  let texel = fit.w * select((m * vec4<f32>(world, 1.0)).w, 1.0, ortho);
  let p = m * vec4<f32>(world + n * texel * 1.5, 1.0);
  if (p.w <= 0.0) {
    return 1.0;
  }
  let ndc = p.xyz / p.w;
  let uv = ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
  if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z > 1.0 || ndc.z < 0.0) {
    return 1.0;
  }
  let dr = lamp_depth(ndc.z, fit, ortho);
  let zref = lamp_ndc(dr - texel, fit, ortho);
  let side = textureDimensions(lamp_maps).x;
  let one = 1.0 / f32(side);
  let size = slot.z;
  var radius = one * 1.5;
  if (size > 0.0) {
    var search = size * dr * fit.z;
    if (!ortho) {
      search = size * (dr - fit.x) / (dr * max(fit.x, 1e-6)) * fit.z;
    }
    search = clamp(search, one * 2.0, LAMP_REACH);
    var sum = 0.0;
    var count = 0.0;
    for (var k = 0; k < LAMP_SEARCH; k++) {
      let t = uv + lamp_tap(k, LAMP_SEARCH, spin) * search;
      let at = clamp(vec2<i32>(t * f32(side)), vec2<i32>(0), vec2<i32>(i32(side) - 1));
      // GLSL can neither load a depth texture nor give it a second sampler, so the blocker depth is bisected with
      // compares at the texel centre.
      let st = (vec2<f32>(at) + 0.5) / f32(side);
      if (textureSampleCompareLevel(lamp_maps, key_cmp, st, layer, zref) < 0.5) {
        var lo = lamp_depth(0.0, fit, ortho);
        var hi = dr - texel;
        for (var b = 0; b < LAMP_BISECT; b++) {
          let mid = 0.5 * (lo + hi);
          if (textureSampleCompareLevel(lamp_maps, key_cmp, st, layer, lamp_ndc(mid, fit, ortho)) < 0.5) {
            hi = mid;
          } else {
            lo = mid;
          }
        }
        sum += 0.5 * (lo + hi);
        count += 1.0;
      }
    }
    if (count == 0.0) {
      return 1.0;
    }
    let db = sum / count;
    var pen = (dr - db) * size * fit.z;
    if (!ortho) {
      pen = size * (dr - db) / max(db, 1e-6) * fit.z / dr;
    }
    radius = clamp(pen, one * 1.5, LAMP_REACH);
  }
  var lit = 0.0;
  for (var k = 0; k < LAMP_TAPS; k++) {
    lit += textureSampleCompareLevel(lamp_maps, key_cmp, uv + lamp_tap(k, LAMP_TAPS, spin) * radius, layer, zref);
  }
  return lit / f32(LAMP_TAPS);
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
) -> vec3<f32> {
  var c = vec3<f32>(0.0);
  let shaded = body.selected.z < 0.5;
  let lt = ltc_setup(n, v, rough, f0);
  for (var i = 0; i < i32(studio.lamp_count.x); i++) {
    let sized = area_lamp(i, world, lt, diffuse);
    if (sized.w > 0.5) {
      if (shaded && max(sized.r, max(sized.g, sized.b)) > 0.0) {
        c += sized.rgb * lamp_lit(i, world, geo, 1.5, spin);
      } else {
        c += sized.rgb;
      }
      continue;
    }
    let li = lamp_in(i, world);
    let nl = max(dot(n, li.l), 0.0);
    if (nl <= 0.0 || max(li.e.r, max(li.e.g, li.e.b)) <= 0.0) {
      continue;
    }
    var lit = 1.0;
    if (shaded) {
      lit = lamp_lit(i, world, geo, 1.5, spin);
    }
    c += (ggx(n, v, li.l, f0, rough) + diffuse / PI) * li.e * nl * lit;
  }
  return c + emitters_light(world, lt, diffuse);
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

@group(2) @binding(19) var graph_pictures: texture_2d_array<f32>;

// The mm a pixel covers, taken at the top of the entry point like print_foot.
fn graph_foot(world: vec3<f32>) -> f32 {
  return max(length(dpdx(world)), length(dpdy(world)));
}

// Every body's graph program one after the other.
@group(1) @binding(1) var<storage, read> graph_rows: array<vec4<f32>>;

fn graph_op(i: u32) -> vec4<f32> {
  return graph_rows[u32(body.graph.y) + i];
}

// The material as studio_light last drew it, with what its graph drives, for the glass passes round it.
struct Shown { paint: vec3<f32>, rough: f32, trans: f32, ior: f32, sss: f32, absorb: vec4<f32>, scatter: vec3<f32>, glow: vec3<f32> }
var<private> shown: Shown;

fn show_own() {
  let own = Shown(body.paint.rgb, body.finish.y, body.optics.x, body.optics.y, body.optics.z, body.absorb, body.scatter.rgb, emission());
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
}

// materials.ts FINISH, metalness 0.1 and roughness 0.55, or the body's material, lit by lightRig.ts's key and fill
// and the room's diffuse light, then three's NeutralToneMapping as FundaCAD 1's canvas has it.
fn studio_light(in: Varying, foot: vec3<f32>, ao_in: f32, ssr: vec4<f32>, bounce: vec3<f32>) -> vec3<f32> {
  let raw = normalize(in.normal);
  var n = raw;
  let v = to_eye(in.world);
  let inside = dot(n, v) < 0.0;
  if (inside) {
    n = -n;
  }
  let geo = n;
  var paint = vec4<f32>(0.0);
  if (!BOUNCE_CAPTURE) {
    paint = painted(in.face, in.selected);
  }
  var base = tone(raw) / vec3<f32>(0.62, 0.66, 0.72) * vec3<f32>(0.3239, 0.3864, 0.4564);
  var metal = 0.1;
  var rough = 0.55;
  var coat = 0.0;
  show_own();
  if (worn()) {
    base = body.paint.rgb;
    metal = body.finish.x;
    // three's roughness floor, so a mirror finish keeps a highlight of a pixel or more.
    rough = body.finish.y;
    coat = body.finish.w;
    if (body.graph.x > 0.0) {
      let go = graph_surface(in.world, n, v);
      base = mix(base, go.base.rgb, go.base.w);
      rough = mix(rough, go.rough.x, go.rough.y);
      metal = mix(metal, go.metal.x, go.metal.y);
      n = go.normal.xyz;
      shown.paint = base;
      shown.rough = rough;
      show_driven(metal);
      coat = graph_or(8u, coat);
    }
    rough = max(rough, 0.0525);
  }
  // The Printed look keeps a picked material's finish, else the body reads as PLA.
  let print = print_on();
  var cavity = 1.0;
  if (print) {
    let p = printed(in.world, raw, foot);
    n = select(p.n, -p.n, inside);
    cavity = p.cavity;
    if (!worn()) {
      metal = 0.0;
      rough = p.rough;
    }
  }
  let albedo = mix(base * cavity, paint.rgb, paint.a);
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
  let f0 = mix(vec3<f32>(spec), albedo, metal);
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
  var c = ggx(n, v, key, f0, rough) * key_in + ggx(n, v, fill, f0, rough) * fill_in;
  if (print || sss > 0.0) {
    // Light travels a little way under the surface: wrapped diffuse, tinted past the terminator by the scatter colour.
    let wrap = max(select(0.0, 0.35, print), 0.7 * sss);
    let wk = clamp((dot(n, key) + wrap) / (1.0 + wrap), 0.0, 1.0);
    let wf = clamp((dot(n, fill) + wrap) / (1.0 + wrap), 0.0, 1.0);
    let deep = select(diffuse * diffuse, diffuse * shown.scatter, sss > 0.0);
    let carried = diffuse + deep * 0.5 * (1.0 - wk);
    c += carried / PI * (wk * studio.key.w * mix(1.0, lit, wk) + wf * studio.fill.w);
  } else {
    c += diffuse / PI * (key_in + fill_in);
  }
  // Scene lamps stay outside the brightness gain, as the tracer and FundaCAD 1 keep them.
  var lamps = lamp_light(n, v, in.world, geo, diffuse, f0, rough, lamp_spin(in.clip.xy));
  c += diffuse * sh_light(n) * ao;
  c += diffuse * near;
  let nv = max(dot(n, v), 0.0);
  let r = reflect(-v, n);
  let room = env_light(r, rough) * spec_occlusion(nv, ao, rough);
  c += mix(room, ssr.rgb, select(ssr.a, 0.0, print_on())) * env_brdf(f0, nv, rough);
  if (coat > 0.0) {
    // MeshPhysicalMaterial's clearcoat: a smooth dielectric layer at clearcoatRoughness 0 over the base.
    let cc = vec3<f32>(0.04);
    let fc = 0.04 + 0.96 * pow(1.0 - nv, 5.0);
    let top = ggx(n, v, key, cc, 0.0525) * key_in + ggx(n, v, fill, cc, 0.0525) * fill_in
      + env_light(r, 0.0525) * env_brdf(cc, nv, 0.0525);
    c = c * (1.0 - coat * fc) + top * coat;
    lamps *= 1.0 - coat * fc;
  }
  return c * u.light.x + lamps + shown.glow;
}

fn studio_colour(in: Varying, foot: vec3<f32>) -> vec4<f32> {
  if (body.selected.w > 0.5) {
    return vec4<f32>(encode(behind_pixel(in.world)), 1.0);
  }
  return vec4<f32>(encode(neutral(studio_light(in, foot, ao_at(in.clip.xy), ssr_at(in.clip.xy), bounce_at(in.clip.xy)))), 1.0);
}

// reflect.rs: the floor's mirror. A part under the floor would show in it as a copy standing above.
@fragment
fn fs_mirror(in: Varying) -> @location(0) vec4<f32> {
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
  if (in.world.z < studio.floor.z - 1e-4 * studio.floor.w || (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world))) {
    discard;
  }
  return studio_colour(in, foot);
}

@fragment
fn fs_studio(in: Varying) -> @location(0) vec4<f32> {
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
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
fn fs_bounce_capture(in: Varying) -> Capture {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    discard;
  }
  let back = dot(in.normal, to_eye(in.world)) < 0.0;
  let gain = max(u.light.x, 1e-3);
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
  let open = capture_cap(studio_light(in, foot, 1.0, vec4<f32>(0.0), vec3<f32>(0.0)) / gain);
  let shut = min(capture_cap(studio_light(in, foot, 0.0, vec4<f32>(0.0), vec3<f32>(0.0)) / gain), open);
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
fn fs_ao_prepass(in: Varying) -> AoPrepass {
  g_foot = graph_foot(in.world);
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
      let go = graph_run(in.world, n, v);
      rough = mix(rough, go.rough.x, go.rough.y);
    }
    rough = max(rough, 0.0525);
  }
  return AoPrepass(vec4<f32>(in.world, 1.0), vec4<f32>(n, rough));
}

// Glass has no refraction here: the tint pass multiplies what lies behind by the share let through, Fresnel and
// frosting taken out, then the light pass adds the surface. The target holds encoded values, and encode(a) * encode(b)
// is encode(a * b), so the multiply is exact; the add is the display space approximation.
fn glass_normal(in: Varying) -> vec3<f32> {
  let n = normalize(in.normal);
  return select(n, -n, dot(n, to_eye(in.world)) < 0.0);
}

@fragment
fn fs_studio_glass_tint(in: Varying) -> @location(0) vec4<f32> {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let n = glass_normal(in);
  show_own();
  if (body.graph.x > 0.0) {
    g_foot = graph_foot(in.world);
    let go = graph_surface(in.world, n, to_eye(in.world));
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
  return vec4<f32>(encode(through), 1.0);
}

@fragment
fn fs_studio_glass_light(in: Varying) -> @location(0) vec4<f32> {
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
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

// refract.rs: the solid scene behind the glass with a mip chain, and the glass bodies' nearest back faces.
@group(3) @binding(0) var behind: texture_2d<f32>;
@group(3) @binding(1) var behind_smp: sampler;
@group(3) @binding(2) var back_map: texture_2d<f32>;

// How far along its eye ray a point lies, the eye's distance or, looking along an axis, the depth along it.
fn ray_depth(p: vec3<f32>) -> f32 {
  let eye = u.eye;
  if (u.view_axis.w > 0.5) {
    return dot(eye.xyz - p, u.view_axis.xyz);
  }
  return length(p - eye.xyz);
}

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

@fragment
fn fs_glass_back(in: Varying) -> @location(0) vec4<f32> {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  let n = normalize(in.normal);
  if (dot(n, to_eye(in.world)) >= 0.0) {
    discard;
  }
  return vec4<f32>(oct(n), ray_depth(in.world), body.offset.w);
}

fn back_at(uv: vec2<f32>) -> vec4<f32> {
  let size = vec2<i32>(textureDimensions(back_map));
  return textureLoad(back_map, clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1), 0);
}

// glassThickness.ts on MeshPhysicalMaterial transmission: the ray bends into the body, crosses it to its back face
// and bends out again, then reads the solid scene there, blurred by roughness. Without a back face it takes the
// body's mean thickness and one bend. A closed body draws its front faces alone, the back pass stands in for the rest.
@fragment
fn fs_studio_glass(in: Varying) -> @location(0) vec4<f32> {
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
  let clipping = dot(u.clip.xyz, u.clip.xyz) > 0.0;
  if (clipping && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(encode(behind_pixel(in.world)), 1.0);
  }
  let raw = normalize(in.normal);
  let v = to_eye(in.world);
  let solid = body.glow.z > 0.5 && !clipping;
  if (solid && dot(raw, v) < 0.0) {
    discard;
  }
  let n = select(raw, -raw, dot(raw, v) < 0.0);
  // First, as it leaves the material the graph gives this point in `shown`.
  let own = studio_light(in, foot, 1.0, vec4<f32>(0.0), vec3<f32>(0.0));
  let ior = max(shown.ior, 1.0);
  let here = screen_uv(in.world);
  var at = here;
  var travel = 0.0;
  var out_dir = -v;
  var inside = false;
  if (solid && shown.trans > 0.0) {
    var thick = body.glow.w;
    var hit = false;
    var back_n = -n;
    if (textureDimensions(back_map).x > 1u) {
      let b = back_at(here);
      let front = ray_depth(in.world);
      // A closed body's faces alternate along the ray, so a front face past its own nearest back face is a farther
      // fold of a concave body. Glass writes no depth, so edges stay visible through it, and this keeps the nearest.
      if (abs(b.w - body.offset.w) < 0.5 && front > b.z * 1.0005 + 1e-4) {
        discard;
      }
      if (abs(b.w - body.offset.w) < 0.5 && b.z > front) {
        thick = b.z - front;
        hit = true;
        back_n = unoct(b.xy);
      }
    }
    let r1 = normalize(refract(-v, n, 1.0 / ior));
    var p = in.world + r1 * thick;
    travel = thick;
    out_dir = r1;
    if (hit) {
      let exit = in.world + r1 * (thick / max(dot(r1, -v), 0.2));
      let eb = back_at(screen_uv(exit));
      let ne = select(back_n, unoct(eb.xy), abs(eb.w - body.offset.w) < 0.5);
      let r2 = refract(r1, -ne, ior);
      if (dot(r2, r2) < 1e-6) {
        inside = true;
        out_dir = reflect(r1, -ne);
      } else {
        out_dir = normalize(r2);
      }
      p = exit + (out_dir + v) * thick;
      travel = length(exit - in.world);
    }
    at = screen_uv(p);
  }
  let rough = shown.rough;
  let levels = f32(textureNumLevels(behind));
  // At least one level down, a sharp grid line bent per pixel by the back normals sparkles.
  let bend = clamp(ior * 2.0 - 2.0, 0.0, 1.0);
  let lod = min(max(log2(f32(textureDimensions(behind).x)) * rough * bend, bend), levels - 1.0);
  let room = neutral(env_light(out_dir, rough) * u.light.x);
  // The viewport background is the world behind the glass, the full room would turn clear glass milky over it.
  let backed = studio.lamp_count.w > 0.5;
  let empty_bg = select(studio.back.rgb + 0.15 * room, room, backed);
  // Past the critical angle the ray bounces back through the body, still reading the screen along it but brighter.
  let empty = select(empty_bg, studio.back.rgb + 0.4 * room, inside && !backed);
  var seen = empty;
  if (all(at >= vec2<f32>(0.0)) && all(at <= vec2<f32>(1.0))) {
    let s = textureSampleLevel(behind, behind_smp, at, lod);
    seen = s.rgb + (1.0 - s.a) * empty;
  }
  let s0 = textureSampleLevel(behind, behind_smp, here, 0.0);
  let straight = s0.rgb + (1.0 - s0.a) * studio.back.rgb;
  let k = (ior - 1.0) / (ior + 1.0);
  let nv = max(dot(n, v), 0.0);
  let fr = env_brdf(vec3<f32>(k * k), nv, max(rough, 0.0525));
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

// The bloom's source (bloom.rs): the same light before the tone map, through UnrealBloomPass's high pass at the
// threshold in catcher.z, masked to the glowing bodies.
@fragment
fn fs_studio_bright(in: Varying) -> @location(0) vec4<f32> {
  let foot = print_foot(in.world);
  g_foot = graph_foot(in.world);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  if (body.selected.w > 0.5) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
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
  let key = max(studio.key.z, 0.0) * studio.key.w / PI * u.light.x;
  let room = (max(studio.fill.z, 0.0) * studio.fill.w / PI + dot(sh_light(up), lum)) * u.light.x;
  let sky = textureSampleLevel(sky_map, contact_smp, uv, 0.0).r;
  var total = key + room;
  var gone = key * (1.0 - key_lit(in.world, up, 0.5)) + room * sky;
  let spin = lamp_spin(in.clip.xy);
  for (var i = 0; i < i32(studio.lamp_count.x); i++) {
    let li = lamp_in(i, in.world);
    let w = dot(li.e, lum) * max(li.l.z, 0.0) / PI;
    if (w > 0.0) {
      total += w;
      gone += w * (1.0 - lamp_lit(i, in.world, up, 0.5, spin));
    }
  }
  let missing = select(sky, gone / total, total > 1e-6);
  let edge = max(abs(in.world.x - studio.floor.x), abs(in.world.y - studio.floor.y)) / studio.floor.w;
  let keep = 1.0 - smoothstep(0.85, 1.0, edge);
  let a = (1.0 - (1.0 - contact) * (1.0 - missing)) * keep;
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
