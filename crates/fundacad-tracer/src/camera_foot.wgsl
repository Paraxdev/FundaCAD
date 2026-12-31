// The view the graph sees, in the space of the body the path is at. A path that has bounced still sees the camera's.
fn graph_camera() -> GCam {
  let wide = length(u.right.xyz);
  let tall = length(u.up.xyz);
  let ortho = u.tone.y;
  // Parallel rays start behind the eye, fwd.w is how far.
  let eye = u.eye.xyz + u.fwd.xyz * (u.fwd.w * ortho);
  return GCam(w2o(g_it, eye), ortho, graph_axis(u.right.xyz / wide), graph_axis(u.up.xyz / tall), graph_axis(u.fwd.xyz), vec2f(wide, tall));
}
fn graph_axis(a: vec3f) -> vec3f {
  return a.x * g_it.o2w0.xyz + a.y * g_it.o2w1.xyz + a.z * g_it.o2w2.xyz;
}
