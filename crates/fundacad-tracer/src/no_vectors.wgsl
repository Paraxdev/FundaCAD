// Stands in for vectors.wgsl in the tracer's kernels while no material uses a vector node or the Switch, which cost the
// other materials about a twentieth of the speed, even never run.
fn g_begin(p: vec3f, n: vec3f, v: vec3f) {}
fn g_place(p: vec3f) -> vec3f {
  return p;
}
fn g_turned(a: vec3f) -> vec3f {
  return a;
}
fn g_unturned(a: vec3f) -> vec3f {
  return a;
}
fn g_tilt() -> f32 {
  return G_SQUARE.x;
}
fn g_middle(c: vec3f) -> vec3f {
  return c;
}
fn g_curve(so_far: vec4f, a: vec4f, x0: f32, k: vec4f) -> vec4f {
  return so_far;
}
fn g_vectors(op: u32, p: vec3f, n: vec3f, v: vec3f, c: vec3f, k: vec4f, a: vec4f, b: vec4f, t: f32) -> vec4f {
  return a;
}
