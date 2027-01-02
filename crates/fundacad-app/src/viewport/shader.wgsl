struct Uniforms {
  view_proj: mat4x4<f32>,
  eye: vec4<f32>,
  encode_srgb: vec4<f32>,
  clip: vec4<f32>,
  shade: vec4<f32>,
  hatch: vec4<f32>,
  view_up: vec4<f32>,
  look: vec4<f32>,
  edge: vec4<f32>,
  grid: vec4<f32>,
  grid_cell: vec4<f32>,
  grid_minor: vec4<f32>,
  grid_major: vec4<f32>,
  edge_faint: vec4<f32>,
  line: vec4<f32>,
  light: vec4<f32>,
  hover_colour: vec4<f32>,
  select_colour: vec4<f32>,
  glow: vec4<f32>,
  view_axis: vec4<f32>,
  print: vec4<f32>,
}

struct Body {
  offset: vec4<f32>,
  hover: vec4<i32>,
  // w: 1 for a body its material's Displacement moved, relief.rs
  fade: vec4<f32>,
  cap: vec4<f32>,
  // x and y: whole body selected before and now, z: 1 when it receives no shadow, w: 1 for a holdout
  selected: vec4<f32>,
  // x and y: glow fill and rim, z: 1 when the mesh is closed, w: its mean thickness
  glow: vec4<f32>,
  paint: vec4<f32>,
  finish: vec4<f32>,
  // transmission, ior, subsurface, alpha
  optics: vec4<f32>,
  // subsurface radius over its largest channel, the tint light takes past the terminator, w bits as material.rs `row_bits`
  scatter: vec4<f32>,
  // the glass's linear absorption colour, w the distance it takes, 0 for none
  absorb: vec4<f32>,
  // the thin film's thickness in nm, 0 for none, and its index, the coat's roughness and the diffuse one
  film: vec4<f32>,
  // the sheen's color and roughness
  sheen: vec4<f32>,
  // the highlight's color and strength
  gloss: vec4<f32>,
  // the coat's color and its index
  dye: vec4<f32>,
  // the sheen's weight, the highlight's stretch and its turn, how far light reaches under the surface in mm
  lobes: vec4<f32>,
  // rows of the affine a Move drag carries the body by, identity otherwise
  place: array<vec4<f32>, 3>,
  // the material graph's steps, 0 for none, and its first row in studio.wgsl's graph_rows
  graph: vec4<f32>,
  // x: where the body's edges start in edge_map, y and z: how far the program looks for outer and inner ones, w: a
  // number no other draw has, which changes with the map
  wear: vec4<f32>,
  // x: the body's lowest point along the draft pull, y: 1 for a prop, which the Printed look leaves smooth
  draft: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var<uniform> body: Body;

struct Varying {
  @builtin(position) @invariant clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(2) @interpolate(flat) face: u32,
  @location(3) selected: f32,
  // how far a Displacement moved the surface here
  @location(4) lift: vec3<f32>,
  // the body's own texture coordinates, 1e30 for none
  @location(5) uv: vec2<f32>,
}

fn placed(p: vec3<f32>) -> vec3<f32> {
  let h = vec4<f32>(p, 1.0);
  return vec3<f32>(dot(body.place[0], h), dot(body.place[1], h), dot(body.place[2], h));
}

@vertex
fn vs(
  @location(0) position: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(2) face: u32,
  @location(3) mask: f32,
  @location(4) selected: vec2<f32>,
  @location(5) lift: f32,
  @location(6) uv: vec2<f32>,
) -> Varying {
  var out: Varying;
  let world = placed(position + body.offset.xyz * mask);
  out.clip = u.view_proj * vec4<f32>(world, 1.0);
  out.world = world;
  out.normal = vec3<f32>(dot(body.place[0].xyz, normal), dot(body.place[1].xyz, normal), dot(body.place[2].xyz, normal));
  out.face = face;
  out.selected = mix(selected.x, selected.y, body.fade.z);
  out.lift = out.normal * lift;
  out.uv = uv;
  return out;
}

fn encode(c: vec3<f32>) -> vec3<f32> {
  if (u.encode_srgb.x > 0.5) {
    return to_srgb(c);
  }
  return c;
}

// A hover of -2 lights every face of the body.
fn lit(hover_face: i32, face: u32) -> bool {
  return hover_face == -2 || (hover_face >= 0 && u32(hover_face) == face);
}

fn whole_selected() -> f32 {
  return clamp(mix(body.selected.x, body.selected.y, body.fade.z), 0.0, 1.0);
}

// How hovered the face itself is, a whole body hover being the glow's.
fn face_hovered(face: u32) -> f32 {
  var a = 0.0;
  if (body.hover.x >= 0 && u32(body.hover.x) == face) {
    a = body.fade.x;
  }
  if (body.hover.z >= 0 && u32(body.hover.z) == face) {
    a = max(a, body.fade.y);
  }
  return a;
}

// FundaCAD 1 repaints a face's vertex colour, select over hover: the colour and how much of it.
fn painted(face: u32, selected: f32) -> vec4<f32> {
  let picked = clamp(selected - whole_selected(), 0.0, 1.0);
  if (picked > 0.0) {
    return vec4<f32>(u.select_colour.rgb, picked);
  }
  return vec4<f32>(u.hover_colour.rgb, face_hovered(face));
}

// A face lying on the plane counts as cut, else it would flip the count on some samples and not others and fight
// the cap for depth.
fn cut(world: vec3<f32>) -> bool {
  let side = (dot(u.clip.xyz, world) - u.clip.w) / length(u.clip.xyz);
  return side > -1e-4 * max(1.0, abs(u.clip.w));
}

fn hue(h: f32) -> vec3<f32> {
  return clamp(abs(fract(h + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
}

// viewport.ts applyAnalysis "component": HSL((i * 0.137 + 0.05) mod 1, 0.45, 0.55), as linear light.
fn body_hue() -> vec3<f32> {
  let l = 0.55;
  let c = (1.0 - abs(2.0 * l - 1.0)) * 0.45;
  let srgb = (hue(fract(body.offset.w * 0.137 + 0.05)) - 0.5) * c + l;
  return from_srgb(srgb);
}

// The body wears its paint (paint.rs), unless an analysis colours it.
fn worn() -> bool {
  return body.paint.a > 0.5 && dot(u.shade.xyz, u.shade.xyz) == 0.0 && u.light.z < 0.5;
}

// viewport.ts mountCaps: a cap takes its body's paint or the bodies' grey, never an analysis colour.
fn cap_tone() -> vec3<f32> {
  if (body.paint.a > 0.5) {
    return body.paint.rgb;
  }
  return vec3<f32>(0.62, 0.66, 0.72);
}

// draft::classify and Draft::rgb, an undercut in the cap's stripes.
fn draft_tone(raw: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
  let c = clamp(dot(raw, u.shade.xyz), -1.0, 1.0);
  let angle = degrees(asin(c));
  if (angle >= -1.05 - u.shade.w || (c < -0.9999 && dot(world, u.shade.xyz) - body.draft.x < 0.01)) {
    return from_srgb(vec3<f32>(0.239, 0.561, 0.82));
  }
  if (angle > -0.05) {
    return from_srgb(vec3<f32>(0.941, 0.788, 0.161));
  }
  let clip = u.view_proj * vec4<f32>(world, 1.0);
  let at = clip.xy / clip.w * 0.5 * u.line.zw;
  let pitch = u.hatch.x * 1.3;
  let t = abs(fract((at.x - at.y) / pitch) * pitch - pitch * 0.5);
  let stripe = 1.0 - smoothstep(u.hatch.y * 0.5, u.hatch.y * 0.5 + 1.0, t);
  return from_srgb(mix(vec3<f32>(0.835, 0.369, 0.0), vec3<f32>(0.33, 0.12, 0.0), stripe));
}

fn tone(raw: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
  var base = vec3<f32>(0.62, 0.66, 0.72);
  if (body.paint.a > 0.5) {
    base = body.paint.rgb;
  }
  if (u.light.z > 0.5) {
    base = body_hue();
  }
  if (dot(u.shade.xyz, u.shade.xyz) > 0.0 && u.shade.w < 0.0) {
    base = draft_tone(raw, world);
  } else if (dot(u.shade.xyz, u.shade.xyz) > 0.0) {
    // overhang::classify, the same rule the card's areas use.
    let c = dot(raw, u.shade.xyz);
    if (c > 0.02) {
      base = vec3<f32>(0.22, 0.62, 0.3);
    } else if (c < -0.02 && degrees(acos(min(-c, 1.0))) < u.shade.w) {
      base = vec3<f32>(0.8, 0.16, 0.1);
    } else {
      base = vec3<f32>(0.18, 0.44, 0.8);
    }
  }
  return base;
}

// FundaCAD 1's matcap.ts spheres, worked out per pixel instead of baked into a texture. `n` is in the sphere's
// frame: x right, y up, z toward the eye.
fn matcap_shade(n: vec3<f32>, style: i32) -> vec3<f32> {
  let key = normalize(vec3<f32>(-0.45, 0.65, 0.62));
  let fill = normalize(vec3<f32>(0.7, -0.15, 0.7));
  let half_dir = normalize(vec3<f32>(0.0, 0.0, 1.0) + key);
  if (style == 1) {
    let v = 0.4 + 0.12 * (0.5 + 0.5 * n.y) + 0.5 * max(0.0, dot(n, key)) + 0.1 * max(0.0, dot(n, fill));
    return vec3<f32>(v, v * 0.96, v * 0.91);
  }
  if (style == 2) {
    let t = clamp((n.y + 0.12) / 0.24, 0.0, 1.0);
    let horizon = t * t * (3.0 - 2.0 * t);
    let v = 0.08 + 0.78 * horizon + 0.35 * pow(max(0.0, dot(n, half_dir)), 24.0) + 0.08 * pow(1.0 - n.z, 2.0);
    return vec3<f32>(v * 0.93, v * 0.97, v);
  }
  if (style == 3) {
    let wrap = max(0.0, (dot(n, key) + 0.6) / 1.6);
    let glow = pow(1.0 - n.z, 2.0);
    let v = 0.42 + 0.5 * wrap * wrap + 0.14 * glow + 0.12 * pow(max(0.0, dot(n, half_dir)), 18.0);
    return vec3<f32>(v, v * 0.97, v * 0.9);
  }
  let sky = 0.5 + 0.5 * n.y;
  let diffuse = max(0.0, dot(n, key));
  let soft = max(0.0, dot(n, fill));
  let spec = pow(max(0.0, dot(n, half_dir)), 40.0);
  let rim = pow(1.0 - n.z, 3.0);
  let v = 0.36 + 0.2 * sky + 0.45 * diffuse + 0.22 * soft + 0.2 * spec + 0.06 * rim;
  return vec3<f32>(v, v, v);
}

// three's MeshMatcapMaterial lookup: the normal in a frame turned toward this pixel's view ray, scaled by 0.99 as
// its uv is, then back onto the sphere the texture was baked from.
fn matcap_normal(n: vec3<f32>, view_dir: vec3<f32>) -> vec3<f32> {
  let x = normalize(cross(u.view_up.xyz, view_dir));
  let y = cross(view_dir, x);
  let p = vec2<f32>(dot(x, n), dot(y, n)) * 0.99;
  let r2 = dot(p, p);
  if (r2 >= 1.0) {
    return vec3<f32>(normalize(p), 0.0);
  }
  return vec3<f32>(p, sqrt(1.0 - r2));
}

// three's NeutralToneMapping, which FundaCAD 1's matcap draw goes through straight to the canvas.
fn neutral(c_in: vec3<f32>) -> vec3<f32> {
  let start = 0.8 - 0.04;
  let desaturation = 0.15;
  var c = c_in;
  let x = min(c.r, min(c.g, c.b));
  var offset = 0.04;
  if (x < 0.08) {
    offset = x - 6.25 * x * x;
  }
  c = c - vec3<f32>(offset);
  let peak = max(c.r, max(c.g, c.b));
  if (peak < start) {
    return c;
  }
  let d = 1.0 - start;
  let new_peak = 1.0 - d * d / (peak + d - start);
  c = c * (new_peak / peak);
  let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
  return mix(c, vec3<f32>(new_peak), g);
}

fn print_on() -> bool {
  return u.print.x > 0.0 && dot(u.shade.xyz, u.shade.xyz) == 0.0;
}

fn print_here() -> bool {
  return print_on() && body.draft.y < 0.5;
}

// Each pattern's footprint in world units, taken at the top of the entry point while control flow is uniform:
// x along Z, y and z along the two infill diagonals.
fn print_foot(world: vec3<f32>) -> vec3<f32> {
  return vec3<f32>(fwidth(world.z), fwidth(world.x + world.y), fwidth(world.x - world.y));
}

// PLA under the Realtime view's lights: wrapped diffuse for the light the plastic carries under its surface, its
// colour deepened in the shadow, and a dielectric highlight from `rough`.
fn printed_lit(base: vec3<f32>, p: Printed, v: vec3<f32>) -> vec3<f32> {
  let key = normalize(vec3<f32>(0.4, -0.5, 0.8));
  let fill = normalize(vec3<f32>(-0.6, 0.4, 0.2));
  let n = p.n;
  let wrap = 0.35;
  let k = clamp((dot(n, key) + wrap) / (1.0 + wrap), 0.0, 1.0);
  let f = clamp((dot(n, fill) + wrap) / (1.0 + wrap), 0.0, 1.0);
  let hemi = mix(vec3<f32>(0.18, 0.17, 0.16), vec3<f32>(0.32, 0.36, 0.42), n.z * 0.5 + 0.5);
  let albedo = base * p.cavity;
  let deep = albedo * albedo * 0.9 * (1.0 - k);
  let diffuse = albedo * (hemi * 0.9 + k * 0.62 + f * 0.18) + deep * 0.25;
  let a = p.rough * p.rough;
  let power = 2.0 / max(a * a, 1e-4) - 2.0;
  let half_dir = normalize(key + v);
  let vh = max(dot(v, half_dir), 0.0);
  let fresnel = 0.04 + 0.96 * pow(1.0 - vh, 5.0);
  let spec = pow(max(dot(n, half_dir), 0.0), power) * (power + 8.0) / 25.13 * fresnel * max(dot(n, key), 0.0);
  let rim = pow(1.0 - max(dot(n, v), 0.0), 4.0) * 0.08;
  return diffuse + vec3<f32>(spec * 0.8 + rim) * p.cavity;
}

fn hover_amount(face: u32) -> f32 {
  var a = 0.0;
  if (lit(body.hover.x, face)) {
    a = body.fade.x;
  }
  if (lit(body.hover.z, face)) {
    a = max(a, body.fade.y);
  }
  return a;
}

// An orthographic view looks along one axis, and its eye point is only the pivot distance out, so aiming at that
// point turns the chords near a silhouette away from the view and shades them as back faces.
fn to_eye(world: vec3<f32>) -> vec3<f32> {
  if (u.view_axis.w > 0.5) {
    return u.view_axis.xyz;
  }
  return normalize(u.eye.xyz - world);
}

@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
  // The triangle's own normal, taken before any discard so the derivatives stay in uniform control flow.
  let facet = cross(dpdx(in.world), dpdy(in.world));
  let foot = print_foot(in.world);
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  // See through faces still show their hover and selection, at up to this opacity.
  let highlight = max(hover_amount(in.face), clamp(in.selected, 0.0, 1.0)) * 0.6;
  let alpha = max(u.look.w, highlight);
  if (alpha < 0.004) {
    discard;
  }
  let raw = normalize(in.normal);
  var n = raw;
  let view_dir = to_eye(in.world);
  // Back facing is decided per triangle, as a per pixel test flips the smooth normals of a curved face's chords
  // near its silhouette and stripes the fillet.
  let toward = select(-facet, facet, dot(facet, view_dir) >= 0.0);
  let inside = dot(raw, toward) < 0.0;
  if (inside) {
    n = -n;
  }
  let paint = painted(in.face, in.selected);
  if (u.light.y > 0.5) {
    // overlays.ts makeZebraMaterial: bands of the reflected view ray along an axis, `Stripes::uniform` in light.y.
    let r = reflect(-view_dir, n);
    let direction = floor(u.light.y / 10.0);
    let width = u.light.y - 10.0 * direction;
    var axis = vec3<f32>(0.0, 0.0, 1.0);
    if (direction > 0.5) {
      let right = normalize(cross(u.view_up.xyz, view_dir));
      axis = select(right, normalize(axis + right), direction > 1.5);
    }
    let band = step(0.5, fract(dot(r, axis) * 21.0 / width));
    let zebra = mix(vec3<f32>(0.06), vec3<f32>(0.93), band);
    return vec4<f32>(encode(mix(from_srgb(zebra), paint.rgb, paint.a)), alpha);
  }
  let base = mix(tone(raw, in.world), paint.rgb, paint.a);
  if (u.look.x > 0.5) {
    // The lit look's colours carried over relative to its grey, onto matcap.ts's tint: render.ts BASE_COLOR 0x9aa7b4
    // when tinting with body colours, white when not, times its MATCAP_GAIN.
    var neutral_base = vec3<f32>(1.0);
    if (u.look.z > 0.5) {
      neutral_base = vec3<f32>(0.3239, 0.3864, 0.4564);
    }
    let gain = 1.7 * u.light.x;
    var tint = tone(raw, in.world) / vec3<f32>(0.62, 0.66, 0.72) * neutral_base;
    if (worn()) {
      tint = vec3<f32>(1.0);
      if (u.look.z > 0.5) {
        tint = body.paint.rgb;
      }
    }
    let colour = mix(tint, paint.rgb, paint.a) * gain;
    let shade = matcap_shade(matcap_normal(n, view_dir), i32(u.look.y + 0.5));
    return vec4<f32>(encode(neutral(colour * shade)), alpha);
  }
  if (print_here()) {
    var p = printed(u.print.xyz, in.world, raw, foot);
    if (inside) {
      p.n = -p.n;
    }
    return vec4<f32>(encode(printed_lit(base, p, view_dir) * u.light.x), alpha);
  }
  let key = normalize(vec3<f32>(0.4, -0.5, 0.8));
  let fill = normalize(vec3<f32>(-0.6, 0.4, 0.2));
  let hemi = mix(vec3<f32>(0.18, 0.17, 0.16), vec3<f32>(0.32, 0.36, 0.42), n.z * 0.5 + 0.5);
  let diffuse = max(dot(n, key), 0.0) * 0.75 + max(dot(n, fill), 0.0) * 0.25;
  let half_dir = normalize(key + view_dir);
  let spec = pow(max(dot(n, half_dir), 0.0), 48.0) * 0.35;
  let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0) * 0.15;
  return vec4<f32>(encode((base * (hemi + diffuse) + vec3<f32>(spec + rim)) * u.light.x), alpha);
}

// Over the trace a body only fills depth, but tints its hovered and selected faces as far as a see through face shows
// them.
@fragment
fn fs_mark(in: Varying) -> @location(0) vec4<f32> {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  let paint = painted(in.face, in.selected);
  return vec4<f32>(encode(paint.rgb), paint.a * 0.6);
}

// selectionGlow.ts: an accent fresnel over the body, with a face hover on it drawn again over that at
// FACE_OVER_GLOW, since the face's own tint barely reads through.
@fragment
fn fs_glow(in: Varying) -> @location(0) vec4<f32> {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  let v = to_eye(in.world);
  let facing = dot(normalize(in.normal), v);
  // Seen through, nothing else hides the far side, which would take the full rim. FundaCAD 1 culls it.
  if (u.look.w < 1.0 && facing < 0.0) {
    discard;
  }
  let f = pow(1.0 - clamp(facing, 0.0, 1.0), u.glow.w);
  let a = clamp(body.glow.x + body.glow.y * f, 0.0, 1.0);
  var over = 0.0;
  if (clamp(in.selected - whole_selected(), 0.0, 1.0) <= 0.0) {
    over = u.hover_colour.w * face_hovered(in.face);
  }
  let alpha = over + (1.0 - over) * a;
  if (alpha < 0.002) {
    discard;
  }
  let colour = (u.hover_colour.rgb * over + u.glow.rgb * a * (1.0 - over)) / alpha;
  return vec4<f32>(encode(colour), alpha);
}

@fragment
fn fs_depth(in: Varying) {
  if (dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
}

@fragment
fn fs_count(in: Varying) {
  if (cut(in.world)) {
    discard;
  }
}

@vertex
fn vs_cap(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let n = normalize(u.clip.xyz);
  var a = vec3<f32>(1.0, 0.0, 0.0);
  if (abs(n.x) > 0.9) {
    a = vec3<f32>(0.0, 1.0, 0.0);
  }
  let s = normalize(cross(n, a)) * body.cap.w;
  let t = normalize(cross(n, s)) * body.cap.w;
  let corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
  );
  let c = corners[i];
  return u.view_proj * vec4<f32>(body.cap.xyz + s * c.x + t * c.y, 1.0);
}

// The half a section cuts away, blended by the blend constant.
@fragment
fn fs_ghost(in: Varying) -> @location(0) vec4<f32> {
  if (!cut(in.world)) {
    discard;
  }
  let facing = abs(dot(normalize(in.normal), to_eye(in.world)));
  return vec4<f32>(encode(vec3<f32>(0.3239, 0.3864, 0.4564) * (0.55 + 0.45 * facing)), 1.0);
}

// FundaCAD 1's section cap, unlit 45 degree stripes at a fixed pixel pitch.
@fragment
fn fs_cap(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let colour = cap_tone();
  let pitch = u.hatch.x;
  let half_width = u.hatch.y * 0.5;
  let t = abs((frag.x + frag.y) % pitch - pitch * 0.5);
  let stripe = 1.0 - smoothstep(half_width - 0.8, half_width + 0.8, t);
  return vec4<f32>(encode(mix(colour * 0.42, mix(colour, vec3<f32>(1.0), 0.25), stripe)), 1.0);
}

struct Datum {
  @builtin(position) clip: vec4<f32>,
  @location(0) color: vec4<f32>,
}

@vertex
fn vs_datum(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> Datum {
  var out: Datum;
  let clip = u.view_proj * vec4<f32>(position, 1.0);
  // A hair toward the eye, so a datum lying on a face shows on it rather than fighting it.
  out.clip = vec4<f32>(clip.xy, clip.z - 2e-5 * u.eye.w * clip.w, clip.w);
  out.color = color;
  return out;
}

@fragment
fn fs_datum(in: Datum) -> @location(0) vec4<f32> {
  return vec4<f32>(encode(in.color.rgb), in.color.a);
}

struct Line {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) @interpolate(linear) across: f32,
  @location(2) @interpolate(flat) faint: f32,
  @location(3) @interpolate(linear) along: f32,
  @location(4) @interpolate(linear) back: f32,
}

// LineSegments2: each segment is a quad facing the screen, its two ends trimmed to the near plane, widened by half the
// line width plus the antialiasing ramp each side and lengthened by as much at each end.
@vertex
fn vs_wide(
  @builtin(vertex_index) i: u32,
  @location(0) a_in: vec3<f32>,
  @location(1) b_in: vec3<f32>,
  @location(2) faint: f32,
) -> Line {
  let a = placed(a_in);
  let b = placed(b_in);
  let corners = array<vec2<f32>, 6>(
    vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
  );
  let corner = corners[i];
  var ca = u.view_proj * vec4<f32>(a, 1.0);
  var cb = u.view_proj * vec4<f32>(b, 1.0);
  var wa = a;
  var wb = b;
  let near = 1e-5;
  if (ca.w < near && cb.w >= near) {
    let t = (near - ca.w) / (cb.w - ca.w);
    ca = mix(ca, cb, t);
    wa = mix(a, b, t);
  } else if (cb.w < near && ca.w >= near) {
    let t = (near - cb.w) / (ca.w - cb.w);
    cb = mix(cb, ca, t);
    wb = mix(b, a, t);
  }
  let size = u.line.zw;
  let sa = ca.xy / ca.w * size * 0.5;
  let sb = cb.xy / cb.w * size * 0.5;
  var dir = sb - sa;
  let span = length(dir);
  if (dot(dir, dir) < 1e-12) {
    dir = vec2<f32>(1.0, 0.0);
  }
  dir = normalize(dir);
  let side = vec2<f32>(-dir.y, dir.x);
  let reach = u.line.x + u.line.y;
  let along = select(-1.0, 1.0, corner.x > 0.5);
  let px = side * corner.y * reach + dir * along * reach;
  let end = select(ca, cb, corner.x > 0.5);
  let offset = px * 2.0 / size * end.w;
  let clip = vec4<f32>(end.xy + offset, end.z - 2e-5 * u.eye.w * end.w, end.w);
  // Each end measures from itself: an end trimmed to the near plane can lie 1e8 px away, and a difference of two such
  // values loses tens of pixels of f32 precision at the other end.
  let from_a = select(-reach, span + reach, corner.x > 0.5);
  let from_b = select(span + reach, -reach, corner.x > 0.5);
  return Line(clip, select(wa, wb, corner.x > 0.5), corner.y * reach, faint, from_a, from_b);
}

@fragment
fn fs_wide(in: Line) -> @location(0) vec4<f32> {
  // A cut face's own outline lies in the plane, which the cut would take away.
  let outline = in.faint > 1.5;
  if (!outline && dot(u.clip.xyz, u.clip.xyz) > 0.0 && cut(in.world)) {
    discard;
  }
  // Round caps as LineSegments2 draws them: coverage falls off with the distance from the centre line segment.
  let beyond = max(max(-in.along, -in.back), 0.0);
  let off = length(vec2<f32>(beyond, in.across));
  let cover = clamp((u.line.x + u.line.y * 0.5 - off) / u.line.y, 0.0, 1.0);
  if (cover <= 0.0) {
    discard;
  }
  let colour = select(u.edge, u.edge_faint, in.faint > 0.5 && !outline);
  if (colour.a <= 0.0) {
    discard;
  }
  return vec4<f32>(encode(colour.rgb), colour.a * cover);
}

struct Ground {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec2<f32>,
}

@vertex
fn vs_grid(@builtin(vertex_index) i: u32) -> Ground {
  let corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
  );
  let world = u.grid.xy + corners[i] * u.grid.w;
  return Ground(u.view_proj * vec4<f32>(world, u.grid.z, 1.0), world);
}

// scene.ts AdaptiveGrid: coverage of the nearest line, 1 on it and 0 a pixel off it, in the fragment's own units.
fn grid_line(p: vec2<f32>, cell: f32) -> f32 {
  let c = p / cell;
  let g = abs(fract(c - 0.5) - 0.5) / fwidth(c);
  return 1.0 - clamp(min(g.x, g.y), 0.0, 1.0);
}

@fragment
fn fs_grid(in: Ground) -> @location(0) vec4<f32> {
  let minor = grid_line(in.world, u.grid_cell.x);
  let major = grid_line(in.world, u.grid_cell.y);
  let colour = mix(u.grid_minor.rgb, u.grid_major.rgb, major);
  let d = length(in.world - u.grid.xy);
  let a = max(minor, major) * (1.0 - smoothstep(u.grid.w * 0.6, u.grid.w * 0.98, d));
  if (a <= 0.002) {
    discard;
  }
  return vec4<f32>(encode(colour), a);
}
