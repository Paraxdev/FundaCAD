// The Principled lobes beyond the plain ones, for the tracer and the studio view alike, mirrored in lobes.rs.

// The exponent of the Charlie sheen at a roughness (Estevez and Kulla 2017). Under 0.3 the lobe is a hairline.
fn sheen_exp(rough: f32) -> f32 {
  let r = clamp(rough, 0.3, 1.0);
  return 1.0 / (r * r);
}
// What the sheen reflects of a white room seen at the cosine c, a fit within 0.013 of the integral of sheen_lobe. Over
// 1 at grazing under a roughness of 0.5.
fn sheen_albedo(c: f32, rough: f32) -> f32 {
  let x = sqrt(clamp(c, 0.0, 1.0));
  let y = 1.0 / clamp(rough, 0.3, 1.0);
  let k = vec3f(1.0, y, y * y);
  let a = vec4f(dot(k, vec3f(-0.9133, 0.5214, -0.0408)), dot(k, vec3f(-0.4762, -0.4803, 0.0916)),
    dot(k, vec3f(-0.4871, 1.246, -0.4926)), dot(k, vec3f(1.4429, -2.8035, 0.5145)));
  return exp(a.x + x * (a.y + x * (a.z + x * a.w)));
}
// The sheen over n.l, s2 the squared sine between the normal and the half vector.
fn sheen_lobe(s2: f32, nl: f32, nv: f32, e: f32) -> f32 {
  return (2.0 + e) * pow(max(s2, 1e-12), 0.5 * e) / (8.0 * 3.14159265 * max(nl + nv - nl * nv, 1e-4));
}

// Which way a stretched highlight runs on a surface of normal n: up the body where it has an up, turned by `turn`. The
// turn counts from n0, the normal without its bumps, which could lean either way where the surface faces up.
fn stretch_way(n0: vec3f, n: vec3f, up: vec3f, side: vec3f, turn: f32) -> vec3f {
  let a = select(up, side, abs(dot(n0, up)) > 0.9999);
  let t = normalize(a - n0 * dot(a, n0));
  let way = cos(turn) * t + sin(turn) * cross(n0, t);
  return normalize(way - n * dot(way, n));
}
// The highlight's roughness along and across the stretch.
fn stretch_ab(a: f32, amount: f32) -> vec2f {
  let k = sqrt(1.0 - 0.9 * clamp(amount, 0.0, 1.0));
  return vec2f(min(a / k, 1.0), max(a * k, 1e-4));
}

// The reflectance of a coat of an index at normal incidence.
fn coat_f0(ior: f32) -> f32 {
  let q = (ior - 1.0) / (ior + 1.0);
  return q * q;
}
// One over the cosine a ray at the cosine c goes through a coat with.
fn coat_long(c: f32, ior: f32) -> f32 {
  return inverseSqrt(max(1.0 - (1.0 - c * c) / (ior * ior), 1e-4));
}
// What a coat's color leaves of light that goes `long` through it, 2 being straight in and out.
fn coat_dye(tint: vec3f, long: f32) -> vec3f { return pow(max(tint, vec3f(1e-4)), vec3f(0.5 * long)); }

// A rough diffuse surface that keeps all its energy (Portsmouth, Kutz and Hill 2025), over a Lambertian one of the
// same color. r 0 is that one.
fn chalk_out(c: f32, r: f32) -> f32 {
  let m = 1.0 - c;
  let g = m * (0.0571085289 + m * (0.491881867 + m * (-0.332181442 + m * 0.0714429953)));
  return (1.0 + r * g) / (1.0 + 0.28779341 * r);
}
fn chalk(color: vec3f, r: f32, nl: f32, nv: f32, lv: f32) -> vec3f {
  let s = lv - nl * nv;
  let t = select(1.0, max(nl, nv), s > 0.0);
  let once = (1.0 + r * s / max(t, 1e-4)) / (1.0 + 0.28779341 * r);
  let mean = (1.0 + 0.07248821 * r) / (1.0 + 0.28779341 * r);
  let lost = max(1.0 - chalk_out(nv, r), 0.0) * max(1.0 - chalk_out(nl, r), 0.0) / max(1.0 - mean, 1e-6);
  return once + lost * color * mean / (1.0 - color * (1.0 - mean));
}
