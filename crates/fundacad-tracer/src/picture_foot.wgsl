// The mm a pixel covers where a path hits, for the size of picture.wgsl's pictures.
var<private> g_gone: f32;
fn graph_start() {
  g_gone = 0.0;
}
fn graph_went(t: f32) {
  g_gone += t;
  g_foot = 2.0 * length(u.right.xyz) / f32(u.w) * select(g_gone, 1.0, u.tone.y > 0.0);
}

// The texture coordinates of the mesh where the path is, upload.rs puts two corners to a row of `pos`.
fn graph_corner(it: Inst, v: u32) -> vec2f {
  let row = pos[it.coords.x - 1u + (v >> 1u)];
  return select(row.xy, row.zw, (v & 1u) == 1u);
}
fn graph_carried(it: Inst, ib: u32, bary: vec2f) {
  g_uv = vec2f(1e30);
  if (it.coords.x == 0u) { return; }
  let v = vec3u(idx[ib], idx[ib + 1u], idx[ib + 2u]);
  let a = graph_corner(it, v.x);
  let b = graph_corner(it, v.y) - a;
  let c = graph_corner(it, v.z) - a;
  let i = it.base.x + v;
  let p = pos[i.x].xyz;
  let e1 = pos[i.y].xyz - p;
  let e2 = pos[i.z].xyz - p;
  let up = cross(e1, e2);
  let area = dot(up, up);
  if (area <= 0.0) { return; }
  g_uv = a + bary.x * b + bary.y * c;
  let r1 = cross(e2, up) / area;
  let r2 = cross(up, e1) / area;
  g_uv_x = b.x * r1 + c.x * r2;
  g_uv_y = b.y * r1 + c.y * r2;
}

// The material as the graph drives it where the path is. `m` keeps its own values for the inputs it leaves alone.
fn graph_mat(m: ptr<function, Mat>, albedo: vec3f) {
  if (g_driven == 0u) { return; }
  (*m).pbr.z = graph_or(0u, (*m).pbr.z);
  (*m).pbr.w = graph_or(1u, (*m).pbr.w);
  (*m).coat.z = graph_or(2u, (*m).coat.z);
  (*m).attenuation = vec4f(graph_or3(3u, (*m).attenuation.rgb), graph_or(4u, (*m).attenuation.w));
  let reach = graph_or3(6u, (*m).sss.yzw / max((*m).film.z, 1e-6));
  (*m).sss = vec4f(graph_or(5u, (*m).sss.x), max(reach * (*m).film.z, vec3f(1e-4)));
  (*m).emission = vec4f(graph_glow(albedo, (*m).emission.rgb), (*m).emission.w);
  (*m).coat.x = graph_or(8u, (*m).coat.x);
  if (LOBES) {
    (*m).specular.w = graph_or(10u, (*m).specular.w);
    (*m).lobes = vec4f(graph_or(11u, (*m).lobes.x), graph_or(12u, (*m).lobes.y), graph_or(13u, (*m).lobes.z), (*m).lobes.w);
    (*m).coat.y = graph_or(14u, (*m).coat.y);
    (*m).dye = vec4f(graph_or3(15u, (*m).dye.rgb), (*m).dye.w);
  }
}
// The light a point of an emitter sends along `v`. Its place in the light table goes by the material's mean.
fn graph_light(m: Mat, it: Inst, q: vec3f, n: vec3f, v: vec3f, ib: u32, bary: vec2f) -> vec3f {
  if (m.film.w < 0.5) { return m.emission.rgb; }
  g_base = bitcast<u32>(m.graph.x);
  g_it = it;
  g_driven = 0u;
  let qn = normalize(n.x * it.o2w0.xyz + n.y * it.o2w1.xyz + n.z * it.o2w2.xyz);
  let i = it.base.x + vec3u(idx[ib], idx[ib + 1u], idx[ib + 2u]);
  // Off the way the surface was moved, whichever side is seen.
  let up = (1.0 - bary.x - bary.y) * nrm[i.x] + bary.x * nrm[i.y] + bary.y * nrm[i.z];
  let p = w2o(it, q) - select(vec3f(0.0), normalize(up.xyz) * up.w, up.w != 0.0);
  let qv = normalize(vec3f(dot(it.w2o0.xyz, v), dot(it.w2o1.xyz, v), dot(it.w2o2.xyz, v)));
  if (G_EDGES && m.graph.z + m.graph.w > 0.0) { graph_wear(p, qn, u32(m.graph.y) - 1u, m.graph.zw); }
  graph_carried(it, ib, bary);
  let o = graph_run(p, qn, qv);
  return graph_glow(mix(tri_albedo(m, it, ib, bary), o.base.rgb, o.base.w), m.emission.rgb);
}
