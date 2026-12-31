// wear_map.rs: the look of the bodies that wear, worked out once a pixel ahead of the scene. Drawn with each triangle
// it would be worked out for every one a pixel holds, dozens of times over on a fine gear.

struct WearShape {
  // the place in the world, where the surface was before a Displacement, w: graph_foot there
  @location(0) place: vec4<f32>,
  // x: the normal turned to the eye, y: the draw's number, body.wear.w
  @location(1) facing: vec2<u32>,
}

fn wear_shape(given: Varying) -> WearShape {
  let in = drawn(given);
  let raw = normalize(in.normal);
  let n = select(raw, -raw, dot(raw, to_eye(in.world)) < 0.0);
  return WearShape(vec4<f32>(in.world - in.lift, g_foot), vec2<u32>(pack2x16snorm(oct(n)), u32(body.wear.w)));
}

@fragment
fn fs_wear_shape(in: Varying) -> WearShape {
  return wear_shape(in);
}

@fragment
fn fs_mirror_shape(in: Varying) -> WearShape {
  if (under_floor(in.world)) {
    discard;
  }
  return wear_shape(in);
}

@group(3) @binding(40) var wear_place: texture_2d<f32>;
@group(3) @binding(41) var wear_facing: texture_2d<u32>;

@vertex
fn vs_wear_look(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

// What a kept normal holds where the graph leaves the surface's own.
const WEAR_FLAT: u32 = 0xffffffffu;

// How deep a point lies in the view. Two points under one pixel are as far apart as this says.
fn wear_depth(world: vec3<f32>) -> f32 {
  if (u.view_axis.w > 0.5) {
    return dot(world, u.view_axis.xyz);
  }
  return dot(world, normalize(transpose(u.view_proj)[3].xyz));
}

// x: the color's root in 11, 11 and 10 bits, y: roughness, metal and the draw's number in 12, 8 and 12, z: the bumped
// normal, w: wear_depth.
@fragment
fn fs_wear_look(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<u32> {
  let px = vec2<i32>(frag.xy);
  let facing = textureLoad(wear_facing, px, 0).xy;
  let id = u32(body.wear.w);
  if (facing.y != id) {
    discard;
  }
  let place = textureLoad(wear_place, px, 0);
  g_foot = place.w;
  let n = unoct(unpack2x16snorm(facing.x));
  let at = graph_at(place.xyz, n, to_eye(place.xyz), true);
  let go = graph_surface(at.p, at.n, at.v);
  let base = sqrt(clamp(mix(body.paint.rgb, go.base.rgb, go.base.w), vec3<f32>(0.0), vec3<f32>(1.0)));
  let c = vec3<u32>(base * vec3<f32>(2047.0, 2047.0, 1023.0) + 0.5);
  let rough = u32(clamp(mix(body.finish.y, go.rough.x, go.rough.y), 0.0, 1.0) * 4095.0 + 0.5);
  let metal = u32(clamp(mix(body.finish.x, go.metal.x, go.metal.y), 0.0, 1.0) * 255.0 + 0.5);
  let bumped = distance(go.normal.xyz, at.n) > 1e-4;
  return vec4<u32>(
    c.x | (c.y << 11u) | (c.z << 22u),
    rough | (metal << 12u) | (id << 20u),
    select(WEAR_FLAT, pack2x16snorm(oct(normalize(go.normal.xyz * at.back))), bumped),
    bitcast<u32>(wear_depth(place.xyz)),
  );
}

@group(3) @binding(42) var wear_look: texture_2d<u32>;

var<private> g_wear_kept: bool;
// The nearest look kept, w 0 for none.
var<private> g_wear_look: vec4<u32>;
// How far off in depth it is, in pixels of this surface.
var<private> g_wear_off: f32;

fn wear_try(px: vec2<i32>, depth: f32) {
  let k = textureLoad(wear_look, px, 0);
  let off = abs(bitcast<f32>(k.w) - depth) / max(g_foot, 1e-9);
  if (k.w != 0u && (k.y >> 20u) == (u32(body.wear.w) & 0xfffu) && off < g_wear_off) {
    g_wear_look = k;
    g_wear_off = off;
  }
}

// Of a sliver between two pixels' middles only the pixels around may hold the look.
fn wear_find(px: vec2<i32>, world: vec3<f32>) {
  let depth = wear_depth(world);
  g_wear_kept = true;
  g_wear_look = vec4<u32>(0u);
  g_wear_off = 1e30;
  wear_try(px, depth);
  if (g_wear_off > 1.0) {
    wear_try(px + vec2<i32>(1, 0), depth);
    wear_try(px - vec2<i32>(1, 0), depth);
    wear_try(px + vec2<i32>(0, 1), depth);
    wear_try(px - vec2<i32>(0, 1), depth);
  }
}

fn wear_worn(own: Surface) -> Surface {
  var s = own;
  let k = g_wear_look;
  if (k.w == 0u) {
    return s;
  }
  let root = vec3<f32>(vec3<u32>(k.x & 0x7ffu, (k.x >> 11u) & 0x7ffu, k.x >> 22u)) / vec3<f32>(2047.0, 2047.0, 1023.0);
  s.base = root * root;
  s.rough = f32(k.y & 0xfffu) / 4095.0;
  s.metal = f32((k.y >> 12u) & 0xffu) / 255.0;
  if (k.z != WEAR_FLAT) {
    let n = unoct(unpack2x16snorm(k.z));
    if (dot(n, s.n) > 0.5) {
      s.n = n;
    }
  }
  return s;
}

@fragment
fn fs_studio_worn(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  wear_find(vec2<i32>(in.clip.xy), in.world - in.lift);
  return studio_colour(in, foot);
}

@fragment
fn fs_mirror_worn(given: Varying) -> @location(0) vec4<f32> {
  let in = drawn(given);
  let foot = print_foot(in.world);
  if (under_floor(in.world)) {
    discard;
  }
  wear_find(vec2<i32>(in.clip.xy), in.world - in.lift);
  return studio_colour(in, foot);
}
