// The mm a pixel covers where a path hits, for the size of picture.wgsl's pictures.
var<private> g_gone: f32;
fn graph_start() {
  g_gone = 0.0;
}
fn graph_went(t: f32) {
  g_gone += t;
  g_foot = 2.0 * length(u.right.xyz) / f32(u.w) * select(g_gone, 1.0, u.tone.y > 0.0);
}
