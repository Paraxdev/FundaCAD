enable wgpu_ray_query;
@group(0) @binding(10) var acc: acceleration_structure;
fn trace(o: vec3f, d: vec3f, tmax: f32, shadow: bool, mask: u32) -> Hit {
  var rq: ray_query;
  let fl = select(RAY_FLAG_FORCE_OPAQUE, RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT, shadow);
  rayQueryInitialize(&rq, acc, RayDesc(fl, mask, 0.0, tmax, o, d));
  loop { if (!rayQueryProceed(&rq)) { break; } }
  return hit_of(rayQueryGetCommittedIntersection(&rq));
}
// The nearest hit before tmax on any instance but skip.
fn trace_other(o: vec3f, d: vec3f, tmax: f32, skip: u32, mask: u32) -> Hit {
  var rq: ray_query;
  rayQueryInitialize(&rq, acc, RayDesc(RAY_FLAG_FORCE_NO_OPAQUE, mask, 0.0, tmax, o, d));
  loop {
    if (!rayQueryProceed(&rq)) { break; }
    if (rayQueryGetCandidateIntersection(&rq).instance_custom_data != skip) { rayQueryConfirmIntersection(&rq); }
  }
  return hit_of(rayQueryGetCommittedIntersection(&rq));
}
// The nearest hit before tmax on instance inst alone.
fn trace_only(o: vec3f, d: vec3f, tmax: f32, inst: u32, mask: u32) -> Hit {
  var rq: ray_query;
  rayQueryInitialize(&rq, acc, RayDesc(RAY_FLAG_FORCE_NO_OPAQUE, mask, 0.0, tmax, o, d));
  loop {
    if (!rayQueryProceed(&rq)) { break; }
    if (rayQueryGetCandidateIntersection(&rq).instance_custom_data == inst) { rayQueryConfirmIntersection(&rq); }
  }
  return hit_of(rayQueryGetCommittedIntersection(&rq));
}
fn hit_of(x: RayIntersection) -> Hit {
  var h: Hit;
  h.ok = x.kind != RAY_QUERY_INTERSECTION_NONE;
  h.t = x.t;
  h.inst = x.instance_custom_data;
  h.prim = x.primitive_index;
  h.bary = x.barycentrics;
  return h;
}
