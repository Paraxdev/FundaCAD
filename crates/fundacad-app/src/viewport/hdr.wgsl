// Shared by reflect.wgsl, bounce.wgsl, probes.wgsl and studio.wgsl. `unneutral` mirrors reflect.rs's CPU twin.

// reflect.rs TOP.
const TOP: f32 = 0.98;

// The light a tone mapped colour came from, shader.wgsl's `neutral` undone but for its desaturation.
fn unneutral(o: vec3<f32>) -> vec3<f32> {
  let start = 0.76;
  let d = 0.24;
  var c = o;
  let peak = max(c.r, max(c.g, c.b));
  if (peak >= start) {
    let np = min(peak, TOP);
    c = c * ((d * d / (1.0 - np) - d + start) / peak);
  }
  let x = min(c.r, min(c.g, c.b));
  var offset = 0.04;
  if (x < 0.04) {
    let m = max(x, 0.0);
    offset = sqrt(m / 6.25) - m;
  }
  return c + vec3<f32>(offset);
}

// Zero for a NaN or an infinity, by the bits, as a compiler may fold `x != x` away.
fn finite(c: vec3<f32>) -> vec3<f32> {
  let e = bitcast<vec3<u32>>(c) & vec3<u32>(0x7f800000u);
  return select(c, vec3<f32>(0.0), e == vec3<u32>(0x7f800000u));
}
