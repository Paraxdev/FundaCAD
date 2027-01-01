// Appended to studio.wgsl: lamps with a size and glowing bodies as area lights (area_lights.rs), shaded with linearly
// transformed cosines ("Real-Time Polygonal-Light Shading with Linearly Transformed Cosines", Heitz, Dupuy, Hill and
// Neubelt 2016). No arrays: FXC cannot unroll a loop that writes one at a dynamic index.

// area_lights.rs AreaUniforms.
struct AreaLights {
  info: vec4<f32>,
  lamps: array<vec4<f32>, 192>,
  emitters: array<vec4<f32>, 48>,
}

@group(2) @binding(14) var<uniform> area: AreaLights;
@group(2) @binding(15) var ltc_map: texture_2d_array<f32>;

// Into the GGX lobe's frame and the cosine's, and the lobe's scale of f0.
struct Ltc {
  spec: mat3x3<f32>,
  diffuse: mat3x3<f32>,
  f: vec3<f32>,
}

fn ltc_setup(n: vec3<f32>, v: vec3<f32>, rough: f32, f0: vec3<f32>) -> Ltc {
  if (area.info.z < 0.5) {
    return Ltc(mat3x3<f32>(), mat3x3<f32>(), vec3<f32>(0.0));
  }
  let nv = clamp(dot(n, v), 0.0, 1.0);
  let uv = vec2<f32>(rough, sqrt(1.0 - nv)) * (63.0 / 64.0) + vec2<f32>(0.5 / 64.0);
  let t1 = textureSampleLevel(ltc_map, contact_smp, uv, 0, 0.0);
  let t2 = textureSampleLevel(ltc_map, contact_smp, uv, 1, 0.0);
  let inv = mat3x3<f32>(vec3<f32>(t1.x, 0.0, t1.y), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(t1.z, 0.0, t1.w));
  var t = v - n * dot(n, v);
  if (dot(t, t) < 1e-8) {
    t = select(cross(n, vec3<f32>(0.0, 0.0, 1.0)), cross(n, vec3<f32>(1.0, 0.0, 0.0)), abs(n.z) > 0.9);
  }
  t = normalize(t);
  let frame = transpose(mat3x3<f32>(t, cross(n, t), n));
  return Ltc(inv * frame, frame, f0 * t2.x + (vec3<f32>(1.0) - f0) * t2.y);
}

fn ltc_edge(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
  let x = dot(a, b);
  let y = abs(x);
  let r = (0.8543985 + (0.4965155 + 0.0145206 * y) * y) / (3.417594 + (4.1616724 + y) * y);
  let ts = select(0.5 * inverseSqrt(max(1.0 - x * x, 1e-7)) - r, r, x > 0.0);
  return cross(a, b) * ts;
}

// area_lights.rs quad: corners relative to the point, horizon clipped by Hill's sphere fit.
fn ltc_quad(m: mat3x3<f32>, p0: vec3<f32>, p1: vec3<f32>, p2: vec3<f32>, p3: vec3<f32>) -> f32 {
  let a = normalize(m * p0);
  let b = normalize(m * p1);
  let c = normalize(m * p2);
  let d = normalize(m * p3);
  let f = ltc_edge(a, b) + ltc_edge(b, c) + ltc_edge(c, d) + ltc_edge(d, a);
  let l = length(f);
  return max((l * l + f.z) / (l + 1.0), 0.0);
}

// A rect at `c` from the point, shining along u cross v.
fn ltc_rect(lt: Ltc, diffuse: vec3<f32>, c: vec3<f32>, u: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
  if (dot(cross(u, v), c) >= 0.0) {
    return vec3<f32>(0.0);
  }
  let p0 = c - u - v;
  let p1 = c - u + v;
  let p2 = c + u + v;
  let p3 = c + u - v;
  return lt.f * ltc_quad(lt.spec, p0, p1, p2, p3) + diffuse * ltc_quad(lt.diffuse, p0, p1, p2, p3);
}

// area_lights.rs disc: a square of the disc's area a unit along `w`, turned each still frame so the history averages
// it round.
fn ltc_disc(lt: Ltc, diffuse: vec3<f32>, w: vec3<f32>, tan_r: f32) -> vec3<f32> {
  let side = normalize(select(cross(w, vec3<f32>(0.0, 0.0, 1.0)), cross(w, vec3<f32>(0.0, 1.0, 0.0)), abs(w.z) > 0.99));
  let up = cross(w, side);
  let turn = 1.5707963 * fract(u.light.w * 0.618034);
  let x = (side * cos(turn) + up * sin(turn)) * (tan_r * 0.8862269);
  return ltc_rect(lt, diffuse, w, x, cross(x, w));
}

// Lamp `i`'s light with its size, w 1 when it has one, else 0 and the caller lights it as a point.
fn area_lamp(i: i32, world: vec3<f32>, lt: Ltc, diffuse: vec3<f32>) -> vec4<f32> {
  if (area.info.x < 0.5) {
    return vec4<f32>(0.0);
  }
  let s = area.lamps[i * 3];
  let t = area.lamps[i * 3 + 1];
  let e = area.lamps[i * 3 + 2].rgb;
  if (s.w < 0.5) {
    return vec4<f32>(0.0);
  }
  let a = studio.lamps[i * 3];
  if (s.w < 1.5) {
    return vec4<f32>(ltc_rect(lt, diffuse, a.xyz - world, s.xyz, t.xyz) * e, 1.0);
  }
  if (s.w > 2.5) {
    return vec4<f32>(ltc_disc(lt, diffuse, normalize(a.xyz), t.w) * e, 1.0);
  }
  let to = a.xyz - world;
  let d = max(length(to), 1e-4);
  let w = to / d;
  let tan_r = min(t.w / sqrt(max(d * d - t.w * t.w, 1e-8)), 5.67);
  var k = 1.0;
  if (lamp_kind(a) > 0.5) {
    let b = studio.lamps[i * 3 + 1];
    let aim = studio.lamps[i * 3 + 2];
    k = smoothstep(b.w, max(aim.w, b.w + 1e-4), dot(-w, aim.xyz));
  }
  return vec4<f32>(ltc_disc(lt, diffuse, w, tan_r) * e * k, 1.0);
}

// The glowing bodies' boxes, unshadowed.
fn emitters_on() -> bool {
  return area.info.y > 0.5;
}

// `ssr` is what reflect.wgsl's march found, which shows the bodies themselves and what hides them, `rest` the share of
// the reflection it leaves out.
fn emitters_light(world: vec3<f32>, lt: Ltc, diffuse: vec3<f32>, ssr: vec4<f32>, rest: f32) -> vec3<f32> {
  var c = vec3<f32>(0.0);
  var near = lt;
  for (var k = 0; k < i32(area.info.y); k++) {
    let at = area.emitters[k * 4].xyz - world;
    let x = area.emitters[k * 4 + 1].xyz;
    let y = area.emitters[k * 4 + 2].xyz;
    let d = length(at);
    let size = length(x) + length(y);
    let seen = ssr.a > 0.0 || d + size < ssr.r || (ssr.g > 0.0 && d - size > ssr.g);
    near.f = lt.f * select(1.0, rest, seen);
    c += ltc_rect(near, diffuse, at, x, y) * area.emitters[k * 4 + 3].rgb;
  }
  return c;
}
