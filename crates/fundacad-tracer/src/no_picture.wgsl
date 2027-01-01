// Stands in for picture.wgsl in the tracer's kernel while no material shows a picture, drives more than its color,
// roughness, metalness and normal or holds more than 11 values at once: that code alone costs plain materials about a
// tenth of the speed, even never run.
const G_REGS: u32 = 12u;

fn graph_start() {}
fn graph_went(t: f32) {}
fn graph_carried(it: Inst, ib: u32, bary: vec2f) {}

fn g_picture(p: vec3f, n: vec3f, k: vec4f, id: i32, s: vec4f, center: vec3f, half: vec3f) -> vec4f {
  return vec4f(0.0);
}

// As picture.wgsl's, a call for each height, which draws faster than the loop.
fn graph_surface(p: vec3f, n: vec3f, v: vec3f) -> GraphOut {
  var o = graph_run(p, n, v);
  if (o.normal.w <= 0.0) {
    o.normal = vec4f(n, 1.0);
  }
  if (o.height.y <= 0.0) {
    return o;
  }
  let t1 = normalize(select(cross(n, vec3f(0.0, 0.0, 1.0)), cross(n, vec3f(0.0, 1.0, 0.0)), abs(n.z) > 0.9));
  let t2 = cross(n, t1);
  let e = 0.01;
  let h1 = graph_run(p + t1 * e, n, v).height.x;
  let h2 = graph_run(p + t2 * e, n, v).height.x;
  let g = (vec2f(h1, h2) - o.height.x) / e;
  o.normal = vec4f(normalize(o.normal.xyz - o.height.y * (g.x * t1 + g.y * t2)), 1.0);
  return o;
}

fn graph_param(slot: u32, value: vec4f) {}
fn graph_mat(m: ptr<function, Mat>, albedo: vec3f) {}
fn graph_coat(n: vec3f) -> vec3f {
  return n;
}
fn graph_light(m: Mat, it: Inst, q: vec3f, n: vec3f, v: vec3f, ib: u32, bary: vec2f) -> vec3f {
  return m.emission.rgb;
}
