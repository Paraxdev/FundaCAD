// Stands in for patterns.wgsl in the tracer's kernels while no material uses one of its steps.
fn g_pattern(op: u32, p: vec3f, n: vec3f, c: vec3f, k: vec4f, a: vec4f) -> vec4f {
  return a;
}
fn g_woven(op: u32, n: vec3f, k: vec4f, a: vec4f) -> vec4f {
  return a;
}
fn g_grain(op: u32, p: vec3f, n: vec3f, c: vec3f, k: vec4f, a: vec4f, b: vec4f) -> vec4f {
  return a;
}
fn g_beside(u: vec3f) -> vec3f {
  return u;
}
