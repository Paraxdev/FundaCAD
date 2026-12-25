// The colour of a thin film on a surface, from the interference of what its two faces reflect, with the Gaussian fit of
// the CIE 1931 curves of Belcour and Barla 2017, each channel scaled so that no path difference is white.
const FILM_FIT = mat4x3<f32>(
  2.275931, -0.8652895, 0.05176555,
  -1.2755263, 1.9786866, -0.22425166,
  -0.4140567, 0.04386986, 1.1630777,
  0.413652, -0.15726695, 0.00940842,
);
// The mean of cos(phase) over a channel's curve for a path difference in nm.
fn film_wave(path: f32) -> vec3<f32> {
  let k = 2.0 * 3.14159265 * path * 1e-3;
  let at = vec4<f32>(1.6810, 1.7953, 2.2084, 2.2399) * k;
  return FILM_FIT * (cos(at) * exp(-vec4<f32>(4.3278e-3, 9.3046e-3, 6.6121e-3, 4.5282e-3) * k * k));
}
// What a film of `nm` and index `ior` on a surface that reflects f0 head on reflects at the angle of cosine c.
fn film(c: f32, nm: f32, ior: f32, f0: vec3<f32>) -> vec3<f32> {
  let sin2 = 1.0 - min(c * c, 1.0);
  let c2 = sqrt(max(1.0 - sin2 / (ior * ior), 0.0));
  let root = sqrt(clamp(f0, vec3<f32>(0.0), vec3<f32>(0.999)));
  let n3 = (1.0 + root) / (1.0 - root);
  let c3 = sqrt(max(vec3<f32>(1.0) - sin2 / (n3 * n3), vec3<f32>(0.0)));
  // The amplitudes at the two faces for both polarisations, and the Airy sum's share that goes through.
  let a_s = (c - ior * c2) / (c + ior * c2);
  let a_p = (ior * c - c2) / (ior * c + c2);
  let bs = (ior * c2 - n3 * c3) / (ior * c2 + n3 * c3);
  let bp = (n3 * c2 - ior * c3) / (n3 * c2 + ior * c3);
  let xs = -a_s * bs;
  let xp = -a_p * bp;
  var s = vec3<f32>(1.0);
  var p = vec3<f32>(1.0);
  var ps = vec3<f32>(2.0);
  var pp = vec3<f32>(2.0);
  for (var m = 1.0; m < 4.5; m += 1.0) {
    let wave = film_wave(m * 2.0 * ior * nm * c2);
    ps *= xs;
    pp *= xp;
    s += ps * wave;
    p += pp * wave;
  }
  s *= (1.0 - a_s * a_s) * (1.0 - bs * bs) / max(1.0 - xs * xs, vec3<f32>(1e-6));
  p *= (1.0 - a_p * a_p) * (1.0 - bp * bp) / max(1.0 - xp * xp, vec3<f32>(1e-6));
  return clamp(1.0 - 0.5 * (s + p), vec3<f32>(0.0), vec3<f32>(1.0));
}
// The f0 a Schlick curve needs to pass through `f` at the angle of cosine c.
fn film_f0(f: vec3<f32>, c: f32) -> vec3<f32> {
  let x = min(pow(1.0 - clamp(c, 0.0, 1.0), 5.0), 0.9999);
  return max((f - x) / (1.0 - x), vec3<f32>(0.0));
}
